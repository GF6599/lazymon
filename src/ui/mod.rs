//! Draws the monitor from the state in [`App`].

mod chrome;
mod cpu;
mod detail;
mod disk;
mod gpu;
mod keys;
mod layout;
mod mem;
mod net;
mod proc;
mod units;
mod widgets;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::widgets::Block;

use crate::app::{App, Pane};
use crate::theme;

/// How a panel that only reads the state draws itself.
type Draw = fn(&mut Buffer, Rect, &App);

pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(theme::BASE)), area);
    chrome::top(frame, area, app);
    let areas = layout::split(area, app.shown);
    app.areas = areas.list();
    app.screen = layout::body(area);
    if app.drawn(app.focus).is_empty() && app.focus != Pane::Proc {
        let name = app.focus.name();
        app.notice = Some(format!("{name} has no room, zoom with z first"));
        app.focus = Pane::Proc;
    }
    let buf = frame.buffer_mut();
    let readers: [(Pane, Draw); 6] = [
        (Pane::Cpu, cpu::draw),
        (Pane::Mem, mem::draw),
        (Pane::Net, net::draw),
        (Pane::Disk, disk::draw),
        (Pane::Gpu, gpu::draw),
        (Pane::Detail, detail::draw),
    ];
    for (pane, draw) in readers {
        let area = app.drawn(pane);
        if !area.is_empty() {
            draw(buf, area, app);
        }
    }
    let list = app.drawn(Pane::Proc);
    if !list.is_empty() {
        proc::draw(buf, list, app);
    }
    chrome::keys(frame, area, app);
    if app.mode == crate::app::Mode::Help {
        keys::draw(frame.buffer_mut(), area);
    }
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
                ..crate::sample::Sample::default()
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

    fn key(app: &mut App, code: crossterm::event::KeyCode) {
        app.on_key(crossterm::event::KeyEvent::new(
            code,
            crossterm::event::KeyModifiers::NONE,
        ));
    }

    fn with_processes() -> App {
        use crate::app::tests::{process, reading_of};
        let mut app = App::new("test-host".into());
        app.apply(reading_of(vec![
            process(1, None, 5.0),
            process(2, None, 1.0),
        ]));
        app
    }

    #[test]
    fn the_bottom_row_asks_before_a_kill() {
        let mut app = with_processes();
        key(&mut app, crossterm::event::KeyCode::Char('d'));
        let bottom = row(&render(&mut app, 120, 24), 23);
        assert!(bottom.contains("kill 1 p1?"), "{bottom}");
        assert!(bottom.contains("y yes"), "{bottom}");
    }

    #[test]
    fn the_bottom_row_shows_the_filter_as_it_is_typed() {
        let mut app = with_processes();
        key(&mut app, crossterm::event::KeyCode::Char('/'));
        key(&mut app, crossterm::event::KeyCode::Char('p'));
        key(&mut app, crossterm::event::KeyCode::Char('2'));
        let bottom = row(&render(&mut app, 120, 24), 23);
        assert!(bottom.contains("/p2"), "{bottom}");
    }

    #[test]
    fn the_bottom_row_shows_a_notice_on_a_narrow_screen_too() {
        let mut app = with_processes();
        app.notice = Some("sent TERM to 1".into());
        let bottom = row(&render(&mut app, 48, 24), 23);
        assert!(bottom.contains("sent TERM to 1"), "{bottom}");
    }

    #[test]
    fn a_pane_with_no_room_gives_the_keys_back() {
        let mut app = with_processes();
        key(&mut app, crossterm::event::KeyCode::Char('7'));
        let screen = render(&mut app, 80, 24);
        assert_eq!(app.focus, Pane::Proc);
        assert!(row(&screen, 23).contains("detail has no room"));
        key(&mut app, crossterm::event::KeyCode::Char('z'));
        key(&mut app, crossterm::event::KeyCode::Char('7'));
        let screen = render(&mut app, 80, 24);
        assert!(row(&screen, 1).starts_with("┌─[7] detail ─"));
        assert!(row(&screen, 22).starts_with('└'));
        assert!(row(&screen, 23).starts_with(" 7 detail zoom "));
    }

    #[test]
    fn the_bottom_row_names_the_pane_and_the_keys_that_act_in_it() {
        let mut app = with_processes();
        let bottom = row(&render(&mut app, 160, 50), 49);
        assert!(bottom.starts_with(" 6 proc "), "{bottom}");
        assert!(
            bottom.contains("h l fold") && bottom.contains("d kill"),
            "{bottom}"
        );
        key(&mut app, crossterm::event::KeyCode::Char('1'));
        let bottom = row(&render(&mut app, 160, 50), 49);
        assert!(bottom.starts_with(" 1 cpu "), "{bottom}");
        assert!(
            bottom.contains("x hide") && !bottom.contains("fold"),
            "{bottom}"
        );
    }

    #[test]
    fn a_narrow_bottom_row_drops_whole_hints_and_keeps_help_and_quit() {
        let mut app = with_processes();
        let bottom = row(&render(&mut app, 48, 60), 59);
        assert!(
            bottom.trim_end().ends_with("fold  ? keys  q quit"),
            "{bottom}"
        );
    }

    #[test]
    fn the_top_row_names_the_hidden_panes_by_their_keys() {
        let mut app = with_processes();
        assert!(!row(&render(&mut app, 160, 50), 0).contains("hidden"));
        for c in ['3', 'x', '5', 'x'] {
            key(&mut app, crossterm::event::KeyCode::Char(c));
        }
        let top = row(&render(&mut app, 160, 50), 0);
        assert!(top.contains("hidden 3 net 5 gpu"), "{top}");
    }

    #[test]
    fn every_size_draws_inside_the_screen() {
        for (width, height) in [(1, 1), (20, 5), (60, 24), (99, 30), (100, 30), (240, 70)] {
            let mut app = with_processes();
            render(&mut app, width, height);
        }
    }

    #[test]
    fn the_bottom_row_lists_the_quit_key() {
        let buffer = render(&mut App::new("test-host".into()), 80, 24);
        let bottom = row(&buffer, 23);
        assert!(bottom.contains("q quit"), "{bottom}");
    }
}
