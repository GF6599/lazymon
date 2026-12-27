//! # lazymon: a terminal system monitor.
//!
//! ```text
//! main ─► run() ─► loop { draw → wait for a key or the next sample → apply }
//!              ├── app    State: the samples, the selection, the focus
//!              ├── config Reads the settings and keeps the theme between starts
//!              ├── gpu    Reads the Apple silicon GPU from the I/O registry
//!              ├── ps     Reads the processes that the system hides from sysinfo
//!              ├── sample Reads the machine and keeps the history
//!              ├── signal Ends a process the reader chose
//!              ├── ui     State → ratatui frame
//!              ├── tree   Processes in parent order
//!              └── theme  The palettes
//! ```

mod app;
mod config;
mod gpu;
mod ps;
mod sample;
mod signal;
mod theme;
mod tree;
mod ui;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyEventKind};

fn main() {
    if let Err(e) = run() {
        eprintln!("lazymon: {e}");
        std::process::exit(1);
    }
}

/// Opens the alternate screen, runs the loop, and restores the terminal on every exit.
fn run() -> std::io::Result<()> {
    // The config and the sampler come before the terminal opens, so an error prints on a normal
    // screen.
    let config_path = config::path();
    let config::Config { theme, background } = match &config_path {
        Some(path) => config::load(path)?,
        None => config::Config::default(),
    };
    let mut sampler = sample::Sampler::new()
        .map_err(|e| std::io::Error::other(format!("cannot read the system: {e}")))?;
    let terminate = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&terminate))?;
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
    // ratatui's panic hook leaves raw mode and the alternate screen only, so this one turns the
    // mouse capture off before it.
    let restore_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        release_mouse();
        restore_hook(info);
    }));
    let result = (|| -> std::io::Result<()> {
        crossterm::execute!(std::io::stdout(), crossterm::event::EnableMouseCapture)?;
        let host = sysinfo::System::host_name().unwrap_or_else(|_| "localhost".into());
        let mut app = app::App::new(host);
        app.theme = theme;
        app.background = background;
        app.cpu_name = sampler.cpu_name().to_owned();
        app.disk_name = sampler.disk_name().to_owned();
        app.gpu_name = gpu::model().unwrap_or_default();
        let mut next = Instant::now() + app::TICK;
        while !terminate.load(Ordering::Relaxed) {
            terminal.draw(|frame| ui::draw(frame, &mut app))?;
            if event::poll(next.saturating_duration_since(Instant::now()))? {
                match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                    Event::Mouse(mouse) => app.on_mouse(mouse),
                    _ => {}
                }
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
            if std::mem::take(&mut app.save_theme)
                && let Some(path) = &config_path
                && let Err(e) = config::save(path, app.theme)
            {
                app.notice = Some(format!("theme not saved: {e}"));
            }
            if app.should_quit {
                return Ok(());
            }
            let ticked = Instant::now() >= next;
            if ticked {
                app.apply(sampler.read());
                next = app::next_tick(next, Instant::now());
            }
            // A new selection reads its detail at once, so the pane never waits for a tick. Each
            // read runs `ps`, so a burst of keys reads only the row it ends on.
            let wanted = app.selection();
            let moved = app.detail.as_ref().map(|(key, _)| *key) != wanted;
            if ticked || (moved && !event::poll(Duration::ZERO)?) {
                app.detail = wanted.and_then(|(pid, start)| {
                    sampler
                        .detail(pid, start)
                        .map(|detail| ((pid, start), detail))
                });
            }
        }
        Ok(())
    })();
    release_mouse();
    ratatui::restore();
    result
}

/// Turns the mouse capture off. A failure is ignored: the caller is already leaving, and the
/// error that made it leave is the one worth reporting.
fn release_mouse() {
    let _ = crossterm::execute!(std::io::stdout(), crossterm::event::DisableMouseCapture);
}
