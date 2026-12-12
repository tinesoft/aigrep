//! The README's screenshots and demo GIF, drawn by the real TUI on the test fixtures.
//!
//! Ignored: it writes one SVG per frame for `tools/scripts/render-media.mjs`, which runs it
//! (`AIGREP_MEDIA_DIR=<dir> cargo test -p aigrep --test readme_media -- --ignored`) and turns
//! the SVGs into the PNGs and the GIF under `assets/images`.

mod common;

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use common::Harness;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::{Color, Modifier};

// Whole-pixel cells: DejaVu Sans Mono's advance is 0.602em, and its box-drawing and block
// glyphs span ascent + descent = 1.164em, so they meet across rows.
const FONT: f32 = 10.0 / 0.602;
const CELL_W: f32 = 10.0;
const CELL_H: f32 = FONT * 1.164;
const BASELINE: f32 = FONT * 0.928;
const PAD: f32 = 14.0;

/// One RGB hex for a ratatui colour; `None` for `Reset`.
fn hex(color: Color) -> Option<String> {
    let rgb = match color {
        Color::Reset => return None,
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Black => (0, 0, 0),
        Color::Red => (205, 49, 49),
        Color::Green => (13, 188, 121),
        Color::Yellow => (229, 229, 16),
        Color::Blue => (36, 114, 200),
        Color::Magenta => (188, 63, 188),
        Color::Cyan => (17, 168, 205),
        Color::Gray => (229, 229, 229),
        Color::DarkGray => (102, 102, 102),
        Color::LightRed => (241, 76, 76),
        Color::LightGreen => (35, 209, 139),
        Color::LightYellow => (245, 245, 67),
        Color::LightBlue => (59, 142, 234),
        Color::LightMagenta => (214, 112, 214),
        Color::LightCyan => (41, 184, 219),
        Color::White => (255, 255, 255),
        Color::Indexed(_) => (128, 128, 128),
    };
    Some(format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The frame as an SVG: one rect per background run, one `<text>` per run of same-styled
/// glyphs, each glyph pinned to its cell.
fn svg(buf: &Buffer) -> String {
    let area = buf.area;
    let width = PAD * 2.0 + CELL_W * area.width as f32;
    let height = PAD * 2.0 + CELL_H * area.height as f32;
    // The App paints every cell's background; the corner's is the theme's.
    let page = hex(buf[(0, 0)].bg).unwrap_or_else(|| "#101013".into());
    let ink = "#d7d7dc".to_string();
    let mut out = String::new();
    write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.1} {height:.1}" font-family="JetBrains Mono, DejaVu Sans Mono, monospace" font-size="{FONT:.3}">"#
    )
    .unwrap();
    write!(
        out,
        r#"<rect width="100%" height="100%" rx="10" fill="{page}"/>"#
    )
    .unwrap();
    for y in 0..area.height {
        let top = PAD + CELL_H * y as f32;
        let colours: Vec<(String, String)> = (0..area.width)
            .map(|x| {
                let cell = &buf[(x, y)];
                let fg = hex(cell.fg).unwrap_or_else(|| ink.clone());
                let bg = hex(cell.bg).unwrap_or_else(|| page.clone());
                if cell.modifier.contains(Modifier::REVERSED) {
                    (bg, fg)
                } else {
                    (fg, bg)
                }
            })
            .collect();
        // Backgrounds.
        let mut x = 0;
        while x < area.width {
            let bg = &colours[x as usize].1;
            let start = x;
            while x < area.width && &colours[x as usize].1 == bg {
                x += 1;
            }
            if *bg != page {
                write!(
                    out,
                    r#"<rect shape-rendering="crispEdges" x="{:.2}" y="{top:.2}" width="{:.2}" height="{:.2}" fill="{bg}"/>"#,
                    PAD + CELL_W * start as f32,
                    CELL_W * (x - start) as f32 + 0.3,
                    CELL_H + 0.3,
                )
                .unwrap();
            }
        }
        // Glyphs.
        let style = |x: u16| {
            let cell = &buf[(x, y)];
            (
                colours[x as usize].0.clone(),
                cell.modifier.contains(Modifier::BOLD),
                cell.modifier.contains(Modifier::ITALIC),
                cell.modifier.contains(Modifier::UNDERLINED),
            )
        };
        let mut x = 0;
        while x < area.width {
            // Full blocks (meters, bars) as rects: glyphs leave hairline seams between cells.
            let blank = |x: u16| {
                let sym = buf[(x, y)].symbol();
                sym.trim().is_empty() || sym == "█"
            };
            if buf[(x, y)].symbol() == "█" {
                write!(
                    out,
                    r#"<rect shape-rendering="crispEdges" x="{:.2}" y="{top:.2}" width="{:.2}" height="{CELL_H:.2}" fill="{}"/>"#,
                    PAD + CELL_W * x as f32,
                    CELL_W + 0.3,
                    style(x).0,
                )
                .unwrap();
            }
            if blank(x) {
                x += 1;
                continue;
            }
            let run = style(x);
            let mut glyphs = String::new();
            let mut xs = Vec::new();
            while x < area.width && !blank(x) && style(x) == run {
                let sym = buf[(x, y)].symbol();
                for _ in sym.chars() {
                    xs.push(format!("{:.2}", PAD + CELL_W * x as f32));
                }
                glyphs.push_str(sym);
                x += 1;
            }
            let (fg, bold, italic, underline) = run;
            write!(
                out,
                r#"<text x="{}" y="{:.2}" fill="{fg}"{}{}{}>{}</text>"#,
                xs.join(" "),
                top + BASELINE,
                if bold { r#" font-weight="bold""# } else { "" },
                if italic {
                    r#" font-style="italic""#
                } else {
                    ""
                },
                if underline {
                    r#" text-decoration="underline""#
                } else {
                    ""
                },
                escape(&glyphs),
            )
            .unwrap();
        }
    }
    out.push_str("</svg>\n");
    out
}

struct Media {
    dir: PathBuf,
    frames: Vec<(String, u32)>,
}

impl Media {
    fn new() -> Self {
        let dir = PathBuf::from(
            std::env::var("AIGREP_MEDIA_DIR").expect("AIGREP_MEDIA_DIR: where to write"),
        );
        fs::create_dir_all(dir.join("demo")).unwrap();
        Media {
            dir,
            frames: Vec::new(),
        }
    }

    fn shot(&self, h: &mut Harness, name: &str) {
        fs::write(self.dir.join(format!("{name}.svg")), svg(&h.draw())).unwrap();
    }

    /// A demo frame shown for `ms` milliseconds.
    fn frame(&mut self, h: &mut Harness, ms: u32) {
        let name = format!("{:04}.svg", self.frames.len());
        fs::write(self.dir.join("demo").join(&name), svg(&h.draw())).unwrap();
        self.frames.push((name, ms));
    }

    fn key(&mut self, h: &mut Harness, code: KeyCode, ms: u32) {
        h.key(code);
        self.frame(h, ms);
    }

    fn typed(&mut self, h: &mut Harness, text: &str) {
        for c in text.chars() {
            self.key(h, KeyCode::Char(c), 90);
        }
    }

    fn finish(&self) {
        let list: String = self
            .frames
            .iter()
            .map(|(name, ms)| format!("{name} {ms}\n"))
            .collect();
        fs::write(self.dir.join("demo/frames.txt"), list).unwrap();
    }
}

#[test]
#[ignore = "writes the README media; run by tools/scripts/render-media.mjs"]
fn readme_media() {
    let mut m = Media::new();

    // Screenshots.
    let mut h = Harness::new();
    m.shot(&mut h, "start");
    h.search("retry");
    m.shot(&mut h, "results");
    h.key(KeyCode::Char('v'));
    m.shot(&mut h, "reader");
    let mut h = Harness::new();
    h.search("rate limit");
    for (key, name) in [
        ('2', "split"),
        ('3', "tree"),
        ('4', "timeline"),
        ('i', "sources"),
    ] {
        h.key(KeyCode::Char(key));
        m.shot(&mut h, name);
    }
    h.key(KeyCode::Char('1'));
    h.key(KeyCode::Char('t'));
    m.shot(&mut h, "results-light");

    // The demo: search, move through the hits, read one, then each layout.
    let mut h = Harness::new();
    m.frame(&mut h, 1600);
    m.typed(&mut h, "retry");
    m.frame(&mut h, 500);
    m.key(&mut h, KeyCode::Enter, 1800);
    m.key(&mut h, KeyCode::Down, 700);
    m.key(&mut h, KeyCode::Down, 700);
    m.key(&mut h, KeyCode::Down, 1200);
    m.key(&mut h, KeyCode::Char('v'), 2400);
    m.key(&mut h, KeyCode::Esc, 900);
    m.key(&mut h, KeyCode::Char('/'), 400);
    h.ctrl('u');
    m.frame(&mut h, 400);
    m.typed(&mut h, "rate limit");
    m.key(&mut h, KeyCode::Enter, 1400);
    m.key(&mut h, KeyCode::Char('2'), 2200);
    m.key(&mut h, KeyCode::Char('3'), 2200);
    m.key(&mut h, KeyCode::Char('4'), 2200);
    m.key(&mut h, KeyCode::Char('i'), 2200);
    m.key(&mut h, KeyCode::Char('1'), 1000);
    m.key(&mut h, KeyCode::Char('t'), 1600);
    m.key(&mut h, KeyCode::Char('T'), 2400);
    m.finish();
}
