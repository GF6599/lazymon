//! # lazytop: a terminal system monitor.
//!
//! ```text
//! main ─► run() ─► loop { draw → wait for a key or the next sample → apply }
//!              ├── app    State: the samples, the selection, the focus
//!              ├── gpu    Reads the Apple silicon GPU from the I/O registry
//!              ├── sample Reads the machine and keeps the history
//!              ├── signal Ends a process the reader chose
//!              ├── ui     State → ratatui frame
//!              ├── tree   Processes in parent order
//!              └── theme  The Rose Pine palette
//! ```

mod app;
mod gpu;
mod sample;
mod signal;
mod theme;
mod tree;
mod ui;

use std::time::Instant;

use crossterm::event::{self, Event, KeyEventKind};

fn main() {
    if let Err(e) = run() {
        eprintln!("lazytop: {e}");
        std::process::exit(1);
    }
}

/// Opens the alternate screen, runs the loop, and restores the terminal on every exit.
fn run() -> std::io::Result<()> {
    // The sampler starts before the terminal opens, so its error prints on a normal screen.
    let mut sampler = sample::Sampler::new()
        .map_err(|e| std::io::Error::other(format!("cannot read the system: {e}")))?;
    // try_init can fail after it has turned raw mode on, so its error path restores too.
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(e) => {
            ratatui::restore();
            return Err(std::io::Error::new(
                e.kind(),
                format!("cannot open the terminal: {e}"),
            ));
        }
    };
    let result = (|| -> std::io::Result<()> {
        let host = sysinfo::System::host_name().unwrap_or_else(|_| "localhost".into());
        let mut app = app::App::new(host);
        app.cpu_name = sampler.cpu_name().to_owned();
        app.disk_name = sampler.disk_name().to_owned();
        app.gpu_name = gpu::model().unwrap_or_default();
        let mut next = Instant::now() + app::TICK;
        loop {
            terminal.draw(|frame| ui::draw(frame, &mut app))?;
            if event::poll(next.saturating_duration_since(Instant::now()))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                app.on_key(key);
                if let Some((pid, start)) = app.kill.take() {
                    app.notice = Some(if !sampler.is_running(pid, start) {
                        format!("{pid} ended before the signal")
                    } else {
                        match signal::terminate(pid) {
                            Ok(()) => format!("sent TERM to {pid}"),
                            Err(e) => format!("kill {pid}: {e}"),
                        }
                    });
                }
            }
            if app.should_quit {
                return Ok(());
            }
            if Instant::now() >= next {
                app.apply(sampler.read());
                next = app::next_tick(next, Instant::now());
            }
        }
    })();
    ratatui::restore();
    result
}
