//! The state of the monitor. Keys change it, and the interface reads it.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::sample::{HISTORY, History, Process, Reading};

/// How often the monitor takes a sample and redraws.
pub const TICK: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub struct App {
    pub host: String,
    /// The brand of the CPU, such as `Apple M4 Pro`.
    pub cpu_name: String,
    pub should_quit: bool,
    pub history: History,
    pub processes: Vec<Process>,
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
            processes: Vec::new(),
            uptime: None,
            load: None,
        }
    }

    pub fn apply(&mut self, reading: Reading) {
        self.history.push(reading.sample);
        self.processes = reading.processes;
        self.uptime = reading.uptime;
        self.load = reading.load;
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.should_quit = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
