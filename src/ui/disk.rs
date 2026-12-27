//! The disk panel: the space used on the main volume, and its read and write rates.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::app::{App, Pane};
use crate::ui::units::bytes;
use crate::ui::widgets::{braille, meter, pane, spark};

/// The smallest top of the scale, so an idle disk does not fill the graph with noise.
const FLOOR: f32 = 1024.0;
/// The width of a rate such as `write 3.0M/s`, before its sparkline.
const RATE: u16 = 14;

/// Draws the pane and returns where its graph is.
pub fn draw(buf: &mut Buffer, area: Rect, app: &App) -> Rect {
    let theme = app.palette();
    let inner = pane(buf, area, app, Pane::Disk, &app.disk_name);
    let Some(last) = app.sample(Pane::Disk) else {
        return Rect::default();
    };
    if inner.height < 4 || inner.width < RATE + 2 {
        return Rect::default();
    }
    let percent = if last.disk_total == 0 {
        0.0
    } else {
        last.disk_used as f32 / last.disk_total as f32 * 100.0
    };
    meter(
        buf,
        theme,
        Rect::new(inner.x, inner.y, inner.width - 5, 1),
        percent,
        theme.gold,
    );
    buf.set_string(
        inner.right() - 4,
        inner.y,
        format!("{percent:>3.0}%"),
        Style::new().fg(theme.text),
    );
    buf.set_string(
        inner.x,
        inner.y + 1,
        format!("{} of {}", bytes(last.disk_used), bytes(last.disk_total)),
        Style::new().fg(theme.muted),
    );
    let read: Vec<f32> = app.history.iter().map(|s| s.disk_read as f32).collect();
    let write: Vec<f32> = app.history.iter().map(|s| s.disk_write as f32).collect();
    let top = read.iter().chain(&write).fold(FLOOR, |a, b| a.max(*b)) * 1.2;
    let rates = [
        (inner.y + 2, "read", last.disk_read, &read, theme.foam),
        (inner.y + 3, "write", last.disk_write, &write, theme.rose),
    ];
    for (y, label, now, series, colour) in rates {
        buf.set_string(
            inner.x,
            y,
            format!("{label} {}/s", bytes(now)),
            Style::new().fg(colour),
        );
        let line = Rect::new(inner.x + RATE, y, inner.width - RATE, 1);
        spark(buf, line, series, top, colour);
    }
    let graph_top = inner.y + 4;
    if graph_top < inner.bottom() {
        let graph = Rect::new(inner.x, graph_top, inner.width, inner.bottom() - graph_top);
        braille(buf, graph, &write, top, &[theme.rose]);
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

    fn drawn() -> Buffer {
        let mut app = App::new("host".into());
        app.disk_name = "Data".into();
        app.history.push(Sample {
            disk_used: 372 * GIB,
            disk_total: 460 * GIB,
            disk_read: 4096,
            disk_write: 3 << 20,
            ..Sample::default()
        });
        let area = Rect::new(0, 0, 40, 10);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, &app);
        buf
    }

    #[test]
    fn the_title_names_the_volume() {
        let top = row(&drawn(), 0);
        assert!(top.contains(" disk "), "{top}");
        assert!(top.contains("Data"), "{top}");
    }

    #[test]
    fn the_panel_gives_the_space_and_both_rates() {
        let buf = drawn();
        let all: String = (0..10).map(|y| row(&buf, y) + "\n").collect();
        assert!(all.contains("81%"), "{all}");
        assert!(all.contains("372G of 460G"), "{all}");
        assert!(all.contains("read 4.0K/s"), "{all}");
        assert!(all.contains("write 3.0M/s"), "{all}");
    }
}
