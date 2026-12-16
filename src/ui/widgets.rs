//! The parts that every panel shares: the framed panel, the braille graph and the meter.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Block, BorderType, Borders, Widget};

use crate::app::{App, Pane, TICK};
use crate::theme::Palette;
use crate::ui::units::span;

/// The cell a meter fills.
const METER: &str = "■";

/// The samples that one cell of a braille graph holds side by side.
pub const SAMPLES: u16 = 2;
/// The first braille character, which has no dots.
pub const BRAILLE: char = '\u{2800}';

/// The braille bit of each dot, by dot row and by left or right column.
const DOTS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// Draws the frame of `pane` with its number and name, and returns the area inside. The number
/// is the key that goes to the pane, and the focused pane has it in the gold bracket. A pane that
/// shows the past says how long ago in gold, before `note` or in place of it.
pub fn pane(buf: &mut Buffer, area: Rect, app: &App, pane: Pane, note: &str) -> Rect {
    let theme = app.theme;
    let focused = app.focus == pane;
    let number = pane.number().to_string();
    // The blank cells before the name take the number and its bracket.
    let blank = if focused { "   " } else { "  " };
    let title = format!("{blank}{}", pane.name());
    let ago = app.back_in(pane).map(|back| {
        let time = TICK * u32::try_from(back).unwrap_or(u32::MAX);
        format!("{} ago", span(time.as_secs()))
    });
    let both = ago
        .as_ref()
        .filter(|_| !note.is_empty())
        .map(|ago| format!("{ago} · {note}"));
    let notes = [both.as_deref(), ago.as_deref(), Some(note)];
    let note = notes
        .into_iter()
        .flatten()
        .find(|note| note_fits(area, &title, note))
        .unwrap_or_default();
    let inner = panel(buf, theme, area, &title, note, focused);
    if inner.is_empty() {
        return inner;
    }
    if let Some(ago) = ago.as_ref().filter(|ago| note.starts_with(ago.as_str())) {
        let x = area.right() - 3 - cells(note);
        let marked = Rect::new(x, area.y, cells(ago), 1);
        buf.set_style(marked, Style::new().fg(theme.marker()));
    }
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let (open, shut, colour) = if focused {
        ("[", "]", theme.marked())
    } else {
        (" ", " ", theme.marker())
    };
    let room = usize::from(area.width - 4);
    let title = [
        (0, open, theme.marker()),
        (1, &number, colour),
        (2, shut, theme.marker()),
    ];
    for (cell, text, colour) in title.into_iter().take(room) {
        buf.set_string(area.x + 2 + cell, area.y, text, bold.fg(colour));
    }
    inner
}

fn cells(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or(u16::MAX)
}

/// Whether the top rule of a panel has room for `note` after `title`.
fn note_fits(area: Rect, title: &str, note: &str) -> bool {
    let corners_and_gaps = 9;
    u32::from(cells(title)) + u32::from(cells(note)) + corners_and_gaps <= u32::from(area.width)
}

/// Draws a filled panel with its lower-case title cut into the top rule, and returns the area
/// inside the frame. A focused panel lights its top-left and bottom-right corners in gold.
pub fn panel(
    buf: &mut Buffer,
    theme: &Palette,
    area: Rect,
    title: &str,
    note: &str,
    focused: bool,
) -> Rect {
    let area = area.intersection(buf.area);
    if area.width < 4 || area.height < 2 {
        return Rect::default();
    }
    Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(Style::new().fg(theme.border()))
        .style(Style::new().bg(theme.surface))
        .render(area, buf);
    let title_colour = if focused {
        theme.marked()
    } else {
        theme.subtle
    };
    let room = area.width - 4;
    buf.set_stringn(
        area.x + 2,
        area.y,
        format!(" {title} "),
        usize::from(room),
        Style::new().fg(title_colour).add_modifier(Modifier::BOLD),
    );
    if !note.is_empty() && note_fits(area, title, note) {
        buf.set_string(
            area.right() - 4 - cells(note),
            area.y,
            format!(" {note} "),
            Style::new().fg(theme.muted),
        );
    }
    if focused {
        let right = area.x + area.width - 1;
        let bottom = area.y + area.height - 1;
        for (x, y) in [
            (area.x, area.y),
            (area.x + 1, area.y),
            (area.x, area.y + 1),
            (right, bottom),
            (right - 1, bottom),
            (right, bottom - 1),
        ] {
            buf[(x, y)].set_fg(theme.marker());
        }
    }
    Rect::new(area.x + 1, area.y + 1, area.width - 2, area.height - 2)
}

/// Draws `series` as an area graph in braille, two samples per cell, newest at the right edge.
/// Each value is a share of `max`. The colours run from the bottom row to the top row.
pub fn braille(buf: &mut Buffer, area: Rect, series: &[f32], max: f32, colours: &[Color]) {
    let width = usize::from(area.width);
    let height = usize::from(area.height);
    if width == 0 || height == 0 || colours.is_empty() || max <= 0.0 {
        return;
    }
    let columns = width * 2;
    let shown = &series[series.len().saturating_sub(columns)..];
    let empty = columns - shown.len();
    let rows = height * 4;
    let filled: Vec<usize> = shown
        .iter()
        .map(|v| ((v / max).clamp(0.0, 1.0) * rows as f32).round() as usize)
        .collect();
    for row in 0..height {
        let colour = colours[(height - 1 - row) * colours.len() / height];
        for cell in 0..width {
            let mut code = 0;
            for (side, column) in [cell * 2, cell * 2 + 1].into_iter().enumerate() {
                let Some(height) = column.checked_sub(empty).map(|i| filled[i]) else {
                    continue;
                };
                for (dot, bits) in DOTS.iter().enumerate() {
                    if rows - (row * 4 + dot) <= height {
                        code |= bits[side];
                    }
                }
            }
            let symbol = char::from_u32(0x2800 + code)
                .filter(|_| code != 0)
                .unwrap_or(' ');
            let x = area.x + u16::try_from(cell).unwrap_or(u16::MAX);
            let y = area.y + u16::try_from(row).unwrap_or(u16::MAX);
            buf[(x, y)].set_char(symbol).set_fg(colour);
        }
    }
}

/// Draws a one-row meter filled to `percent`, in `colour`, or in love above 85 %.
pub fn meter(buf: &mut Buffer, theme: &Palette, area: Rect, percent: f32, colour: Color) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let colour = if percent > 85.0 { theme.love } else { colour };
    let full = ((percent / 100.0).clamp(0.0, 1.0) * f32::from(area.width)).round() as u16;
    for i in 0..area.width {
        let fg = if i < full {
            colour
        } else {
            theme.highlight_med
        };
        buf[(area.x + i, area.y)].set_symbol(METER).set_fg(fg);
    }
}

/// Draws `series` as one row of block heights, one sample per cell, newest at the right edge.
pub fn spark(buf: &mut Buffer, area: Rect, series: &[f32], max: f32, colour: Color) {
    const TICKS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let width = usize::from(area.width);
    if width == 0 || area.height == 0 || max <= 0.0 {
        return;
    }
    let shown = &series[series.len().saturating_sub(width)..];
    let start = area.x + u16::try_from(width - shown.len()).unwrap_or(0);
    for (x, value) in (start..).zip(shown) {
        let tick = ((value / max).clamp(0.0, 1.0) * 7.0).round() as usize;
        buf[(x, area.y)].set_char(TICKS[tick]).set_fg(colour);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::theme::ROSE_PINE;

    fn cells(buf: &Buffer, y: u16) -> String {
        (buf.area.x..buf.area.x + buf.area.width)
            .map(|x| buf[(x, y)].symbol())
            .collect()
    }

    #[test]
    fn a_braille_cell_draws_two_samples_side_by_side() {
        let area = Rect::new(0, 0, 1, 1);
        let mut buf = Buffer::empty(area);
        braille(&mut buf, area, &[0.0, 100.0], 100.0, &[ROSE_PINE.foam]);
        // The left column is empty and the right column is full: dots 4, 5, 6 and 8.
        assert_eq!(cells(&buf, 0), "\u{28b8}");
    }

    #[test]
    fn a_braille_graph_fills_from_the_bottom_dot() {
        let area = Rect::new(0, 0, 1, 2);
        let mut buf = Buffer::empty(area);
        braille(&mut buf, area, &[25.0, 25.0], 100.0, &[ROSE_PINE.foam]);
        // 25 % of eight dot rows is the bottom two, both in the lower cell.
        assert_eq!(cells(&buf, 0), " ");
        assert_eq!(cells(&buf, 1), "\u{28e4}");
    }

    #[test]
    fn a_braille_graph_puts_the_newest_sample_at_the_right_edge() {
        let area = Rect::new(0, 0, 3, 1);
        let mut buf = Buffer::empty(area);
        braille(&mut buf, area, &[100.0, 100.0], 100.0, &[ROSE_PINE.foam]);
        assert_eq!(cells(&buf, 0), "  \u{28ff}");
    }

    #[test]
    fn a_braille_graph_colours_rows_from_the_bottom() {
        let area = Rect::new(0, 0, 1, 2);
        let mut buf = Buffer::empty(area);
        braille(
            &mut buf,
            area,
            &[100.0, 100.0],
            100.0,
            &[ROSE_PINE.pine, ROSE_PINE.love],
        );
        assert_eq!(buf[(0, 1)].fg, ROSE_PINE.pine);
        assert_eq!(buf[(0, 0)].fg, ROSE_PINE.love);
    }

    #[test]
    fn a_spark_draws_one_height_per_sample_with_the_newest_at_the_right() {
        let area = Rect::new(0, 0, 4, 1);
        let mut buf = Buffer::empty(area);
        spark(&mut buf, area, &[0.0, 50.0, 100.0], 100.0, ROSE_PINE.foam);
        assert_eq!(cells(&buf, 0), " ▁▅█");
    }

    #[test]
    fn a_meter_fills_its_share_and_greys_the_rest() {
        let area = Rect::new(0, 0, 10, 1);
        let mut buf = Buffer::empty(area);
        meter(&mut buf, &ROSE_PINE, area, 50.0, ROSE_PINE.foam);
        assert_eq!(cells(&buf, 0), METER.repeat(10));
        assert_eq!(buf[(4, 0)].fg, ROSE_PINE.foam);
        assert_eq!(buf[(5, 0)].fg, ROSE_PINE.highlight_med);
    }

    #[test]
    fn a_meter_above_85_percent_turns_love() {
        let area = Rect::new(0, 0, 10, 1);
        let mut buf = Buffer::empty(area);
        meter(&mut buf, &ROSE_PINE, area, 90.0, ROSE_PINE.foam);
        assert_eq!(buf[(0, 0)].fg, ROSE_PINE.love);
    }

    #[test]
    fn a_panel_cuts_its_title_into_the_top_rule_and_returns_the_inside() {
        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        let inner = panel(&mut buf, &ROSE_PINE, area, "cpu", "14 cores", false);
        assert_eq!(inner, Rect::new(1, 1, 18, 3));
        let top = cells(&buf, 0);
        assert!(top.starts_with("┌─ cpu "), "{top}");
        assert!(top.ends_with(" 14 cores ─┐"), "{top}");
        assert_eq!(buf[(1, 1)].bg, ROSE_PINE.surface);
    }

    #[test]
    fn a_pane_has_its_number_before_its_name_and_the_focused_one_in_the_bracket() {
        let area = Rect::new(0, 0, 20, 5);
        let mut app = App::new("host".into());
        let top = |app: &App| {
            let mut buf = Buffer::empty(area);
            pane(&mut buf, area, app, Pane::Net, "");
            (cells(&buf, 0), buf[(3, 0)].fg)
        };
        let (title, colour) = top(&app);
        assert!(title.starts_with("┌─ 3 net ─"), "{title}");
        assert_eq!(colour, ROSE_PINE.marker());
        app.focus = Pane::Net;
        let (title, colour) = top(&app);
        assert!(title.starts_with("┌─[3] net ─"), "{title}");
        assert_eq!(colour, ROSE_PINE.marked());
    }

    #[test]
    fn a_focused_panel_lights_two_corners_in_gold() {
        let area = Rect::new(0, 0, 20, 5);
        let mut buf = Buffer::empty(area);
        panel(&mut buf, &ROSE_PINE, area, "proc", "", true);
        assert_eq!(buf[(0, 0)].fg, ROSE_PINE.marker());
        assert_eq!(buf[(19, 4)].fg, ROSE_PINE.marker());
        assert_eq!(buf[(19, 0)].fg, ROSE_PINE.border());
        assert_eq!(buf[(4, 0)].fg, ROSE_PINE.marked());
    }
}
