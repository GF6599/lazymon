//! The mem panel: meters for used and available memory and for swap, over a graph of memory use.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::app::{App, Pane};
use crate::theme::Palette;
use crate::ui::units::bytes;
use crate::ui::widgets::{braille, meter, pane};

/// The graph colours from the bottom row to the top row.
pub fn graph_colours(theme: &Palette) -> Vec<Color> {
    vec![theme.pine, theme.foam]
}

const LABEL: u16 = 6;
const VALUE: u16 = 7;

/// Draws the pane and returns where its graph is.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = app.palette();
    let last = app.sample(Pane::Mem);
    let note = last.map_or_else(String::new, |s| bytes(s.mem_total));
    let inner = pane(buf, area, app, Pane::Mem, &note);
    let Some(last) = last else {
        return Rect::default();
    };
    let share = |part: u64, whole: u64| {
        if whole == 0 {
            0.0
        } else {
            part as f32 / whole as f32 * 100.0
        }
    };
    let available = last.mem_total.saturating_sub(last.mem_used);
    let rows = [
        ("used", last.mem_used, last.mem_total, theme.foam),
        ("avail", available, last.mem_total, theme.pine),
        ("swap", last.swap_used, last.swap_total, theme.rose),
    ];
    let meter_width = inner.width.saturating_sub(LABEL + VALUE);
    for (y, (label, part, whole, colour)) in (inner.y..inner.bottom()).zip(rows) {
        buf.set_string(inner.x, y, label, Style::new().fg(theme.subtle));
        meter(
            buf,
            theme,
            Rect::new(inner.x + LABEL, y, meter_width, 1),
            share(part, whole),
            colour,
        );
        buf.set_string(
            inner.right().saturating_sub(VALUE - 1),
            y,
            format!("{:>6}", bytes(part)),
            Style::new().fg(theme.text),
        );
    }
    let graph_top = inner.y + 3;
    if graph_top < inner.bottom() {
        let graph = Rect::new(inner.x, graph_top, inner.width, inner.bottom() - graph_top);
        let series: Vec<f32> = app
            .history
            .iter()
            .map(|s| share(s.mem_used, s.mem_total))
            .collect();
        braille(buf, graph, &series, 100.0, &graph_colours(theme));
        graph
    } else {
        Rect::default()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::sample::Sample;
    use crate::ui::tests::row;

    const GIB: u64 = 1 << 30;

    fn app() -> App {
        let mut app = App::new("host".into());
        app.history.push(Sample {
            cores: vec![0.0],
            cpu: 0.0,
            mem_used: 12 * GIB,
            mem_total: 48 * GIB,
            swap_used: 6 * GIB,
            swap_total: 8 * GIB,
            ..Sample::default()
        });
        app
    }

    fn drawn(width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, &app());
        buf
    }

    #[test]
    fn the_title_gives_the_total_memory() {
        let top = row(&drawn(40, 10), 0);
        assert!(top.contains(" mem "), "{top}");
        assert!(top.contains("48.0G"), "{top}");
    }

    #[test]
    fn the_meters_give_used_available_and_swap() {
        let buf = drawn(40, 10);
        assert!(row(&buf, 1).contains("used"), "{}", row(&buf, 1));
        assert!(row(&buf, 1).contains("12.0G"), "{}", row(&buf, 1));
        assert!(row(&buf, 2).contains("avail"), "{}", row(&buf, 2));
        assert!(row(&buf, 2).contains("36.0G"), "{}", row(&buf, 2));
        assert!(row(&buf, 3).contains("swap"), "{}", row(&buf, 3));
        assert!(row(&buf, 3).contains("6.0G"), "{}", row(&buf, 3));
    }

    #[test]
    fn the_rows_under_the_meters_graph_memory_use() {
        let buf = drawn(40, 10);
        let graph: String = (4..9).map(|y| row(&buf, y)).collect();
        assert!(
            graph
                .chars()
                .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)),
            "{graph}"
        );
    }
}
