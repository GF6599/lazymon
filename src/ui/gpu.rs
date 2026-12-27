//! The gpu panel: how busy the GPU is and the memory it holds, over a graph of the busy share.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::app::{App, Pane};
use crate::theme::Palette;
use crate::ui::units::bytes;
use crate::ui::widgets::{braille, meter, pane};

/// The graph colours from the bottom row to the top row.
pub fn graph_colours(theme: &Palette) -> Vec<Color> {
    vec![theme.pine, theme.leaf, theme.gold]
}

/// Draws the pane and returns where its graph is.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = app.palette();
    let inner = pane(buf, area, app, Pane::Gpu, &app.gpu_name);
    let Some(last) = app.sample(Pane::Gpu) else {
        return Rect::default();
    };
    if inner.height < 2 || inner.width < 12 {
        return Rect::default();
    }
    let Some(gpu) = last.gpu else {
        buf.set_string(
            inner.x,
            inner.y,
            "unavailable",
            Style::new().fg(theme.muted),
        );
        return Rect::default();
    };
    buf.set_string(inner.x, inner.y, "busy", Style::new().fg(theme.subtle));
    meter(
        buf,
        theme,
        Rect::new(inner.x + 6, inner.y, inner.width - 11, 1),
        gpu.busy,
        theme.leaf,
    );
    buf.set_string(
        inner.right() - 4,
        inner.y,
        format!("{:>3.0}%", gpu.busy),
        Style::new().fg(theme.text),
    );
    buf.set_string(
        inner.x,
        inner.y + 1,
        format!("{} in use", bytes(gpu.memory)),
        Style::new().fg(theme.muted),
    );
    let graph_top = inner.y + 2;
    if graph_top < inner.bottom() {
        let series: Vec<f32> = app
            .history
            .iter()
            .map(|s| s.gpu.map_or(0.0, |g| g.busy))
            .collect();
        let graph = Rect::new(inner.x, graph_top, inner.width, inner.bottom() - graph_top);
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
    use crate::gpu::Gpu;
    use crate::sample::Sample;
    use crate::ui::tests::row;

    fn drawn(gpu: Option<Gpu>) -> Buffer {
        let mut app = App::new("host".into());
        app.gpu_name = "Test GPU".into();
        for _ in 0..4 {
            app.history.push(Sample {
                gpu,
                ..Sample::default()
            });
        }
        let area = Rect::new(0, 0, 40, 10);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, &app);
        buf
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height).map(|y| row(buf, y) + "\n").collect()
    }

    #[test]
    fn the_panel_gives_the_busy_share_and_the_memory() {
        let buf = drawn(Some(Gpu {
            busy: 100.0,
            memory: 2_596_601_856,
        }));
        let all = text(&buf);
        assert!(row(&buf, 0).contains("Test GPU"), "{all}");
        assert!(all.contains("100%"), "{all}");
        assert!(all.contains("2.4G in use"), "{all}");
        assert!(all.contains('\u{28ff}'), "{all}");
    }

    #[test]
    fn the_panel_says_when_the_figures_are_unavailable() {
        let all = text(&drawn(None));
        assert!(all.contains("unavailable"), "{all}");
    }
}
