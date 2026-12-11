//! Design tokens (the prototype's `THEMES`, `ACCENTS` and `H` chip table) as ratatui colours,
//! ported from aikill's `theme.rs`, with an ANSI-16 fallback for terminals without truecolor.
//!
//! Truecolor detection: `COLORTERM=truecolor|24bit`. Without it, tokens fall back to the
//! terminal's own named palette.

use aigrep_core::{Family, HarnessId, Role, Support};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Teal,
    Indigo,
    Amber,
}

impl Accent {
    /// `T` cycles teal → indigo → amber.
    pub fn next(self) -> Self {
        match self {
            Accent::Teal => Accent::Indigo,
            Accent::Indigo => Accent::Amber,
            Accent::Amber => Accent::Teal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Accent::Teal => "teal",
            Accent::Indigo => "indigo",
            Accent::Amber => "amber",
        }
    }
}

/// Whether the terminal advertises truecolor support.
pub fn truecolor_supported() -> bool {
    std::env::var("COLORTERM")
        .map(|v| v == "truecolor" || v == "24bit")
        .unwrap_or(false)
}

type Rgb = (u8, u8, u8);

const fn hex(v: u32) -> Rgb {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn c(truecolor: bool, rgb: Rgb, fallback: Color) -> Color {
    if truecolor {
        Color::Rgb(rgb.0, rgb.1, rgb.2)
    } else {
        fallback
    }
}

/// The full token set for one theme, accent and colour depth.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub mode: ThemeMode,
    pub truecolor: bool,
    pub bg: Color,
    pub panel: Color,
    pub panel_alt: Color,
    pub fg: Color,
    pub dim: Color,
    pub faint: Color,
    pub border: Color,
    pub sel: Color,
    pub sel_fg: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
    pub info: Color,
    pub header_bg: Color,
    pub accent: Color,
}

impl Palette {
    pub fn new(mode: ThemeMode, accent: Accent, truecolor: bool) -> Self {
        let t = truecolor;
        let accent = accent_color(accent, mode, t);
        match mode {
            ThemeMode::Dark => Palette {
                mode,
                truecolor,
                bg: c(t, hex(0x101013), Color::Reset),
                panel: c(t, hex(0x16161b), Color::Reset),
                panel_alt: c(t, hex(0x1c1c23), Color::Black),
                fg: c(t, hex(0xd7d7dc), Color::White),
                dim: c(t, hex(0x8b8b95), Color::Gray),
                faint: c(t, hex(0x5b5b65), Color::DarkGray),
                border: c(t, hex(0x2c2c35), Color::DarkGray),
                sel: c(t, hex(0x23232e), Color::DarkGray),
                sel_fg: c(t, hex(0xf0f0f5), Color::White),
                good: c(t, hex(0x84d48f), Color::Green),
                warn: c(t, hex(0xe3b673), Color::Yellow),
                bad: c(t, hex(0xef8c7d), Color::Red),
                info: c(t, hex(0x7cc2e8), Color::Cyan),
                header_bg: c(t, hex(0x0b0b0e), Color::Black),
                accent,
            },
            ThemeMode::Light => Palette {
                mode,
                truecolor,
                bg: c(t, hex(0xf4f1ea), Color::Reset),
                panel: c(t, hex(0xfbf9f4), Color::Reset),
                panel_alt: c(t, hex(0xefece4), Color::Gray),
                fg: c(t, hex(0x2c2a26), Color::Black),
                dim: c(t, hex(0x76726a), Color::DarkGray),
                faint: c(t, hex(0xa8a397), Color::Gray),
                border: c(t, hex(0xddd8cc), Color::Gray),
                sel: c(t, hex(0xe8e3d6), Color::Gray),
                sel_fg: c(t, hex(0x1b1a17), Color::Black),
                good: c(t, hex(0x2f8a3f), Color::Green),
                warn: c(t, hex(0xa9701a), Color::Yellow),
                bad: c(t, hex(0xcb5341), Color::Red),
                info: c(t, hex(0x2f76a8), Color::Blue),
                header_bg: c(t, hex(0xebe7dd), Color::Gray),
                accent,
            },
        }
    }

    /// `[fg, bg]` of a harness chip (the prototype's `H[h].d` / `H[h].l`).
    pub fn chip(&self, h: HarnessId) -> (Color, Color) {
        if !self.truecolor {
            let i = HarnessId::ALL.iter().position(|x| *x == h).unwrap_or(0);
            return (Color::Black, ANSI_CHIPS[i % ANSI_CHIPS.len()]);
        }
        let (dark, light) = chip_hex(h);
        let (fg, bg) = match self.mode {
            ThemeMode::Dark => dark,
            ThemeMode::Light => light,
        };
        let (fg, bg) = (hex(fg), hex(bg));
        (Color::Rgb(fg.0, fg.1, fg.2), Color::Rgb(bg.0, bg.1, bg.2))
    }

    /// The colour of a role glyph (`glyph()` in the prototype).
    pub fn role(&self, role: Role) -> Color {
        match role {
            Role::User => self.accent,
            Role::Agent => self.info,
            Role::Tool | Role::Code => self.dim,
            Role::Shell => self.good,
            Role::Diff => self.warn,
        }
    }

    /// The support dot and its colour: `●` full, `◐` partial, `○` experimental.
    pub fn support_dot(&self, support: Support) -> (&'static str, Color) {
        match support {
            Support::Full => ("●", self.good),
            Support::Partial => ("◐", self.warn),
            Support::Experimental => ("○", self.dim),
        }
    }

    /// Blends `color` toward the theme's backdrop by `f` (the prototype's `dimHex`). Named
    /// colours (no truecolor) dim to dark grey.
    pub fn dim_toward_bg(&self, color: Color, f: f32) -> Color {
        let base = match self.mode {
            ThemeMode::Dark => 6.0,
            ThemeMode::Light => 236.0,
        };
        match color {
            Color::Rgb(r, g, b) => {
                let m = |v: u8| (v as f32 * (1.0 - f) + base * f).round() as u8;
                Color::Rgb(m(r), m(g), m(b))
            }
            Color::Reset => Color::Reset,
            _ => Color::DarkGray,
        }
    }

    /// How much a modal dims the frame behind it.
    pub fn backdrop_dim(&self) -> f32 {
        match self.mode {
            ThemeMode::Dark => 0.45,
            ThemeMode::Light => 0.5,
        }
    }
}

fn accent_color(accent: Accent, mode: ThemeMode, truecolor: bool) -> Color {
    let (dark, light, fallback) = match accent {
        Accent::Teal => (0x5fd6bf, 0x1c9685, Color::Cyan),
        Accent::Indigo => (0x93a4ff, 0x5159d4, Color::Blue),
        Accent::Amber => (0xe6b552, 0xb07414, Color::Yellow),
    };
    match mode {
        ThemeMode::Dark => c(truecolor, hex(dark), fallback),
        ThemeMode::Light => c(truecolor, hex(light), fallback),
    }
}

const ANSI_CHIPS: &[Color] = &[
    Color::Red,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Cyan,
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::LightBlue,
    Color::LightMagenta,
    Color::LightCyan,
];

type ChipPair = (u32, u32);

/// `((dark fg, dark bg), (light fg, light bg))`, copied from the prototype's `H` table.
fn chip_hex(h: HarnessId) -> (ChipPair, ChipPair) {
    use HarnessId::*;
    match h {
        Cla => ((0xf2a57e, 0x45210f), (0x9c4a24, 0xf7dccd)),
        Cdx => ((0x8fe0c9, 0x0f3a31), (0x0d6352, 0xcdeee4)),
        Agy => ((0xf6dca2, 0x4a3a12), (0x6b4c0a, 0xfaefd5)),
        Cpc => ((0xc3a8f2, 0x2c1f47), (0x5b3a9e, 0xe8ddf7)),
        Cpv => ((0xd9c8f7, 0x3a2c57), (0x4a2f85, 0xf0e8fb)),
        Grk => ((0xd9d9e2, 0x2f2f38), (0x34343c, 0xe4e4ea)),
        Vib => ((0xf497a6, 0x47161f), (0x9b2c43, 0xf8d8de)),
        Cur => ((0x8cbcf0, 0x102f4f), (0x245f99, 0xd6e6f7)),
        Dvn => ((0x93d3f0, 0x0f3546), (0x17637f, 0xd2ecf6)),
        Kir => ((0xa9b9f6, 0x1a2350), (0x34479f, 0xdde2f9)),
        Zed => ((0xb9cae2, 0x25303f), (0x41536f, 0xe2e8f0)),
        Opc => ((0x9ddf8c, 0x173a12), (0x2d6f20, 0xd8f0d1)),
        Aid => ((0xbde38f, 0x2b3a12), (0x4a6f1a, 0xe5f1d3)),
        Cln => ((0x8fe2b4, 0x123a26), (0x1c6e45, 0xd3f1e1)),
        Fdr => ((0x93dbc0, 0x143a2f), (0x22684f, 0xd5efe5)),
        Qwn => ((0xc4eaa6, 0x2a3d1c), (0x456b25, 0xe6f3da)),
        Kil => ((0xb0d98c, 0x263a14), (0x3f6a1c, 0xe0efd2)),
        Gse => ((0x9fe6c9, 0x143c30), (0x1f6a52, 0xd6f2e7)),
        Cnt => ((0xd8eea8, 0x383f1b), (0x5a6a1e, 0xeef4d6)),
    }
}

/// The family's display name (the prototype's `FAMS`).
pub fn family_name(f: Family) -> &'static str {
    match f {
        Family::Anthropic => "Anthropic",
        Family::OpenAi => "OpenAI",
        Family::Google => "Google",
        Family::GitHub => "GitHub",
        Family::XAi => "xAI",
        Family::Mistral => "Mistral",
        Family::Editors => "Editors",
        Family::Oss => "Open-source / other",
    }
}

pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_the_design_table() {
        let dark = Palette::new(ThemeMode::Dark, Accent::Teal, true);
        assert_eq!(dark.bg, Color::Rgb(0x10, 0x10, 0x13));
        assert_eq!(dark.accent, Color::Rgb(0x5f, 0xd6, 0xbf));
        let light = Palette::new(ThemeMode::Light, Accent::Amber, true);
        assert_eq!(light.header_bg, Color::Rgb(0xeb, 0xe7, 0xdd));
        assert_eq!(light.accent, Color::Rgb(0xb0, 0x74, 0x14));
        assert_eq!(
            light.chip(HarnessId::Cla),
            (Color::Rgb(0x9c, 0x4a, 0x24), Color::Rgb(0xf7, 0xdc, 0xcd))
        );
    }

    #[test]
    fn without_truecolor_tokens_fall_back_to_named_colours() {
        let p = Palette::new(ThemeMode::Dark, Accent::Indigo, false);
        assert_eq!(p.accent, Color::Blue);
        assert!(!matches!(p.chip(HarnessId::Cdx).1, Color::Rgb(..)));
    }

    #[test]
    fn dimming_blends_toward_the_backdrop() {
        let p = Palette::new(ThemeMode::Dark, Accent::Teal, true);
        assert_eq!(
            p.dim_toward_bg(Color::Rgb(206, 206, 206), 0.5),
            Color::Rgb(106, 106, 106)
        );
    }
}
