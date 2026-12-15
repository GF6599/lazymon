//! Draws the monitor from the state in [`App`].

mod chrome;

use ratatui::Frame;
use ratatui::style::Style;
use ratatui::widgets::Block;

use crate::app::App;
use crate::theme;

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(theme::BASE)), area);
    chrome::top(frame, area, app);
    chrome::keys(frame, area);
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    use super::*;

    pub fn render(app: &App, width: u16, height: u16) -> Buffer {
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
        let buffer = render(&App::new("test-host".into()), 80, 24);
        let top = row(&buffer, 0);
        assert!(top.contains("{lazytop}"), "{top}");
        assert!(top.contains("test-host"), "{top}");
    }

    #[test]
    fn the_bottom_row_lists_the_quit_key() {
        let buffer = render(&App::new("test-host".into()), 80, 24);
        let bottom = row(&buffer, 23);
        assert!(bottom.contains("q quit"), "{bottom}");
    }
}
