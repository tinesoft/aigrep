//! Rendering, one module per prototype `draw*()` method. `App` owns every transition; this
//! module draws it and registers clickable regions in `App::hits`, rebuilt each frame.
//!
//! Screen grid at 132×40 (the prototype's): header row 0 · query box rows 2–6 · content rows
//! 8–35 · key hints row 37 · status row 39 · side margins 3 columns. Smaller terminals keep the
//! same top rows and give the content what is left; below [`MIN_W`]×[`MIN_H`] only a "terminal
//! too small" message is drawn.

pub mod canvas;
pub mod chrome;
pub mod hit;
pub mod modals;
pub mod reader;
pub mod rebuild;
pub mod results;
pub mod settings;
pub mod sources;
pub mod splash;
pub mod split;
pub mod start;
pub mod text;
pub mod timeline;
pub mod tree;

use ratatui::Frame;

use crate::app::{App, Screen};
use crate::theme::Palette;
use canvas::{Canvas, Rect32};

pub const MIN_W: u16 = 80;
pub const MIN_H: u16 = 24;

pub fn draw(app: &mut App, frame: &mut Frame) {
    app.hits.clear();
    let Some(mut c) = canvas(frame, app.palette()) else {
        return;
    };
    let (cols, rows) = (c.cols(), c.rows());
    if app.screen() == Screen::Splash {
        splash::draw(&mut c, app);
        return;
    }
    chrome::header(&mut c, app);
    match app.screen() {
        Screen::Start => start::draw(&mut c, app),
        Screen::Results => {
            chrome::query(&mut c, app);
            results::draw(&mut c, app, content(cols, rows));
        }
        Screen::Splash => {}
        Screen::Split => {
            chrome::query(&mut c, app);
            split::draw(&mut c, app, content(cols, rows));
        }
        Screen::Sources => sources::draw(&mut c, app, Rect32::new(3, 2, cols - 6, rows - 6)),
        Screen::Settings => settings::draw(&mut c, app, Rect32::new(3, 2, cols - 6, rows - 6)),
        Screen::Reader => reader::draw(&mut c, app, reader::area(cols, rows)),
        Screen::Tree => {
            chrome::query(&mut c, app);
            tree::draw(&mut c, app, content(cols, rows));
        }
        Screen::Timeline => {
            chrome::query(&mut c, app);
            timeline::draw(&mut c, app, content(cols, rows));
        }
    }
    chrome::hints(&mut c, app);
    chrome::status(&mut c, app);
    if app.toast().is_some() {
        chrome::toast(&mut c, app);
    }
    if let Some(modal) = app.modal() {
        modals::draw(&mut c, app, modal);
    }
}

/// The blank frame to draw on; `None`, with the message drawn, when the terminal is too small.
fn canvas<'a>(frame: &'a mut Frame, p: Palette) -> Option<Canvas<'a>> {
    let area = frame.area();
    let mut c = Canvas::new(frame.buffer_mut(), p);
    c.fill(0, 0, c.cols(), c.rows(), p.bg);
    if area.width < MIN_W || area.height < MIN_H {
        too_small(&mut c);
        return None;
    }
    Some(c)
}

/// The content area under the query box.
pub fn content(cols: i32, rows: i32) -> Rect32 {
    Rect32::new(3, 8, cols - 6, rows - 12)
}

fn too_small(c: &mut Canvas) {
    let (cols, rows) = (c.cols(), c.rows());
    let p = c.p;
    let lines = [
        "terminal too small".to_string(),
        format!("aigrep needs {MIN_W}×{MIN_H} · this one is {cols}×{rows}"),
    ];
    let y = rows / 2 - 1;
    for (i, l) in lines.iter().enumerate() {
        let x = (cols - canvas::width(l)) / 2;
        let (fg, bold) = if i == 0 {
            (p.warn, true)
        } else {
            (p.dim, false)
        };
        c.text(x.max(0), y + i as i32, l, fg, None, bold);
    }
}
