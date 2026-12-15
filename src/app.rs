//! The state of the monitor. Keys change it, and the interface reads it.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::sample::{HISTORY, History, Reading};
use crate::tree::{self, Row};

/// How often the monitor takes a sample and redraws.
pub const TICK: Duration = Duration::from_millis(500);
/// How far Page Up and Page Down move the selection.
const PAGE: isize = 10;

#[derive(Debug)]
pub struct App {
    pub host: String,
    /// The brand of the CPU, such as `Apple M4 Pro`.
    pub cpu_name: String,
    pub should_quit: bool,
    pub history: History,
    /// The processes of the last reading, in tree order.
    pub rows: Vec<Row>,
    /// The index of the selected row.
    pub selected: usize,
    /// The first row the proc panel shows. The panel keeps the selection in view.
    pub proc_offset: usize,
    /// Seconds since boot, from the last reading.
    pub uptime: Option<u64>,
    /// The 1, 5 and 15 minute load averages, from the last reading.
    pub load: Option<[f64; 3]>,
}

impl App {
    pub fn new(host: String) -> Self {
        Self {
            host,
            cpu_name: String::new(),
            should_quit: false,
            history: History::new(HISTORY),
            rows: Vec::new(),
            selected: 0,
            proc_offset: 0,
            uptime: None,
            load: None,
        }
    }

    pub fn apply(&mut self, reading: Reading) {
        self.history.push(reading.sample);
        let pid = self.rows.get(self.selected).map(|row| row.process.pid);
        self.rows = tree::rows(&reading.processes);
        self.selected = pid
            .and_then(|pid| self.rows.iter().position(|row| row.process.pid == pid))
            .unwrap_or(self.selected)
            .min(self.rows.len().saturating_sub(1));
        self.uptime = reading.uptime;
        self.load = reading.load;
    }

    fn move_by(&mut self, rows: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(rows).min(last);
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
            }
            KeyCode::Down => self.move_by(1),
            KeyCode::Up => self.move_by(-1),
            KeyCode::PageDown => self.move_by(PAGE),
            KeyCode::PageUp => self.move_by(-PAGE),
            KeyCode::Home => self.selected = 0,
            KeyCode::End => self.selected = self.rows.len().saturating_sub(1),
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sample::{Process, Sample};

    pub fn process(pid: u32, parent: Option<u32>, cpu: f32) -> Process {
        Process {
            pid,
            parent,
            name: format!("p{pid}"),
            user: "dev".into(),
            cpu,
            memory: 1 << 20,
        }
    }

    pub fn reading_of(processes: Vec<Process>) -> Reading {
        Reading {
            sample: Sample {
                cores: vec![0.0],
                cpu: 0.0,
                mem_used: 1,
                mem_total: 2,
                swap_used: 0,
                swap_total: 0,
            },
            processes,
            uptime: None,
            load: None,
        }
    }

    fn selected_pid(app: &App) -> u32 {
        app.rows[app.selected].process.pid
    }

    fn three_roots(a: f32, b: f32, c: f32) -> Reading {
        reading_of(vec![
            process(1, None, a),
            process(2, None, b),
            process(3, None, c),
        ])
    }

    #[test]
    fn the_arrows_move_the_selection_and_stop_at_the_ends() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 1);
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 2);
        press(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 3);
        press(&mut app, KeyCode::Home, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 1);
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 3);
    }

    #[test]
    fn the_selection_stays_on_its_process_when_the_order_changes() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        app.apply(three_roots(10.0, 20.0, 30.0));
        assert_eq!(selected_pid(&app), 2);
        assert_eq!(app.selected, 1);
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        app.apply(three_roots(10.0, 20.0, 30.0));
        assert_eq!(selected_pid(&app), 1);
    }

    #[test]
    fn the_selection_stays_in_the_list_when_its_process_ends() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        app.apply(reading_of(vec![process(1, None, 30.0)]));
        assert_eq!(app.selected, 0);
    }

    fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
        app.on_key(KeyEvent::new(code, modifiers));
    }

    #[test]
    fn q_quits() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('q'), KeyModifiers::NONE);
        assert!(app.should_quit);
    }

    #[test]
    fn control_c_quits() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(app.should_quit);
    }

    #[test]
    fn a_plain_c_does_not_quit() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!app.should_quit);
    }
}
