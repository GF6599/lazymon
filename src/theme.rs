//! The colours. Rose Pine (main) matches `~/.claude/scripts/doc.css`, which owns the palette for
//! every personal tool, so a colour change starts there.

use std::sync::LazyLock;

use ratatui::style::Color;

/// The colours of a theme, each named by the Rose Pine role it fills.
#[derive(Debug, PartialEq, Eq)]
pub struct Palette {
    /// The name in the config file.
    pub name: &'static str,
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
    /// One colour for every thin line, in place of the highlights that fill a ground.
    line: Option<Color>,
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

    /// The 1px frame of a panel, and the cells that a meter leaves unlit.
    pub fn border(&self) -> Color {
        self.line.unwrap_or(self.highlight_med)
    }

    /// The lines of the process tree.
    pub fn branch(&self) -> Color {
        self.line.unwrap_or(self.highlight_high)
    }

    /// This theme as it draws on `background`.
    pub fn on(&'static self, background: Background) -> &'static Self {
        match background {
            Background::Theme => self,
            Background::Terminal => OVER_TERMINAL
                .iter()
                .find(|theme| theme.name == self.name)
                .unwrap_or(self),
        }
    }

    /// Takes each faint colour one step toward the text. A bright wallpaper behind a transparent
    /// window lifts the ground to the brightness of the highlights, and a thin line in one of
    /// them is lost.
    fn over_terminal(&self) -> Self {
        Self {
            muted: self.subtle,
            subtle: between(self.subtle, self.text),
            line: Some(self.muted),
            ..*self
        }
    }
}

/// What shows behind the panels and between them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Background {
    /// The terminal's own background, so a transparent terminal stays transparent.
    #[default]
    Terminal,
    /// The base and the surface of the theme.
    Theme,
}

pub const ROSE_PINE: Palette = Palette {
    name: "rose-pine",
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
    line: None,
};

/// Catppuccin Mocha, from `palette.json` of catppuccin/palette. Panels are Mantle, as its style
/// guide has it for secondary panes. Rose takes Flamingo and Pine takes Sapphire.
pub const CATPPUCCIN_MOCHA: Palette = Palette {
    name: "catppuccin-mocha",
    base: Color::Rgb(0x1e, 0x1e, 0x2e),
    surface: Color::Rgb(0x18, 0x18, 0x25),
    overlay: Color::Rgb(0x31, 0x32, 0x44),
    muted: Color::Rgb(0x7f, 0x84, 0x9c),
    subtle: Color::Rgb(0xa6, 0xad, 0xc8),
    text: Color::Rgb(0xcd, 0xd6, 0xf4),
    love: Color::Rgb(0xf3, 0x8b, 0xa8),
    gold: Color::Rgb(0xf9, 0xe2, 0xaf),
    rose: Color::Rgb(0xf2, 0xcd, 0xcd),
    pine: Color::Rgb(0x74, 0xc7, 0xec),
    foam: Color::Rgb(0x89, 0xb4, 0xfa),
    iris: Color::Rgb(0xcb, 0xa6, 0xf7),
    leaf: Color::Rgb(0xa6, 0xe3, 0xa1),
    highlight_med: Color::Rgb(0x45, 0x47, 0x5a),
    highlight_high: Color::Rgb(0x58, 0x5b, 0x70),
    line: None,
};

/// Tokyo Night, from the night colours of folke/tokyonight.nvim. Muted is `dark5` and not the
/// comment colour, which is too dark to read on a panel. Rose takes orange.
pub const TOKYO_NIGHT: Palette = Palette {
    name: "tokyo-night",
    base: Color::Rgb(0x1a, 0x1b, 0x26),
    surface: Color::Rgb(0x16, 0x16, 0x1e),
    overlay: Color::Rgb(0x29, 0x2e, 0x42),
    muted: Color::Rgb(0x73, 0x7a, 0xa2),
    subtle: Color::Rgb(0xa9, 0xb1, 0xd6),
    text: Color::Rgb(0xc0, 0xca, 0xf5),
    love: Color::Rgb(0xf7, 0x76, 0x8e),
    gold: Color::Rgb(0xe0, 0xaf, 0x68),
    rose: Color::Rgb(0xff, 0x9e, 0x64),
    pine: Color::Rgb(0x7a, 0xa2, 0xf7),
    foam: Color::Rgb(0x7d, 0xcf, 0xff),
    iris: Color::Rgb(0xbb, 0x9a, 0xf7),
    leaf: Color::Rgb(0x9e, 0xce, 0x6a),
    highlight_med: Color::Rgb(0x3b, 0x42, 0x61),
    highlight_high: Color::Rgb(0x41, 0x48, 0x68),
    line: None,
};

/// Gruvbox Dark, from the bright colours of morhetz/gruvbox. Panels are `dark0_soft`, because the
/// frames and the quiet text are too weak on `dark1`. Foam takes blue, Pine aqua and Rose orange.
pub const GRUVBOX_DARK: Palette = Palette {
    name: "gruvbox-dark",
    base: Color::Rgb(0x28, 0x28, 0x28),
    surface: Color::Rgb(0x32, 0x30, 0x2f),
    overlay: Color::Rgb(0x3c, 0x38, 0x36),
    muted: Color::Rgb(0x92, 0x83, 0x74),
    subtle: Color::Rgb(0xa8, 0x99, 0x84),
    text: Color::Rgb(0xeb, 0xdb, 0xb2),
    love: Color::Rgb(0xfb, 0x49, 0x34),
    gold: Color::Rgb(0xfa, 0xbd, 0x2f),
    rose: Color::Rgb(0xfe, 0x80, 0x19),
    pine: Color::Rgb(0x8e, 0xc0, 0x7c),
    foam: Color::Rgb(0x83, 0xa5, 0x98),
    iris: Color::Rgb(0xd3, 0x86, 0x9b),
    leaf: Color::Rgb(0xb8, 0xbb, 0x26),
    highlight_med: Color::Rgb(0x50, 0x49, 0x45),
    highlight_high: Color::Rgb(0x66, 0x5c, 0x54),
    line: None,
};

/// Nord, from nordtheme/vim. Panels share `nord0` with the screen, because the red is too weak on
/// `nord1`. Muted and Subtle are not in the palette, which has no grey between `nord3`, too dark to
/// read here, and the text.
pub const NORD: Palette = Palette {
    name: "nord",
    base: Color::Rgb(0x2e, 0x34, 0x40),
    surface: Color::Rgb(0x2e, 0x34, 0x40),
    overlay: Color::Rgb(0x3b, 0x42, 0x52),
    muted: Color::Rgb(0x7b, 0x88, 0xa1),
    subtle: Color::Rgb(0x9a, 0xa5, 0xb9),
    text: Color::Rgb(0xd8, 0xde, 0xe9),
    love: Color::Rgb(0xbf, 0x61, 0x6a),
    gold: Color::Rgb(0xeb, 0xcb, 0x8b),
    rose: Color::Rgb(0xd0, 0x87, 0x70),
    pine: Color::Rgb(0x81, 0xa1, 0xc1),
    foam: Color::Rgb(0x88, 0xc0, 0xd0),
    iris: Color::Rgb(0xb4, 0x8e, 0xad),
    leaf: Color::Rgb(0xa3, 0xbe, 0x8c),
    highlight_med: Color::Rgb(0x43, 0x4c, 0x5e),
    highlight_high: Color::Rgb(0x4c, 0x56, 0x6a),
    line: None,
};

fn between(a: Color, b: Color) -> Color {
    match (a, b) {
        (Color::Rgb(r, g, b), Color::Rgb(r2, g2, b2)) => {
            Color::Rgb(r.midpoint(r2), g.midpoint(g2), b.midpoint(b2))
        }
        _ => a,
    }
}

/// Every theme, in the order of the key that goes to the next one.
pub const THEMES: [&Palette; 5] = [
    &ROSE_PINE,
    &CATPPUCCIN_MOCHA,
    &TOKYO_NIGHT,
    &GRUVBOX_DARK,
    &NORD,
];

static OVER_TERMINAL: LazyLock<[Palette; THEMES.len()]> =
    LazyLock::new(|| THEMES.map(Palette::over_terminal));

pub fn named(name: &str) -> Option<&'static Palette> {
    THEMES.into_iter().find(|theme| theme.name == name)
}

/// The theme after `theme`, around the end.
pub fn after(theme: &Palette) -> &'static Palette {
    let at = THEMES.iter().position(|other| *other == theme);
    THEMES[at.map_or(0, |at| (at + 1) % THEMES.len())]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic)]

    use super::*;

    /// The relative luminance of WCAG 2.
    fn luminance(colour: Color) -> f32 {
        let Color::Rgb(r, g, b) = colour else {
            panic!("{colour:?} is not an RGB colour");
        };
        let [r, g, b] = [r, g, b].map(|channel| {
            let c = f32::from(channel) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_colour_of_text_is_legible_on_a_panel_in_every_theme() {
        for theme in THEMES {
            for (role, colour) in [
                ("muted", theme.muted),
                ("subtle", theme.subtle),
                ("text", theme.text),
                ("love", theme.love),
                ("gold", theme.gold),
                ("rose", theme.rose),
                ("foam", theme.foam),
                ("iris", theme.iris),
                ("leaf", theme.leaf),
            ] {
                let ratio = contrast(colour, theme.surface);
                assert!(ratio >= 3.0, "{role} of {} has {ratio:.2}", theme.name);
            }
        }
    }

    #[test]
    fn an_idle_process_is_quieter_than_a_busy_one_in_every_theme() {
        for theme in THEMES {
            for background in [Background::Terminal, Background::Theme] {
                let palette = theme.on(background);
                let on_panel = |colour| contrast(colour, palette.surface);
                let steps = [palette.muted, palette.subtle, palette.text].map(on_panel);
                assert!(
                    steps.is_sorted_by(|quiet, busy| quiet < busy),
                    "{} on {background:?}: {steps:?}",
                    theme.name
                );
            }
        }
    }

    #[test]
    fn the_faint_parts_stand_out_more_over_a_half_transparent_window() {
        let grey = Color::Rgb(0x80, 0x80, 0x80);
        for theme in THEMES {
            let window = between(theme.base, grey);
            let faint = |palette: &Palette| {
                [
                    ("frame", palette.border()),
                    ("branch", palette.branch()),
                    ("note", palette.muted),
                    ("idle process", palette.subtle),
                ]
            };
            let painted = faint(theme.on(Background::Theme));
            let clear = faint(theme.on(Background::Terminal));
            for ((part, before), (_, after)) in painted.into_iter().zip(clear) {
                let (before, after) = (contrast(before, window), contrast(after, window));
                assert!(
                    after > before,
                    "{part} of {}: {before:.2} to {after:.2}",
                    theme.name
                );
            }
        }
    }
}
