//! Translating GTK input events into Rnote engine `PenEvent`s.
//!
//! Adapted from Rnote's `rnote-ui/src/canvas/input.rs` (GPL-3.0).
//!
//! Key ideas:
//! - A stylus is detected by `event.device_tool()` being present.
//! - Pressure comes from the `Pressure` axis (0.0 – 1.0).
//! - The eraser end of a pen reports `DeviceToolType::Eraser` → `PenMode::Eraser`.
//! - Fast pen movements arrive with a "history" of in-between points, which
//!   we pass to the engine too, so strokes stay smooth.
//! - The engine works in *document* coordinates, so every point is converted
//!   from screen (widget) coordinates using the camera transform.

use super::InkCanvas;
use super::scrolling::WHEEL_STEP;
use gtk4::subclass::prelude::ObjectSubclassIsExt;
use gtk4::{Native, gdk, glib, graphene, prelude::*};
use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};
use vesper_compose::penevent::{KeyboardKey, ModifierKey, PenEvent, PenState, ShortcutKey};
use vesper_compose::penpath::Element;
use vesper_engine::WidgetFlags;
use vesper_engine::ext::{EventPropagationExt, GraphenePointExt};
use vesper_engine::pens::PenMode;
use vesper_engine::pens::penholder::BacklogPolicy;

/// How much one wheel notch zooms with Ctrl held (10 %).
const WHEEL_ZOOM_STEP: f64 = 0.1;

/// Attach all event controllers to the canvas.
pub(super) fn setup_controllers(canvas: &InkCanvas) {
    // 1) Pen, mouse and touch → engine
    let pointer = gtk4::EventControllerLegacy::new();
    let pen_state = Rc::new(Cell::new(PenState::Up));
    pointer.connect_event(glib::clone!(
        #[weak]
        canvas,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, event| {
            let (propagation, new_state) = handle_pointer_event(&canvas, event, pen_state.get());
            pen_state.set(new_state);
            propagation
        }
    ));
    canvas.add_controller(pointer);

    // 2) Remember where the pointer is, so Ctrl+scroll zooms around it.
    let motion = gtk4::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        canvas,
        move |_, x, y| canvas.set_pointer_pos(Some(na::vector![x, y]))
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        canvas,
        move |_| canvas.set_pointer_pos(None)
    ));
    canvas.add_controller(motion);

    // 3) Scroll wheel / touchpad: pan, or zoom with Ctrl. Shift+wheel pans sideways.
    //    A touchpad flick keeps the page gliding (see `scrolling.rs`).
    let scroll = gtk4::EventControllerScroll::new(
        gtk4::EventControllerScrollFlags::BOTH_AXES | gtk4::EventControllerScrollFlags::KINETIC,
    );
    scroll.connect_scroll(glib::clone!(
        #[weak]
        canvas,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |controller, dx, dy| {
            let modifiers = controller.current_event_state();
            let is_wheel = controller.unit() == gdk::ScrollUnit::Wheel;
            canvas.stop_glide();

            if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
                let factor = if dy < 0.0 {
                    1.0 + (-dy) * WHEEL_ZOOM_STEP
                } else {
                    1.0 / (1.0 + dy * WHEEL_ZOOM_STEP)
                };
                canvas.zoom_by(factor, canvas.pointer_pos());
            } else {
                let step = canvas.scroll_speed() * if is_wheel { WHEEL_STEP } else { 1.0 };
                let (dx, dy) = if modifiers.contains(gdk::ModifierType::SHIFT_MASK) && dx == 0.0 {
                    (dy, 0.0)
                } else {
                    (dx, dy)
                };
                canvas.pan_by(na::vector![dx * step, dy * step]);
            }
            glib::Propagation::Stop
        }
    ));
    scroll.connect_decelerate(glib::clone!(
        #[weak]
        canvas,
        move |controller, vx, vy| {
            let modifiers = controller.current_event_state();
            if controller.unit() != gdk::ScrollUnit::Wheel
                && !modifiers.contains(gdk::ModifierType::CONTROL_MASK)
            {
                canvas.glide(na::vector![vx, vy] * canvas.scroll_speed());
            }
        }
    ));
    canvas.add_controller(scroll);

    // 4) Middle-mouse drag pans the view.
    let drag = gtk4::GestureDrag::builder()
        .button(gdk::BUTTON_MIDDLE)
        .build();
    let drag_last = Rc::new(Cell::new(na::Vector2::<f64>::zeros()));
    drag.connect_drag_begin(glib::clone!(
        #[weak]
        canvas,
        #[strong]
        drag_last,
        move |_, _, _| {
            canvas.stop_glide();
            drag_last.set(na::Vector2::zeros());
        }
    ));
    drag.connect_drag_update(glib::clone!(
        #[weak]
        canvas,
        #[strong]
        drag_last,
        move |_, dx, dy| {
            let total = na::vector![dx, dy];
            let step = total - drag_last.get();
            drag_last.set(total);
            canvas.pan_by(-step);
        }
    ));
    canvas.add_controller(drag);

    // 5) Touch screen: two fingers zoom (pinch) and move the page; one
    //    finger moves the page too, unless fingers draw (Preferences).
    let pinch = gtk4::GestureZoom::new();
    // Last scale and last center between the two fingers.
    let last = Rc::new(Cell::new((1.0, None::<na::Vector2<f64>>)));
    pinch.connect_begin(glib::clone!(
        #[strong]
        last,
        move |gesture, _| {
            let center = gesture
                .bounding_box_center()
                .map(|(x, y)| na::vector![x, y]);
            last.set((1.0, center));
        }
    ));
    pinch.connect_update(glib::clone!(
        #[weak]
        canvas,
        #[strong]
        last,
        move |gesture, _| {
            let scale = gesture.scale_delta();
            let center = gesture
                .bounding_box_center()
                .map(|(x, y)| na::vector![x, y]);
            let (last_scale, last_center) = last.get();
            last.set((scale, center));
            if let (Some(c), Some(lc)) = (center, last_center) {
                canvas.pan_by(lc - c);
            }
            canvas.zoom_by(scale / last_scale, center);
        }
    ));
    canvas.add_controller(pinch.clone());

    let swipe = gtk4::GestureDrag::builder().touch_only(true).build();
    let swipe_last = Rc::new(Cell::new(na::Vector2::<f64>::zeros()));
    swipe.connect_drag_begin(glib::clone!(
        #[weak]
        canvas,
        #[strong]
        swipe_last,
        move |_, _, _| {
            canvas.stop_glide();
            swipe_last.set(na::Vector2::zeros());
        }
    ));
    swipe.connect_drag_update(glib::clone!(
        #[weak]
        canvas,
        #[weak]
        pinch,
        #[strong]
        swipe_last,
        move |_, dx, dy| {
            let total = na::vector![dx, dy];
            let step = total - swipe_last.get();
            swipe_last.set(total);
            // While pinching, the pinch moves the page.
            if !canvas.imp().touch_draws.get() && !pinch.is_recognized() {
                canvas.pan_by(-step);
            }
        }
    ));
    canvas.add_controller(swipe);

    // A one-finger flick keeps the page gliding.
    let flick = gtk4::GestureSwipe::builder().touch_only(true).build();
    flick.connect_swipe(glib::clone!(
        #[weak]
        canvas,
        #[weak]
        pinch,
        move |_, vx, vy| {
            if !canvas.imp().touch_draws.get() && !pinch.is_recognized() {
                canvas.glide(-na::vector![vx, vy]);
            }
        }
    ));
    canvas.add_controller(flick);

    // 6) Keyboard → engine (e.g. Delete removes a selection, arrows nudge it).
    let keys = gtk4::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        canvas,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _raw, modifiers| {
            if canvas.imp().replaying.get() {
                return glib::Propagation::Proceed;
            }
            handle_key_pressed(&canvas, key, modifiers)
        }
    ));
    canvas.add_controller(keys.clone());

    // 7) Typed text → engine. While a text box is being edited, the canvas
    //    turns this input method on (see `handle_widget_flags`); it turns
    //    key presses into text, including accents and other scripts.
    let im = gtk4::IMMulticontext::new();
    im.set_client_widget(Some(canvas));
    im.connect_commit(glib::clone!(
        #[weak]
        canvas,
        move |_, text| {
            let event = PenEvent::Text {
                text: text.to_string(),
            };
            let (_, flags) = canvas
                .engine_mut()
                .handle_pen_event(event, None, Instant::now());
            canvas.handle_widget_flags(flags);
        }
    ));
    canvas.imp().keys.replace(Some((keys, im)));
}

/// Handle one pointer event. Returns whether to stop propagation, and the
/// new pen state (Up = away, Proximity = hovering, Down = touching).
fn handle_pointer_event(
    canvas: &InkCanvas,
    event: &gdk::Event,
    mut pen_state: PenState,
) -> (glib::Propagation, PenState) {
    let now = Instant::now();
    let mut widget_flags = WidgetFlags::default();
    let is_stylus = event.device_tool().is_some();
    let modifiers = event.modifier_state();

    // Touching the page stops a glide.
    if matches!(
        event.event_type(),
        gdk::EventType::ButtonPress | gdk::EventType::TouchBegin
    ) {
        canvas.stop_glide();
    }

    // Fingers draw only if chosen in Preferences (else touch is for
    // pan/zoom), and we ignore pointer events that GTK emulates from touch.
    let touch = is_touch_event(event);
    if (touch && !canvas.imp().touch_draws.get())
        || event.is_pointer_emulated()
        || canvas.imp().replaying.get()
    {
        return (glib::Propagation::Proceed, pen_state);
    }

    let mut send_to_engine = false;
    let mut propagation = glib::Propagation::Proceed;

    match event.event_type() {
        gdk::EventType::MotionNotify => {
            send_to_engine = true;
            if is_stylus {
                // GTK may not report proximity, so derive it from the button state.
                pen_state = if modifiers.contains(gdk::ModifierType::BUTTON1_MASK) {
                    PenState::Down
                } else {
                    PenState::Proximity
                };
            }
        }
        gdk::EventType::ButtonPress => {
            let button = event.downcast_ref::<gdk::ButtonEvent>().unwrap().button();
            let handled_button = if is_stylus {
                matches!(
                    button,
                    gdk::BUTTON_PRIMARY | gdk::BUTTON_SECONDARY | gdk::BUTTON_MIDDLE
                )
            } else {
                matches!(button, gdk::BUTTON_PRIMARY | gdk::BUTTON_SECONDARY)
            };
            if handled_button {
                send_to_engine = true;
                if !is_stylus {
                    pen_state = PenState::Down;
                }
                // Side buttons on the pen / right mouse button are shortcuts
                // (configured in the engine, e.g. "eraser while held").
                if let Some(key) = button_shortcut_key(button, is_stylus) {
                    let (ep, wf) = canvas.engine_mut().handle_pressed_shortcut_key(key, now);
                    widget_flags |= wf;
                    propagation = ep.into_glib();
                }
            }
        }
        gdk::EventType::ButtonRelease => {
            let button = event.downcast_ref::<gdk::ButtonEvent>().unwrap().button();
            if is_stylus {
                if matches!(
                    button,
                    gdk::BUTTON_PRIMARY | gdk::BUTTON_SECONDARY | gdk::BUTTON_MIDDLE
                ) {
                    send_to_engine = true;
                }
                pen_state = if button == gdk::BUTTON_PRIMARY || cfg!(target_os = "windows") {
                    // Windows sends a single release (not always PRIMARY) when the
                    // pen leaves the screen. Rnote issue #785.
                    PenState::Up
                } else {
                    PenState::Proximity
                };
            } else if matches!(button, gdk::BUTTON_PRIMARY | gdk::BUTTON_SECONDARY) {
                pen_state = PenState::Up;
                send_to_engine = true;
            }
        }
        gdk::EventType::TouchBegin | gdk::EventType::TouchUpdate => {
            pen_state = PenState::Down;
            send_to_engine = true;
        }
        gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
            pen_state = PenState::Up;
            send_to_engine = true;
        }
        gdk::EventType::ProximityIn => {
            pen_state = PenState::Proximity;
            send_to_engine = true;
        }
        gdk::EventType::ProximityOut => {
            pen_state = PenState::Up;
            send_to_engine = true;
        }
        _ => {}
    }

    if send_to_engine {
        let backlog_policy = canvas.engine_ref().penholder.backlog_policy();
        let Some(elements) = pointer_elements(canvas, now, event, backlog_policy) else {
            return (glib::Propagation::Proceed, pen_state);
        };
        let modifier_keys = modifier_keys(modifiers);
        let pen_mode = pen_mode(event);

        for (element, time) in elements {
            // Windows only sends one event when the pen touches down (Rnote #785).
            if cfg!(target_os = "windows") && is_stylus && element.pressure > 0.0 {
                pen_state = PenState::Down;
            }

            let pen_event = match pen_state {
                PenState::Up => {
                    canvas.update_pointer(is_stylus, false);
                    PenEvent::Up {
                        element,
                        modifier_keys: modifier_keys.clone(),
                    }
                }
                PenState::Proximity => {
                    canvas.update_pointer(is_stylus, false);
                    PenEvent::Proximity {
                        element,
                        modifier_keys: modifier_keys.clone(),
                    }
                }
                PenState::Down => {
                    if !canvas.has_focus() {
                        canvas.grab_focus();
                    }
                    canvas.update_pointer(is_stylus, true);
                    PenEvent::Down {
                        element,
                        modifier_keys: modifier_keys.clone(),
                    }
                }
            };
            let (ep, wf) = canvas
                .engine_mut()
                .handle_pen_event(pen_event, pen_mode, time);
            widget_flags |= wf;
            propagation = ep.into_glib();
        }
    }

    canvas.handle_widget_flags(widget_flags);
    (propagation, pen_state)
}

fn handle_key_pressed(
    canvas: &InkCanvas,
    key: gdk::Key,
    modifiers: gdk::ModifierType,
) -> glib::Propagation {
    let now = Instant::now();
    let (propagation, flags) =
        if key == gdk::Key::space && modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
            canvas
                .engine_mut()
                .handle_pressed_shortcut_key(ShortcutKey::KeyboardCtrlSpace, now)
        } else {
            canvas.engine_mut().handle_pen_event(
                PenEvent::KeyPressed {
                    keyboard_key: keyboard_key(key),
                    modifier_keys: modifier_keys(modifiers),
                },
                None,
                now,
            )
        };
    canvas.handle_widget_flags(flags);
    propagation.into_glib()
}

fn is_touch_event(event: &gdk::Event) -> bool {
    matches!(
        event.event_type(),
        gdk::EventType::TouchBegin
            | gdk::EventType::TouchUpdate
            | gdk::EventType::TouchEnd
            | gdk::EventType::TouchCancel
    )
}

/// Collect the event's point (and its history of in-between points) as
/// engine `Element`s (position in document coordinates + pressure).
fn pointer_elements(
    canvas: &InkCanvas,
    now: Instant,
    event: &gdk::Event,
    backlog_policy: BacklogPolicy,
) -> Option<Vec<(Element, Instant)>> {
    // Like GTK's own stylus gesture: event positions are relative to the
    // window surface, so we translate them into canvas coordinates.
    let native = Native::for_surface(&event.surface()?)?;
    let (surface_dx, surface_dy) = native.surface_transform();
    let is_stylus = event.device_tool().is_some();
    let event_time = event.time();
    let camera_inverse = canvas.engine_ref().camera.transform().inverse();

    let to_doc = |pos: na::Vector2<f64>| -> Option<na::Vector2<f64>> {
        let p = native.compute_point(
            canvas,
            &graphene::Point::from_na_vec(pos - na::vector![surface_dx, surface_dy]),
        )?;
        Some((camera_inverse * na::point![p.x() as f64, p.y() as f64]).coords)
    };

    let mut elements = Vec::with_capacity(1);

    if event.event_type() == gdk::EventType::MotionNotify
        && backlog_policy != BacklogPolicy::Disable
    {
        let mut prev_delta = Duration::ZERO;
        let mut history = vec![];
        for entry in event.history().into_iter().rev() {
            let flags = entry.flags();
            if !(flags.contains(gdk::AxisFlags::X) && flags.contains(gdk::AxisFlags::Y)) {
                continue;
            }
            let delta = Duration::from_millis(event_time.saturating_sub(entry.time()) as u64);
            let Some(entry_time) = now.checked_sub(delta) else {
                continue;
            };
            // Skip points that arrive faster than the engine wants them.
            if let BacklogPolicy::Limit(limit) = backlog_policy
                && delta.saturating_sub(prev_delta) < limit
            {
                continue;
            }
            prev_delta = delta;

            let axes = entry.axes();
            let Some(pos) = to_doc(na::vector![
                axes[axis_idx(gdk::AxisUse::X)],
                axes[axis_idx(gdk::AxisUse::Y)]
            ]) else {
                continue;
            };
            let pressure = if is_stylus {
                axes[axis_idx(gdk::AxisUse::Pressure)]
            } else {
                Element::PRESSURE_DEFAULT
            };
            history.push((Element::new(pos, pressure), entry_time));
        }
        elements.extend(history.into_iter().rev());
    }

    let pos = event
        .position()
        .and_then(|(x, y)| to_doc(na::vector![x, y]))?;
    // Only read pressure from a stylus: reading it from other devices can crash.
    let pressure = if is_stylus {
        event
            .axis(gdk::AxisUse::Pressure)
            .unwrap_or(Element::PRESSURE_DEFAULT)
    } else {
        Element::PRESSURE_DEFAULT
    };
    elements.push((Element::new(pos, pressure), now));
    Some(elements)
}

/// Index of an axis inside `gdk::TimeCoord::axes()`.
fn axis_idx(axis: gdk::AxisUse) -> usize {
    match axis {
        gdk::AxisUse::Ignore => 0,
        gdk::AxisUse::X => 1,
        gdk::AxisUse::Y => 2,
        gdk::AxisUse::DeltaX => 3,
        gdk::AxisUse::DeltaY => 4,
        gdk::AxisUse::Pressure => 5,
        gdk::AxisUse::Xtilt => 6,
        gdk::AxisUse::Ytilt => 7,
        gdk::AxisUse::Wheel => 8,
        gdk::AxisUse::Distance => 9,
        gdk::AxisUse::Rotation => 10,
        gdk::AxisUse::Slider => 11,
        _ => 0,
    }
}

fn button_shortcut_key(button: u32, is_stylus: bool) -> Option<ShortcutKey> {
    match (is_stylus, button) {
        (false, gdk::BUTTON_SECONDARY) => Some(ShortcutKey::MouseSecondaryButton),
        (true, gdk::BUTTON_SECONDARY) => Some(ShortcutKey::StylusPrimaryButton),
        (true, gdk::BUTTON_MIDDLE) => Some(ShortcutKey::StylusSecondaryButton),
        _ => None,
    }
}

fn modifier_keys(modifiers: gdk::ModifierType) -> HashSet<ModifierKey> {
    let mut keys = HashSet::new();
    if modifiers.contains(gdk::ModifierType::SHIFT_MASK) {
        keys.insert(ModifierKey::KeyboardShift);
    }
    if modifiers.contains(gdk::ModifierType::CONTROL_MASK) {
        keys.insert(ModifierKey::KeyboardCtrl);
    }
    if modifiers.contains(gdk::ModifierType::ALT_MASK) {
        keys.insert(ModifierKey::KeyboardAlt);
    }
    keys
}

/// Which end of the pen is used: tip → Pen, back end → Eraser.
fn pen_mode(event: &gdk::Event) -> Option<PenMode> {
    match event.device_tool()?.tool_type() {
        gdk::DeviceToolType::Pen => Some(PenMode::Pen),
        gdk::DeviceToolType::Eraser => Some(PenMode::Eraser),
        _ => None,
    }
}

fn keyboard_key(key: gdk::Key) -> KeyboardKey {
    if let Some(ch) = key.to_unicode() {
        return KeyboardKey::Unicode(ch).filter_convert_unicode_control_chars();
    }
    match key {
        gdk::Key::BackSpace => KeyboardKey::BackSpace,
        gdk::Key::Tab | gdk::Key::KP_Tab | gdk::Key::ISO_Left_Tab => KeyboardKey::HorizontalTab,
        gdk::Key::Linefeed => KeyboardKey::Linefeed,
        gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::ISO_Enter => KeyboardKey::CarriageReturn,
        gdk::Key::Escape => KeyboardKey::Escape,
        gdk::Key::Delete | gdk::Key::KP_Delete => KeyboardKey::Delete,
        gdk::Key::Down | gdk::Key::KP_Down => KeyboardKey::NavDown,
        gdk::Key::Up | gdk::Key::KP_Up => KeyboardKey::NavUp,
        gdk::Key::Left | gdk::Key::KP_Left => KeyboardKey::NavLeft,
        gdk::Key::Right | gdk::Key::KP_Right => KeyboardKey::NavRight,
        gdk::Key::Shift_L => KeyboardKey::ShiftLeft,
        gdk::Key::Shift_R => KeyboardKey::ShiftRight,
        gdk::Key::Control_L => KeyboardKey::CtrlLeft,
        gdk::Key::Control_R => KeyboardKey::CtrlRight,
        gdk::Key::Home | gdk::Key::KP_Home => KeyboardKey::Home,
        gdk::Key::End | gdk::Key::KP_End => KeyboardKey::End,
        _ => KeyboardKey::Unsupported,
    }
}
