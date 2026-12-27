//! The net panel: received and sent rates, each over its own braille graph on one scale.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::app::{App, Pane};
use crate::ui::units::bytes;
use crate::ui::widgets::{braille, pane};

/// The smallest top of the scale, so an idle link does not fill the graph with noise.
const FLOOR: f32 = 1024.0;

/// Draws the pane and returns where its graph is.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = app.palette();
    let inner = pane(buf, area, app, Pane::Net, "");
    let Some(last) = app.sample(Pane::Net) else {
        return Rect::default();
    };
    if inner.height < 2 {
        return Rect::default();
    }
    let received: Vec<f32> = app.history.iter().map(|s| s.net_rx as f32).collect();
    let sent: Vec<f32> = app.history.iter().map(|s| s.net_tx as f32).collect();
    let top = received.iter().chain(&sent).fold(FLOOR, |a, b| a.max(*b)) * 1.2;
    let half = inner.height / 2;
    let halves = [
        (inner.y, half, "↓", last.net_rx, &received, theme.foam),
        (
            inner.y + half,
            inner.height - half,
            "↑",
            last.net_tx,
            &sent,
            theme.gold,
        ),
    ];
    for (y, height, arrow, now, series, colour) in halves {
        buf.set_string(
            inner.x,
            y,
            format!("{arrow} {}/s", bytes(now)),
            Style::new().fg(colour),
        );
        let graph = Rect::new(inner.x, y + 1, inner.width, height.saturating_sub(1));
        braille(buf, graph, series, top, &[colour]);
    }
    inner
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::sample::Sample;
    use crate::ui::tests::row;

    fn drawn() -> Buffer {
        let mut app = App::new("host".into());
        for _ in 0..4 {
            app.history.push(Sample {
                net_rx: 2048,
                net_tx: 1 << 20,
                ..Sample::default()
            });
        }
        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, &app);
        buf
    }

    #[test]
    fn the_panel_gives_both_rates() {
        let buf = drawn();
        assert!(row(&buf, 0).contains(" net "), "{}", row(&buf, 0));
        let all: String = (0..12).map(|y| row(&buf, y)).collect();
        assert!(all.contains("↓ 2.0K/s"), "{all}");
        assert!(all.contains("↑ 1.0M/s"), "{all}");
    }

    #[test]
    fn the_sent_graph_sits_under_its_rate() {
        let buf = drawn();
        let sent = (1..11).find(|y| row(&buf, *y).contains('↑')).unwrap();
        let below: String = (sent + 1..11).map(|y| row(&buf, y)).collect();
        assert!(
            below
                .chars()
                .any(|c| ('\u{2801}'..='\u{28ff}').contains(&c)),
            "{below}"
        );
    }
}
