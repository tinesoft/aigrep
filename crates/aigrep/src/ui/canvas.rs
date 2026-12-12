//! The prototype's cell-buffer drawing API (`put/text/fill/box/inset/rtext/chip/meter/bar`) over
//! a ratatui `Buffer`, so each `draw*()` method ports line by line. Coordinates are signed and
//! anything outside the frame is clipped, which is what lets the screens degrade below 132×40.

use aigrep_core::HarnessId;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use crate::theme::Palette;

pub struct Canvas<'a> {
    buf: &'a mut Buffer,
    pub p: Palette,
}

/// Number of cells a string takes (every glyph aigrep draws is one cell wide).
pub fn width(s: &str) -> i32 {
    s.chars().count() as i32
}

/// `s` cut to `w` cells, ending in `…` when cut (the prototype's `clip`).
pub fn clip(s: &str, w: i32) -> String {
    let n = width(s);
    if n <= w {
        return s.to_string();
    }
    if w <= 1 {
        return s.chars().take(w.max(0) as usize).collect();
    }
    let mut out: String = s.chars().take((w - 1) as usize).collect();
    out.push('…');
    out
}

impl<'a> Canvas<'a> {
    pub fn new(buf: &'a mut Buffer, p: Palette) -> Self {
        Canvas { buf, p }
    }

    pub fn cols(&self) -> i32 {
        self.buf.area.width as i32
    }

    pub fn rows(&self) -> i32 {
        self.buf.area.height as i32
    }

    fn cell(&mut self, x: i32, y: i32) -> Option<&mut ratatui::buffer::Cell> {
        if x < 0 || y < 0 || x >= self.cols() || y >= self.rows() {
            return None;
        }
        let a = self.buf.area;
        Some(&mut self.buf[(a.x + x as u16, a.y + y as u16)])
    }

    /// One glyph. `bg: None` keeps the cell's background.
    pub fn put(&mut self, x: i32, y: i32, ch: char, fg: Color, bg: Option<Color>, bold: bool) {
        if let Some(c) = self.cell(x, y) {
            let mut s = [0u8; 4];
            c.set_symbol(ch.encode_utf8(&mut s));
            c.fg = fg;
            if let Some(bg) = bg {
                c.bg = bg;
            }
            if bold {
                c.modifier = Modifier::BOLD;
            } else {
                c.modifier = Modifier::empty();
            }
        }
    }

    /// Writes `s` from `x`; returns its width.
    pub fn text(
        &mut self,
        x: i32,
        y: i32,
        s: &str,
        fg: Color,
        bg: Option<Color>,
        bold: bool,
    ) -> i32 {
        let mut i = 0;
        for ch in s.chars() {
            self.put(x + i, y, ch, fg, bg, bold);
            i += 1;
        }
        i
    }

    /// Writes `s` so that it ends at column `xr`; returns its first column.
    pub fn rtext(
        &mut self,
        xr: i32,
        y: i32,
        s: &str,
        fg: Color,
        bg: Option<Color>,
        bold: bool,
    ) -> i32 {
        let x = xr - width(s) + 1;
        self.text(x, y, s, fg, bg, bold);
        x
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, bg: Color) {
        for j in 0..h {
            for i in 0..w {
                if let Some(c) = self.cell(x + i, y + j) {
                    c.set_symbol(" ");
                    c.bg = bg;
                    c.modifier = Modifier::empty();
                }
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, fg: Color) {
        for i in 0..w {
            self.put(x + i, y, '─', fg, None, false);
        }
    }

    /// A rounded box with an optional `┤ title ├`.
    pub fn boxed(
        &mut self,
        r: Rect32,
        title: Option<&str>,
        fg: Color,
        title_fg: Color,
        bold: bool,
    ) {
        let Rect32 { x, y, w, h } = r;
        if w < 2 || h < 2 {
            return;
        }
        self.put(x, y, '╭', fg, None, false);
        self.put(x + w - 1, y, '╮', fg, None, false);
        self.put(x, y + h - 1, '╰', fg, None, false);
        self.put(x + w - 1, y + h - 1, '╯', fg, None, false);
        for i in 1..w - 1 {
            self.put(x + i, y, '─', fg, None, false);
            self.put(x + i, y + h - 1, '─', fg, None, false);
        }
        for j in 1..h - 1 {
            self.put(x, y + j, '│', fg, None, false);
            self.put(x + w - 1, y + j, '│', fg, None, false);
        }
        if let Some(title) = title {
            let t = clip(title, w - 8);
            self.put(x + 2, y, '┤', fg, None, false);
            self.text(x + 3, y, &format!(" {t} "), title_fg, None, bold);
            self.put(x + 3 + width(&t) + 2, y, '├', fg, None, false);
        }
    }

    /// `┤ s ├` on a border; returns its width.
    pub fn inset(&mut self, x: i32, y: i32, s: &str, fg: Color, bold: bool) -> i32 {
        let border = self.p.border;
        self.put(x, y, '┤', border, None, false);
        self.text(x + 1, y, &format!(" {s} "), fg, None, bold);
        self.put(x + 2 + width(s) + 1, y, '├', border, None, false);
        width(s) + 4
    }

    /// ` xxx ` in the harness colours; returns 5.
    pub fn chip(&mut self, x: i32, y: i32, h: HarnessId) -> i32 {
        let (fg, bg) = self.p.chip(h);
        self.text(x, y, &format!(" {} ", h.code()), fg, Some(bg), true)
    }

    /// A chip blended toward the background (a harness that isn't found); returns 5.
    pub fn chip_faint(&mut self, x: i32, y: i32, h: HarnessId) -> i32 {
        let (fg, bg) = self.p.chip(h);
        let (fg, bg) = (
            self.p.dim_toward_bg(fg, 0.55),
            self.p.dim_toward_bg(bg, 0.55),
        );
        self.text(x, y, &format!(" {} ", h.code()), fg, Some(bg), true)
    }

    /// An `▰▱` meter, at least one cell filled.
    pub fn meter(&mut self, x: i32, y: i32, v: f32, w: i32, bg: Option<Color>) {
        let f = ((v * w as f32).round() as i32).clamp(1, w);
        let (accent, border) = (self.p.accent, self.p.border);
        self.text(x, y, &"▰".repeat(f as usize), accent, bg, false);
        self.text(x + f, y, &"▱".repeat((w - f) as usize), border, bg, false);
    }

    /// A `█░` bar; any non-zero value shows one cell.
    pub fn bar(&mut self, x: i32, y: i32, v: f32, w: i32, col: Color, bg: Option<Color>) {
        let min = if v > 0.0 { 1 } else { 0 };
        let f = ((v * w as f32).round() as i32).clamp(min, w.max(0));
        let border = self.p.border;
        self.text(x, y, &"█".repeat(f as usize), col, bg, false);
        self.text(
            x + f,
            y,
            &"░".repeat((w - f).max(0) as usize),
            border,
            bg,
            false,
        );
    }

    /// Dims everything drawn so far toward the backdrop (under a modal).
    pub fn dim_all(&mut self) {
        let f = self.p.backdrop_dim();
        let p = self.p;
        let area = self.buf.area;
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                let c = &mut self.buf[(x, y)];
                let bg = if c.bg == Color::Reset { p.bg } else { c.bg };
                c.fg = p.dim_toward_bg(c.fg, f);
                c.bg = p.dim_toward_bg(bg, f);
                c.modifier = Modifier::empty();
            }
        }
    }

    /// The style of a cell (tests and debugging).
    pub fn style_at(&self, x: u16, y: u16) -> Style {
        self.buf[(x, y)].style()
    }
}

/// A rectangle with signed coordinates, like the prototype's `{x, y, w, h}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect32 {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect32 {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect32 { x, y, w, h }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}
