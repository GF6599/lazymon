//! The colours. Rose Pine (main) matches `~/.claude/scripts/doc.css`, which owns the palette for
//! every personal tool, so a colour change starts there.

use ratatui::style::Color;

/// The colours of a theme, each named by the Rose Pine role it fills.
#[derive(Debug, PartialEq, Eq)]
pub struct Palette {
    /// The ground of the screen.
    pub base: Color,
    /// The ground of a panel.
    pub surface: Color,
    pub overlay: Color,
    pub muted: Color,
    pub subtle: Color,
    pub text: Color,
    pub love: Color,
    pub gold: Color,
    pub rose: Color,
    pub pine: Color,
    pub foam: Color,
    pub iris: Color,
    pub leaf: Color,
    pub highlight_med: Color,
    pub highlight_high: Color,
}

impl Palette {
    /// The bracket marker and the lit corners of the focused panel.
    pub fn marker(&self) -> Color {
        self.gold
    }

    /// The item that the marker marks.
    pub fn marked(&self) -> Color {
        self.iris
    }

    /// The 1px frame of a panel.
    pub fn border(&self) -> Color {
        self.highlight_med
    }
}

pub const ROSE_PINE: Palette = Palette {
    base: Color::Rgb(0x19, 0x17, 0x24),
    surface: Color::Rgb(0x1f, 0x1d, 0x2e),
    overlay: Color::Rgb(0x26, 0x23, 0x3a),
    muted: Color::Rgb(0x6e, 0x6a, 0x86),
    subtle: Color::Rgb(0x90, 0x8c, 0xaa),
    text: Color::Rgb(0xe0, 0xde, 0xf4),
    love: Color::Rgb(0xeb, 0x6f, 0x92),
    gold: Color::Rgb(0xf6, 0xc1, 0x77),
    rose: Color::Rgb(0xeb, 0xbc, 0xba),
    pine: Color::Rgb(0x31, 0x74, 0x8f),
    foam: Color::Rgb(0x9c, 0xcf, 0xd8),
    iris: Color::Rgb(0xc4, 0xa7, 0xe7),
    // Upstream rose-pine/neovim c4b55e8, 2024-07-21. The palette's only green.
    leaf: Color::Rgb(0x95, 0xb1, 0xac),
    highlight_med: Color::Rgb(0x40, 0x3d, 0x52),
    highlight_high: Color::Rgb(0x52, 0x4f, 0x67),
};
