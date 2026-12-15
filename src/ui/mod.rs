//! Draws the monitor from the state in [`App`].

mod chrome;
mod cpu;
mod mem;
mod proc;
mod units;
mod widgets;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::Block;

use crate::app::App;
use crate::theme;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(theme::BASE)), area);
    chrome::top(frame, area, app);
    let body = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    );
    let cpu_height = (body.height * 3 / 10).max(8).min(body.height);
    cpu::draw(
        frame.buffer_mut(),
        Rect {
            height: cpu_height,
            ..body
        },
        app,
    );
    let middle_y = body.y + cpu_height;
    let middle_height = (body.height * 3 / 10)
        .max(7)
        .min(body.bottom().saturating_sub(middle_y));
    let quarter = if body.width < cpu::NARROW {
        body.width / 2
    } else {
        body.width / 4
    };
    mem::draw(
        frame.buffer_mut(),
        Rect::new(body.x, middle_y, quarter, middle_height),
        app,
    );
    let proc_y = middle_y + middle_height;
    proc::draw(
        frame.buffer_mut(),
        Rect::new(
            body.x,
            proc_y,
            body.width,
            body.bottom().saturating_sub(proc_y),
        ),
        app,
    );
    chrome::keys(frame, area);
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    use super::*;

    pub fn render(app: &mut App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    pub fn row(buffer: &Buffer, y: u16) -> String {
        (0..buffer.area.width)
            .map(|x| buffer[(x, y)].symbol())
            .collect()
    }

    #[test]
    fn the_top_row_names_the_tool_and_the_host() {
        let buffer = render(&mut App::new("test-host".into()), 80, 24);
        let top = row(&buffer, 0);
        assert!(top.contains("{lazytop}"), "{top}");
        assert!(top.contains("test-host"), "{top}");
    }

    pub fn reading(uptime: Option<u64>, load: Option<[f64; 3]>) -> crate::sample::Reading {
        crate::sample::Reading {
            sample: crate::sample::Sample {
                cores: vec![10.0, 20.0],
                cpu: 15.0,
                mem_used: 4 << 30,
                mem_total: 16 << 30,
                swap_used: 0,
                swap_total: 1 << 30,
            },
            processes: Vec::new(),
            uptime,
            load,
        }
    }

    #[test]
    fn the_top_row_shows_the_uptime_and_the_load_of_the_last_reading() {
        let mut app = App::new("test-host".into());
        app.apply(reading(Some(93_780), Some([1.0, 2.5, 3.25])));
        let top = row(&render(&mut app, 120, 24), 0);
        assert!(top.contains("up 1d 2h 3m"), "{top}");
        assert!(top.contains("load 1.00 2.50 3.25"), "{top}");
    }

    #[test]
    fn the_bottom_row_lists_the_quit_key() {
        let buffer = render(&mut App::new("test-host".into()), 80, 24);
        let bottom = row(&buffer, 23);
        assert!(bottom.contains("q quit"), "{bottom}");
    }
}
