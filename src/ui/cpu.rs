//! The cpu panel: a braille graph of the whole CPU and a meter for each core.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::app::{App, Pane};
use crate::theme::Palette;
use crate::ui::widgets::{braille, meter, pane};

/// The graph colours from the bottom row to the top row.
pub fn graph_colours(theme: &Palette) -> Vec<Color> {
    vec![theme.pine, theme.foam, theme.iris, theme.gold, theme.love]
}

/// Below this width the cores move from beside the graph to under it.
pub const NARROW: u16 = 100;
/// The width of one core meter with its label and value, beside the graph.
const CORE_WIDTH: u16 = 22;
const CORE_COLUMNS: u16 = 2;

/// The colour of a figure by how busy it is, so a busy core or process stands out.
pub fn level(theme: &Palette, percent: f32) -> Color {
    match percent {
        p if p >= 50.0 => theme.love,
        p if p >= 20.0 => theme.gold,
        p if p >= 5.0 => theme.text,
        _ => theme.muted,
    }
}

/// Draws the pane and returns where its graph is.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = app.palette();
    let last = app.sample(Pane::Cpu);
    let note = last.map_or_else(String::new, |s| format!("{} · {:.1}%", app.cpu_name, s.cpu));
    let inner = pane(buf, area, app, Pane::Cpu, &note);
    let Some(last) = last else {
        return Rect::default();
    };
    let cores = u16::try_from(last.cores.len()).unwrap_or(u16::MAX);
    let per_column = cores.div_ceil(CORE_COLUMNS);
    let narrow = area.width < NARROW;
    let (graph, list) = if narrow {
        let graph_height = inner.height.saturating_sub(per_column + 1);
        let list_y = inner.y + graph_height + u16::from(graph_height > 0);
        (
            Rect {
                height: graph_height,
                ..inner
            },
            Rect::new(
                inner.x,
                list_y,
                inner.width,
                inner.bottom().saturating_sub(list_y),
            ),
        )
    } else {
        let list_width = (CORE_WIDTH * CORE_COLUMNS).min(inner.width);
        let graph_width = inner.width.saturating_sub(list_width + 1);
        let top = inner.y + inner.height.saturating_sub(per_column) / 2;
        (
            Rect {
                width: graph_width,
                ..inner
            },
            Rect::new(
                inner.right() - list_width,
                top,
                list_width,
                inner.bottom() - top,
            ),
        )
    };
    let series: Vec<f32> = app.history.iter().map(|s| s.cpu).collect();
    braille(buf, graph, &series, 100.0, &graph_colours(theme));
    let core_width = list.width / CORE_COLUMNS;
    for (i, usage) in last.cores.iter().enumerate() {
        let i = u16::try_from(i).unwrap_or(u16::MAX);
        let (column, line) = (i / per_column, i % per_column);
        if line >= list.height || core_width < 10 {
            continue;
        }
        let x = list.x + column * core_width;
        let y = list.y + line;
        buf.set_string(x, y, format!("c{i:02}"), Style::new().fg(theme.muted));
        meter(
            buf,
            theme,
            Rect::new(x + 4, y, core_width - 10, 1),
            *usage,
            theme.foam,
        );
        buf.set_string(
            x + core_width - 5,
            y,
            format!("{:>3.0}%", usage),
            Style::new().fg(level(theme, *usage)),
        );
    }
    graph
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::sample::Sample;
    use crate::ui::tests::row;

    fn app_with(cores: &[f32]) -> App {
        let mut app = App::new("host".into());
        app.cpu_name = "Test CPU".into();
        for _ in 0..3 {
            app.history.push(Sample {
                cores: cores.to_vec(),
                cpu: cores.iter().sum::<f32>() / cores.len() as f32,
                mem_used: 1,
                mem_total: 2,
                swap_used: 0,
                swap_total: 0,
                ..Sample::default()
            });
        }
        app
    }

    fn drawn(app: &App, width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, app);
        buf
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height).map(|y| row(buf, y) + "\n").collect()
    }

    #[test]
    fn the_title_names_the_cpu_and_its_last_use() {
        let buf = drawn(&app_with(&[10.0, 60.0]), 120, 12);
        let top = row(&buf, 0);
        assert!(top.contains(" cpu "), "{top}");
        assert!(top.contains("Test CPU · 35.0%"), "{top}");
    }

    #[test]
    fn each_core_has_a_labelled_meter_with_its_last_use() {
        let buf = drawn(&app_with(&[10.0, 60.0]), 120, 12);
        let all = text(&buf);
        assert!(all.contains("c00"), "{all}");
        assert!(all.contains("10%"), "{all}");
        assert!(all.contains("c01"), "{all}");
        assert!(all.contains("60%"), "{all}");
    }

    #[test]
    fn the_graph_draws_the_history_in_braille() {
        let buf = drawn(&app_with(&[100.0, 100.0]), 120, 12);
        let all = text(&buf);
        assert!(all.contains('\u{28ff}'), "{all}");
    }

    #[test]
    fn a_narrow_panel_puts_the_cores_under_the_graph() {
        let buf = drawn(&app_with(&[100.0, 100.0]), 60, 12);
        let graph_row = (1..11)
            .find(|y| row(&buf, *y).contains('\u{28ff}'))
            .unwrap();
        let core_row = (1..11).find(|y| row(&buf, *y).contains("c00")).unwrap();
        assert!(core_row > graph_row, "{}", text(&buf));
    }
}
