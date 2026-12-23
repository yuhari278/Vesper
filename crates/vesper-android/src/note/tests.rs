use super::*;

const WIDTH: i32 = 800;
const HEIGHT: i32 = 1000;
const WHITE: [u8; 4] = [255; 4];

fn note() -> Note {
    let mut note = Note::new().unwrap();
    note.set_size(WIDTH, HEIGHT);
    note.fit_width();
    // No lines on the paper, so only ink shows.
    let background = &mut note.engine.document.config.background;
    background.pattern = vesper_engine::document::background::PatternStyle::None;
    let _ = note.engine.background_rendering_regenerate();
    note.set_tool_look(Tool::Pen, 0xff00_0000, 4.0);
    note.set_tool_look(Tool::Highlighter, 0xffff_ee00, 30.0);
    settle(&mut note);
    note
}

/// Wait for everything drawn in the background.
fn settle(note: &mut Note) {
    let end = Instant::now() + Duration::from_secs(20);
    while note.update().1 {
        assert!(Instant::now() < end, "still drawing after 20 s");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn whole() -> Region {
    Region {
        x: 0,
        y: 0,
        width: WIDTH,
        height: HEIGHT,
    }
}

fn picture(note: &Note) -> Vec<u8> {
    let mut pixels = vec![0; (WIDTH * HEIGHT * 4) as usize];
    note.draw(whole(), &mut pixels).unwrap();
    pixels
}

fn pixel(picture: &[u8], x: i32, y: i32) -> [u8; 4] {
    let i = ((y * WIDTH + x) * 4) as usize;
    picture[i..i + 4].try_into().unwrap()
}

/// Black enough for ink (where smoothed edges meet it isn't quite 0).
fn is_ink(pixel: [u8; 4]) -> bool {
    pixel[..3].iter().all(|&c| c < 16) && pixel[3] == 255
}

/// Draw a line and return the regions to draw again.
fn line(note: &mut Note, from: (f64, f64), to: (f64, f64), lift: bool) -> Vec<Region> {
    let mut regions = Vec::new();
    for i in 0..=30 {
        let f = f64::from(i) / 30.0;
        let point = PenPoint {
            x: from.0 + (to.0 - from.0) * f,
            y: from.1 + (to.1 - from.1) * f,
            pressure: 0.6,
            time_ms: 1000 + i64::from(i) * 8,
        };
        let action = match i {
            0 => Action::Down,
            30 if lift => Action::Up,
            _ => Action::Move,
        };
        regions.extend(note.pen(action, point, false));
    }
    regions
}

#[test]
fn a_line_is_drawn_where_the_pen_was() {
    let mut note = note();
    assert_eq!(pixel(&picture(&note), 400, 500), WHITE, "white paper");
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    settle(&mut note);
    let after = picture(&note);
    assert!(is_ink(pixel(&after, 400, 500)));
    assert_eq!(pixel(&after, 400, 460), WHITE);
}

#[test]
fn colors_arrive_in_androids_order() {
    let mut note = note();
    note.set_tool_look(Tool::Pen, 0xffff_0000, 10.0); // red
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    settle(&mut note);
    assert_eq!(pixel(&picture(&note), 400, 500), [255, 0, 0, 255]);
}

/// While writing, only small parts are drawn again. Put together they must
/// be the same picture as drawing everything.
#[test]
fn parts_drawn_while_writing_make_the_whole_picture() {
    for tool in [Tool::Pen, Tool::Highlighter] {
        let mut note = note();
        line(&mut note, (150.0, 420.0), (650.0, 580.0), true); // crossed below
        settle(&mut note);
        note.set_tool(tool);
        let mut shown = picture(&note);
        let mut small = 0;
        for i in 0..60 {
            let t = f64::from(i) / 60.0;
            let point = PenPoint {
                x: 150.0 + 500.0 * t,
                y: 500.0 + 120.0 * (t * 12.0).sin(),
                pressure: 0.3 + 0.5 * t,
                time_ms: 3000 + i64::from(i) * 8,
            };
            let action = if i == 0 { Action::Down } else { Action::Move };
            let Some(r) = note.pen(action, point, false) else {
                continue;
            };
            if r.width < WIDTH / 2 {
                small += 1;
            }
            let mut part = vec![0; (r.width * r.height * 4) as usize];
            note.draw(r, &mut part).unwrap();
            for row in 0..r.height {
                let from = (row * r.width * 4) as usize;
                let to = (((r.y + row) * WIDTH + r.x) * 4) as usize;
                let len = (r.width * 4) as usize;
                shown[to..to + len].copy_from_slice(&part[from..from + len]);
            }
        }
        assert!(small > 50, "{tool:?}: only {small} small parts");
        let whole = picture(&note);
        let different = shown
            .chunks(4)
            .zip(whole.chunks(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8))
            .count();
        assert_eq!(different, 0, "{tool:?}: pixels that differ");
    }
}

/// Highlights tint the paper and leave ink black, and crossing highlights
/// don't get darker.
#[test]
fn highlights_lie_under_the_ink() {
    let mut note = note();
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    note.set_tool(Tool::Highlighter);
    line(&mut note, (300.0, 400.0), (300.0, 600.0), true);
    line(&mut note, (200.0, 440.0), (600.0, 440.0), true);
    settle(&mut note);
    let after = picture(&note);
    assert!(is_ink(pixel(&after, 300, 500)));
    let highlight = pixel(&after, 300, 560);
    assert_eq!(highlight, [255, 238, 0, 255]);
    assert_eq!(pixel(&after, 300, 440), highlight, "where two cross");
}

#[test]
fn undo_redo_and_the_eraser_end() {
    let mut note = note();
    assert!(!note.can_undo());
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    assert!(note.can_undo());
    note.undo();
    settle(&mut note);
    assert_eq!(pixel(&picture(&note), 400, 500), WHITE);
    assert!(note.can_redo());
    note.redo();
    settle(&mut note);
    assert!(is_ink(pixel(&picture(&note), 400, 500)));

    // Upside down it erases, whatever the tool.
    for (i, action) in [Action::Down, Action::Move, Action::Up]
        .into_iter()
        .enumerate()
    {
        let point = PenPoint {
            x: 400.0,
            y: 480.0 + 20.0 * i as f64,
            pressure: 0.5,
            time_ms: 5000 + i as i64 * 8,
        };
        note.pen(action, point, true);
    }
    settle(&mut note);
    assert_eq!(pixel(&picture(&note), 400, 500), WHITE);
    // The tip still writes.
    line(&mut note, (200.0, 700.0), (600.0, 700.0), true);
    settle(&mut note);
    assert!(is_ink(pixel(&picture(&note), 400, 700)));
}

#[test]
fn saved_notes_open_the_same() {
    let mut note = note();
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    settle(&mut note);
    let bytes = note.save().unwrap();
    let mut opened = Note::open(&bytes).unwrap();
    opened.set_size(WIDTH, HEIGHT);
    opened.fit_width();
    settle(&mut opened);
    assert!(is_ink(pixel(&picture(&opened), 400, 500)));

    let error = Note::open(b"hello").unwrap_err();
    assert_eq!(format!("{error}"), "it is not a Vesper note");
}

/// Pinching keeps the spot between the fingers where it is.
#[test]
fn zoom_stays_at_the_fingers() {
    let mut note = note();
    // Far enough from the page's edges that nothing stops the view there.
    line(&mut note, (400.0, 480.0), (400.0, 520.0), true);
    settle(&mut note);
    let start = note.zoom_level();
    for _ in 0..10 {
        note.zoom(1.1, 400.0, 500.0);
    }
    note.zoom_done();
    settle(&mut note);
    assert!((note.zoom_level() / start - 1.1f64.powi(10)).abs() < 1e-6);
    assert!(is_ink(pixel(&picture(&note), 400, 500)));
}

/// A touch Android takes away must not leave the pen down.
#[test]
fn a_cancelled_touch_ends_the_line() {
    let mut note = note();
    line(&mut note, (200.0, 300.0), (400.0, 300.0), false);
    let point = PenPoint {
        x: 400.0,
        y: 300.0,
        pressure: 0.0,
        time_ms: 9000,
    };
    note.pen(Action::Cancel, point, false);
    assert_eq!(note.pen(Action::Move, point, false), None);
    assert_eq!(note.pen(Action::Up, point, false), None);
}

/// Two fingers zoom, even if the first one had begun to write.
#[test]
fn a_discarded_touch_leaves_nothing() {
    let mut note = note();
    line(&mut note, (200.0, 500.0), (600.0, 500.0), true);
    line(&mut note, (200.0, 300.0), (400.0, 300.0), false);
    let point = PenPoint {
        x: 400.0,
        y: 300.0,
        pressure: 0.0,
        time_ms: 9000,
    };
    note.pen(Action::Discard, point, false);
    settle(&mut note);
    let after = picture(&note);
    assert_eq!(pixel(&after, 300, 300), WHITE);
    assert!(is_ink(pixel(&after, 400, 500)), "the line before stays");
}

/// Speed on a real note: `VESPER_NOTE=/path/to/copy.vspr cargo test
/// --release -p vesper-android -- --ignored --nocapture`
#[test]
#[ignore = "speed test: run by hand with VESPER_NOTE"]
fn speed() {
    let bytes = std::fs::read(std::env::var("VESPER_NOTE").unwrap()).unwrap();
    let start = Instant::now();
    let mut note = Note::open(&bytes).unwrap();
    println!("open: {:?}", start.elapsed());
    let (width, height) = (1440, 2960); // a phone
    note.set_size(width, height);
    note.fit_width();
    settle(&mut note);
    println!("first view: {:?}", start.elapsed());
    let all = Region {
        x: 0,
        y: 0,
        width,
        height,
    };
    let mut pixels = vec![0; (width * height * 4) as usize];
    let start = Instant::now();
    for _ in 0..10 {
        note.draw(all, &mut pixels).unwrap();
    }
    println!("whole view: {:?}", start.elapsed() / 10);
    if let Ok(path) = std::env::var("VESPER_PICTURE") {
        std::fs::write(path, &pixels).unwrap(); // raw RGBA, 1440 × 2960
    }
    for tool in [Tool::Pen, Tool::Highlighter] {
        note.set_tool(tool);
        let start = Instant::now();
        let regions = line(&mut note, (300.0, 900.0), (1100.0, 1000.0), false);
        for r in &regions[1..] {
            note.draw(*r, &mut pixels).unwrap();
        }
        println!("{tool:?}, one move: {:?}", start.elapsed() / 30);
        let end = PenPoint {
            x: 1100.0,
            y: 1000.0,
            pressure: 0.0,
            time_ms: 2000,
        };
        note.pen(Action::Up, end, false);
        settle(&mut note);
    }
}
