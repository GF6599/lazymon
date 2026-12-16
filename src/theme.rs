//! The Rose Pine palette. The values match `~/.claude/scripts/doc.css`, which owns the palette for
//! every personal tool, so a colour change starts there.

use ratatui::style::Color;

pub const BASE: Color = Color::Rgb(0x19, 0x17, 0x24);
pub const SURFACE: Color = Color::Rgb(0x1f, 0x1d, 0x2e);
pub const OVERLAY: Color = Color::Rgb(0x26, 0x23, 0x3a);
pub const MUTED: Color = Color::Rgb(0x6e, 0x6a, 0x86);
pub const SUBTLE: Color = Color::Rgb(0x90, 0x8c, 0xaa);
pub const TEXT: Color = Color::Rgb(0xe0, 0xde, 0xf4);
pub const LOVE: Color = Color::Rgb(0xeb, 0x6f, 0x92);
pub const GOLD: Color = Color::Rgb(0xf6, 0xc1, 0x77);
pub const ROSE: Color = Color::Rgb(0xeb, 0xbc, 0xba);
pub const PINE: Color = Color::Rgb(0x31, 0x74, 0x8f);
pub const FOAM: Color = Color::Rgb(0x9c, 0xcf, 0xd8);
pub const IRIS: Color = Color::Rgb(0xc4, 0xa7, 0xe7);
/// Upstream rose-pine/neovim c4b55e8, 2024-07-21. The palette's only green.
pub const LEAF: Color = Color::Rgb(0x95, 0xb1, 0xac);
pub const HL_MED: Color = Color::Rgb(0x40, 0x3d, 0x52);
pub const HL_HIGH: Color = Color::Rgb(0x52, 0x4f, 0x67);

/// The bracket marker and the lit corners of the focused panel.
pub const MARKER: Color = GOLD;
/// The item that the marker marks.
pub const MARKED: Color = IRIS;
/// The 1px frame of a panel.
pub const BORDER: Color = HL_MED;
