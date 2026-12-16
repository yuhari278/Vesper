//! The pointer over the page.
//!
//! With the pen (a stylus) and a writing tool (pen, highlighter, shapes)
//! the pointer is small, so it doesn't distract from what you write: a
//! small dot by default (Preferences → Look → Pen pointer). The mouse, and
//! the other tools, keep the normal arrow, and the crosshair while drawing.

use super::InkCanvas;
use crate::settings::PenPointer;
use gtk4::subclass::prelude::*;
use gtk4::{cairo, gdk, glib};
use vesper_engine::pens::PenStyle;
use vesper_engine::pens::pensconfig::brushconfig::BrushStyle;
use vesper_engine::pens::pensconfig::shaperconfig::ShaperStyle;

/// What the pointer looks like. Compared to the last one, so the cursor
/// is only made again when it changes.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Look {
    /// The normal arrow.
    Arrow,
    /// The system's (large) crosshair, while drawing with the mouse.
    Crosshair,
    Dot,
    SmallCross,
    /// A dot in the pen's colour (RGBA), `size` px across.
    PenDot {
        rgba: [u8; 4],
        size: u32,
    },
    Hidden,
}

/// Largest pen dot, in px (very thick pens or high zoom).
const PEN_DOT_MAX: f64 = 96.0;

/// The pointer for an event: from the pen (`stylus`) or not, touching the
/// page (`down`) or not.
pub(super) fn look(canvas: &InkCanvas, stylus: bool, down: bool) -> Look {
    let style = canvas.engine_ref().current_pen_style_w_override();
    let writing = matches!(style, PenStyle::Brush | PenStyle::Shaper);
    if !(stylus && writing) || canvas.imp().pen_pointer.get() == PenPointer::Arrow {
        return if down { Look::Crosshair } else { Look::Arrow };
    }
    match canvas.imp().pen_pointer.get() {
        PenPointer::Dot => Look::Dot,
        PenPointer::Crosshair => Look::SmallCross,
        PenPointer::Hidden => Look::Hidden,
        PenPointer::PenDot => pen_dot(canvas, style),
        PenPointer::Arrow => unreachable!("handled above"),
    }
}

/// A dot as wide as the line the tool draws at this zoom, in its colour.
fn pen_dot(canvas: &InkCanvas, style: PenStyle) -> Look {
    let (color, width) = {
        let config = canvas.engine_config();
        let config = config.read();
        let pens = &config.pens_config;
        if style == PenStyle::Shaper {
            match pens.shaper_config.style {
                ShaperStyle::Smooth => (
                    pens.shaper_config.smooth_options.stroke_color,
                    pens.shaper_config.smooth_options.stroke_width,
                ),
                ShaperStyle::Rough => (
                    pens.shaper_config.rough_options.stroke_color,
                    pens.shaper_config.rough_options.stroke_width,
                ),
            }
        } else {
            let brush = &pens.brush_config;
            match brush.style {
                BrushStyle::Marker => (
                    brush.marker_options.stroke_color,
                    brush.marker_options.stroke_width,
                ),
                BrushStyle::Solid => (
                    brush.solid_options.stroke_color,
                    brush.solid_options.stroke_width,
                ),
                BrushStyle::Textured => (
                    brush.textured_options.stroke_color,
                    brush.textured_options.stroke_width,
                ),
            }
        }
    };
    let zoom = canvas.engine_ref().camera.total_zoom();
    let color = color.unwrap_or(vesper_compose::Color::BLACK);
    let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Look::PenDot {
        rgba: [byte(color.r), byte(color.g), byte(color.b), byte(color.a)],
        size: (width * zoom).clamp(2.0, PEN_DOT_MAX).round() as u32,
    }
}

/// Draws a pointer picture around its middle (`c`, `c`).
type Painter = dyn Fn(&cairo::Context, f64);

/// The cursor for `look`.
pub(super) fn cursor(look: &Look) -> Option<gdk::Cursor> {
    let arrow = gdk::Cursor::from_name("default", None);
    let (size, draw): (u32, Box<Painter>) = match look {
        Look::Arrow => return arrow,
        Look::Crosshair => return gdk::Cursor::from_name("crosshair", None),
        Look::Hidden => return gdk::Cursor::from_name("none", None),
        // A dark dot in a light ring: visible on paper, PDFs and dark pages.
        Look::Dot => (
            9,
            Box::new(|cr, c| {
                disc(cr, c, 3.6, (1.0, 1.0, 1.0, 0.85));
                disc(cr, c, 2.2, (0.1, 0.1, 0.1, 1.0));
            }),
        ),
        // A thin dark cross with a light outline.
        Look::SmallCross => (
            11,
            Box::new(|cr, c| {
                for (width, rgba) in [(3.0, (1.0, 1.0, 1.0, 0.85)), (1.0, (0.1, 0.1, 0.1, 1.0))] {
                    cr.set_line_width(width);
                    cr.set_source_rgba(rgba.0, rgba.1, rgba.2, rgba.3);
                    cr.move_to(1.0, c);
                    cr.line_to(2.0 * c - 1.0, c);
                    cr.move_to(c, 1.0);
                    cr.line_to(c, 2.0 * c - 1.0);
                    let _ = cr.stroke();
                }
            }),
        ),
        // The pen's colour with a thin grey edge (shows on any page).
        Look::PenDot { rgba, size } => {
            let [r, g, b, a] = rgba.map(|v| f64::from(v) / 255.0);
            let radius = f64::from(*size) / 2.0;
            (
                size + 4,
                Box::new(move |cr, c| {
                    disc(cr, c, radius + 1.0, (0.5, 0.5, 0.5, 0.7));
                    disc(cr, c, radius, (r, g, b, a.max(0.6)));
                }),
            )
        }
    };
    let texture = texture(size, |cr| draw(cr, f64::from(size) / 2.0))?;
    let hotspot = (size / 2) as i32;
    Some(gdk::Cursor::from_texture(
        &texture,
        hotspot,
        hotspot,
        arrow.as_ref(),
    ))
}

/// A filled circle around (`c`, `c`).
fn disc(cr: &cairo::Context, c: f64, radius: f64, (r, g, b, a): (f64, f64, f64, f64)) {
    cr.arc(c, c, radius, 0.0, std::f64::consts::TAU);
    cr.set_source_rgba(r, g, b, a);
    let _ = cr.fill();
}

/// A `size`×`size` picture drawn with cairo.
fn texture(size: u32, draw: impl Fn(&cairo::Context)) -> Option<gdk::Texture> {
    let side = size as i32;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, side, side).ok()?;
    {
        let cr = cairo::Context::new(&surface).ok()?;
        draw(&cr);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let bytes = surface.data().ok()?.to_vec();
    // Cairo's ARGB32 is B, G, R, A in memory (little-endian), premultiplied.
    Some(
        gdk::MemoryTexture::new(
            side,
            side,
            gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &glib::Bytes::from_owned(bytes),
            stride,
        )
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::draw_stroke;
    use gtk4::prelude::TextureExt;

    #[test]
    fn the_pen_gets_a_small_pointer_and_the_mouse_keeps_the_arrow() {
        gtk4::test_synced(|| {
            let canvas = InkCanvas::new();
            // A new canvas starts with the pen (brush).
            assert_eq!(look(&canvas, true, false), Look::Dot);
            assert_eq!(look(&canvas, true, true), Look::Dot);
            assert_eq!(look(&canvas, false, false), Look::Arrow);
            assert_eq!(look(&canvas, false, true), Look::Crosshair);

            canvas.set_pen_pointer(PenPointer::Crosshair);
            assert_eq!(look(&canvas, true, false), Look::SmallCross);
            canvas.set_pen_pointer(PenPointer::Hidden);
            assert_eq!(look(&canvas, true, true), Look::Hidden);
            canvas.set_pen_pointer(PenPointer::Arrow);
            assert_eq!(look(&canvas, true, false), Look::Arrow);

            // The pen dot: the pen's colour, its width at this zoom.
            canvas.set_pen_pointer(PenPointer::PenDot);
            {
                let config = canvas.engine_config();
                let mut config = config.write();
                let solid = &mut config.pens_config.brush_config.solid_options;
                solid.stroke_color = Some(vesper_compose::Color::new(1.0, 0.0, 0.0, 1.0));
                solid.stroke_width = 6.0;
            }
            let zoom = canvas.engine_ref().camera.total_zoom();
            assert_eq!(
                look(&canvas, true, false),
                Look::PenDot {
                    rgba: [255, 0, 0, 255],
                    size: (6.0 * zoom).round() as u32
                }
            );

            // Other tools keep the normal pointers, also with the pen.
            let flags = canvas.engine_mut().change_pen_style(PenStyle::Selector);
            canvas.handle_widget_flags(flags);
            assert_eq!(look(&canvas, true, false), Look::Arrow);
            assert_eq!(look(&canvas, true, true), Look::Crosshair);
            // (The canvas still draws: this is only the pointer.)
            let flags = canvas.engine_mut().change_pen_style(PenStyle::Brush);
            canvas.handle_widget_flags(flags);
            draw_stroke(&mut canvas.engine_mut(), &[(10.0, 10.0), (50.0, 50.0)]);
        });
    }

    #[test]
    fn every_pointer_can_be_made() {
        gtk4::test_synced(|| {
            let looks = [
                Look::Arrow,
                Look::Crosshair,
                Look::Dot,
                Look::SmallCross,
                Look::PenDot {
                    rgba: [255, 230, 0, 255],
                    size: 30,
                },
                Look::Hidden,
            ];
            for look in looks {
                assert!(cursor(&look).is_some(), "{look:?}");
            }
            // The small dot is really small, with its middle on the pen tip.
            let dot = cursor(&Look::Dot).unwrap();
            let texture = dot.texture().unwrap();
            assert_eq!((texture.width(), texture.height()), (9, 9));
            assert_eq!((dot.hotspot_x(), dot.hotspot_y()), (4, 4));
        });
    }
}
