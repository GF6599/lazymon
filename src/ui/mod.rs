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
use ratatui::style::{Color, Style};
use ratatui::widgets::Block;

use crate::app::{App, Pane};
use crate::theme::{Background, Palette};
use crate::ui::widgets::{BRAILLE, SAMPLES};

/// How a graph pane draws itself. It returns where its graph is.
type Draw = fn(&mut Buffer, Rect, &App) -> Rect;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let theme = app.palette();
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(theme.base)), area);
    chrome::top(frame, area, app);
    app.areas = layout::split(area, app.shown);
    app.screen = layout::body(area);
    if app.drawn(app.focus).is_empty() && app.focus != Pane::Proc {
        let name = app.focus.name();
        app.notice = Some(format!("{name} has no room, zoom with z first"));
        app.focus = Pane::Proc;
    }
    let buf = frame.buffer_mut();
    let graphs: [(Pane, Draw); 5] = [
        (Pane::Cpu, cpu::draw),
        (Pane::Mem, mem::draw),
        (Pane::Net, net::draw),
        (Pane::Disk, disk::draw),
        (Pane::Gpu, gpu::draw),
    ];
    for (pane, draw) in graphs {
        let area = app.drawn(pane);
        if area.is_empty() {
            continue;
        }
        let graph = draw(buf, area, app);
        if pane == app.focus {
            app.reach = usize::from(graph.width * SAMPLES).saturating_sub(1);
            // The moment of a wide graph can lie before the start of a narrow one.
            if app.back.is_some_and(|back| back > app.reach) {
                app.back = (app.reach > 0).then_some(app.reach);
                draw(buf, area, app);
            }
            if let Some(back) = app.back {
                moment(buf, theme, graph, back);
            }
        }
    }
    let detail = app.drawn(Pane::Detail);
    if !detail.is_empty() {
        detail::draw(buf, detail, app);
    }
    let list = app.drawn(Pane::Proc);
    if !list.is_empty() {
        proc::draw(buf, list, app);
    }
    chrome::keys(frame, area, app);
    if let crate::app::Mode::Help(page) = &mut app.mode {
        keys::draw(frame.buffer_mut(), theme, area, page);
    }
    if app.background == Background::Terminal {
        clear_grounds(frame.buffer_mut(), theme);
    }
}

/// Gives each cell on the base or the surface of `theme` the terminal's own background. It runs
/// after every pane, so a new pane needs no rule of its own. The other grounds carry a meaning,
/// such as the band of a group, and stay.
fn clear_grounds(buf: &mut Buffer, theme: &Palette) {
    for cell in &mut buf.content {
        if [theme.base, theme.surface].contains(&cell.bg) {
            cell.set_bg(Color::Reset);
        }
    }
}

/// Marks the cell that holds the sample `back` before the newest one, from the top of the graph
/// to its bottom.
fn moment(buf: &mut Buffer, theme: &Palette, graph: Rect, back: usize) {
    let cells = u16::try_from(back).unwrap_or(u16::MAX) / SAMPLES;
    let x = graph.right().saturating_sub(1 + cells).max(graph.x);
    for y in graph.y..graph.bottom() {
        let cell = &mut buf[(x, y)];
        // The bars of some graphs are gold too, so the line needs a ground of its own.
        cell.set_bg(theme.highlight_high);
        if cell.symbol() == " " {
            cell.set_symbol("│").set_fg(theme.marker());
        } else if cell.symbol().chars().all(|c| c >= BRAILLE) {
            cell.set_fg(theme.marker());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use crossterm::event::KeyCode;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Margin;

    use super::*;
    use crate::theme::{ROSE_PINE, THEMES};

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
        assert!(top.contains("{lazymon}"), "{top}");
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
        app.apply(reading(None, None));
        let top = row(&render(&mut app, 120, 24), 0);
        assert!(top.contains("test-host"));
        assert!(!top.contains("up ") && !top.contains("load "), "{top}");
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

    fn with_history(samples: u8) -> App {
        let mut app = App::new("test-host".into());
        for cpu in 1..=samples {
            let mut next = reading(None, None);
            next.sample.cpu = f32::from(cpu);
            next.sample.cores = vec![f32::from(cpu)];
            app.apply(next);
        }
        app
    }

    #[test]
    fn a_graph_read_back_shows_the_figures_and_the_line_of_that_moment() {
        let mut app = with_history(90);
        key(&mut app, KeyCode::Char('1'));
        render(&mut app, 160, 50);
        key(&mut app, KeyCode::Char('b'));
        let screen = render(&mut app, 160, 50);
        let title = row(&screen, 1);
        assert!(title.contains(" 10s ago · "), "{title}");
        assert!(title.contains("70.0%"), "{title}");
        let cores: String = (2..14).map(|y| row(&screen, y)).collect();
        assert!(cores.contains("70%"), "{cores}");
        // The graph ends at column 113, and 20 samples take 10 cells.
        assert_eq!(screen[(103, 2)].symbol(), "│");
        assert_eq!(screen[(103, 2)].fg, ROSE_PINE.marker());
        assert_ne!(screen[(104, 2)].symbol(), "│");
        assert!(row(&screen, 49).contains("h l time"));
    }

    #[test]
    fn a_moment_before_the_start_of_a_narrow_graph_moves_to_its_start() {
        use crossterm::event::KeyCode;
        let mut app = with_history(200);
        key(&mut app, KeyCode::Char('1'));
        render(&mut app, 160, 50);
        for _ in 0..9 {
            key(&mut app, KeyCode::Char('b'));
        }
        key(&mut app, KeyCode::Char('2'));
        let title = row(&render(&mut app, 160, 50), 14);
        // 38 cells of two samples are 38 seconds.
        assert!(title.contains("37s ago"), "{title}");
    }

    #[test]
    fn the_moment_stands_out_on_the_gold_bars_of_net() {
        use crossterm::event::KeyCode;
        let mut app = with_history(60);
        key(&mut app, KeyCode::Char('3'));
        render(&mut app, 160, 50);
        key(&mut app, KeyCode::Char('h'));
        let screen = render(&mut app, 160, 50);
        assert!(
            row(&screen, 14).contains("─ 1s ago ─"),
            "{}",
            row(&screen, 14)
        );
        // The pane ends at column 79, and two samples take one cell.
        assert_eq!(screen[(77, 19)].bg, ROSE_PINE.highlight_high);
        assert_eq!(screen[(76, 19)].bg, Color::Reset);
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
    fn a_theme_colours_every_cell_of_the_screen() {
        use crate::theme::{NORD, ROSE_PINE};
        let colours = |theme: &Palette| {
            [
                theme.base,
                theme.surface,
                theme.overlay,
                theme.muted,
                theme.subtle,
                theme.text,
                theme.gold,
                theme.pine,
                theme.foam,
                theme.iris,
                theme.highlight_med,
                theme.highlight_high,
            ]
        };
        let mut app = with_history(60);
        app.background = Background::Theme;
        app.theme = &NORD;
        for help in [false, true] {
            if help {
                key(&mut app, crossterm::event::KeyCode::Char('?'));
            }
            let screen = render(&mut app, 160, 50);
            assert_eq!(screen[(159, 49)].bg, NORD.base);
            for cell in &screen.content {
                for colour in [cell.fg, cell.bg] {
                    assert!(!colours(&ROSE_PINE).contains(&colour), "{cell:?}");
                }
            }
        }
    }

    #[test]
    fn the_terminal_shows_in_place_of_the_grounds_of_every_theme_and_of_no_other_ground() {
        for theme in THEMES {
            let mut app = with_processes();
            app.theme = theme;
            for help in [false, true] {
                if help {
                    key(&mut app, KeyCode::Char('?'));
                }
                app.background = Background::Theme;
                let mut expected = render(&mut app, 160, 50);
                for cell in &mut expected.content {
                    if [theme.base, theme.surface].contains(&cell.bg) {
                        cell.set_bg(Color::Reset);
                    }
                }
                app.background = Background::Terminal;
                let screen = render(&mut app, 160, 50);
                for (shown, wanted) in screen.content.iter().zip(&expected.content) {
                    let cell = |cell: &ratatui::buffer::Cell| (cell.symbol().to_owned(), cell.bg);
                    assert_eq!(cell(shown), cell(wanted), "{} with help {help}", theme.name);
                }
                assert_eq!(screen[(159, 49)].bg, Color::Reset, "{}", theme.name);
                // The label of the tool is dark text on iris, and the dark is the base.
                assert_eq!(screen[(1, 0)].fg, theme.base, "{}", theme.name);
                assert_eq!(screen[(1, 0)].bg, theme.iris, "{}", theme.name);
            }
        }
    }

    #[test]
    fn the_lines_of_a_screen_are_stronger_over_the_terminal() {
        use crate::app::tests::{process, reading_of};
        for theme in THEMES {
            let mut app = App::new("test-host".into());
            app.theme = theme;
            app.apply(reading_of(vec![
                process(1, None, 50.0),
                process(2, Some(1), 40.0),
            ]));
            for (background, frame, branch) in [
                (Background::Theme, theme.highlight_med, theme.highlight_high),
                (Background::Terminal, theme.muted, theme.muted),
            ] {
                app.background = background;
                let screen = render(&mut app, 160, 50);
                let list = app.drawn(Pane::Proc).inner(Margin::new(1, 1));
                let line = list
                    .positions()
                    .find(|at| screen[*at].symbol() == "└")
                    .expect("the child has a branch");
                assert_eq!(screen[(0, 1)].fg, frame, "{} {background:?}", theme.name);
                assert_eq!(screen[line].fg, branch, "{} {background:?}", theme.name);
            }
        }
    }

    #[test]
    fn short_screens_keep_the_selected_process_visible() {
        for (width, height) in [(80, 24), (99, 30), (164, 46)] {
            let mut app = with_processes();
            // Given a process list with two running processes
            for (press, name) in [(None, "[p1]"), (Some(KeyCode::Down), "[p2]")] {
                // When the selection changes
                if let Some(press) = press {
                    key(&mut app, press);
                }
                let screen = render(&mut app, width, height);
                // Then the process list shows the selection brackets around its name
                assert!(
                    (0..height).any(|y| row(&screen, y).contains(name)),
                    "{name} at {width}x{height}"
                );
            }
        }
    }

    #[test]
    fn short_help_pages_reach_the_quit_binding_and_return_to_the_first_page() {
        use crossterm::event::KeyCode;
        let mut app = with_processes();
        key(&mut app, KeyCode::Char('?'));
        // When the reader pages forward and back
        for (press, binding) in [
            (None, "j, k"),
            (Some(KeyCode::PageDown), "q, Ctrl-C"),
            (Some(KeyCode::PageUp), "j, k"),
        ] {
            if let Some(press) = press {
                key(&mut app, press);
            }
            let screen = render(&mut app, 80, 24);
            // Then the requested binding is visible on that page
            assert!(
                (0..24).any(|y| row(&screen, y).contains(binding)),
                "{binding}"
            );
        }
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
