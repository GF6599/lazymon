//! The state of the monitor. Keys change it, and the interface reads it.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// How often the monitor takes a sample and redraws.
pub const TICK: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub struct App {
    pub host: String,
    pub should_quit: bool,
}

impl App {
    pub fn new(host: String) -> Self {
        Self {
            host,
            should_quit: false,
        }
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
