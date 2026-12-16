//! The detail pane: the selected process beyond its row.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::app::App;
use crate::theme;
use crate::ui::units::span;
use crate::ui::widgets::panel;

/// A pane at least this tall lists the facts in two columns, a lower one puts them on one line.
const TALL: u16 = 12;
/// The lines of a long command that a tall pane shows.
const COMMAND_LINES: usize = 3;
/// The cells of a fact label in a tall pane.
const LABEL: u16 = 10;

pub fn draw(buf: &mut Buffer, area: Rect, app: &App) {
    let Some(row) = app.rows.get(app.selected) else {
        panel(buf, area, "detail", "", false);
        return;
    };
    let process = &row.process;
    let inner = panel(buf, area, "detail", &process.pid.to_string(), false);
    if inner.is_empty() {
        return;
    }
    let detail = app.selected_detail();
    let dash = || "-".to_owned();
    let parent = process
        .parent
        .and_then(|pid| app.process(pid).map(|p| format!("{pid} {}", p.name)))
        .unwrap_or_else(dash);
    let user = if process.user.is_empty() {
        dash()
    } else {
        process.user.clone()
    };
    let started = detail.map_or_else(dash, |d| span(d.run_time));
    let cpu_time = detail.map_or_else(dash, |d| span(d.cpu_time / 1_000));
    let threads = detail
        .and_then(|d| d.threads)
        .map_or_else(dash, |n| n.to_string());
    let state = detail.map_or_else(dash, |d| d.state.to_lowercase());
    let command = detail
        .map(|d| d.command.as_str())
        .filter(|c| !c.is_empty())
        .unwrap_or("-");

    let width = usize::from(inner.width);
    let mut y = inner.y;
    let mut line = |buf: &mut Buffer, text: &str, style: Style| {
        if y < inner.bottom() {
            buf.set_stringn(inner.x, y, text, width, style);
            y += 1;
        }
    };
    let name = Style::new().fg(theme::MARKED).add_modifier(Modifier::BOLD);
    line(buf, &process.name, name);
    let muted = Style::new().fg(theme::MUTED);
    if inner.height < TALL {
        line(buf, command, muted);
        let facts =
            format!("parent {parent} · {user} · up {started} · {threads} threads · {cpu_time} cpu");
        line(buf, &facts, Style::new().fg(theme::SUBTLE));
        return;
    }
    let chars: Vec<char> = command.chars().collect();
    for part in chars.chunks(width.max(1)).take(COMMAND_LINES) {
        line(buf, &part.iter().collect::<String>(), muted);
    }
    line(buf, "", muted);
    let facts = [
        ("parent", parent),
        ("user", user),
        ("started", format!("{started} ago")),
        ("cpu time", cpu_time),
        ("threads", threads),
        ("state", state),
    ];
    let column = inner.width / 2;
    for (n, (label, value)) in (0..).zip(facts) {
        let (col, at) = (n / 3, y + n % 3);
        if at >= inner.bottom() {
            continue;
        }
        let x = inner.x + col * column;
        let room = usize::from(column.saturating_sub(LABEL + 1));
        buf.set_stringn(
            x,
            at,
            label,
            usize::from(LABEL),
            Style::new().fg(theme::SUBTLE),
        );
        buf.set_stringn(x + LABEL, at, value, room, Style::new().fg(theme::TEXT));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::app::tests::{process, reading_of};
    use crate::sample::Detail;
    use crate::ui::tests::row;

    /// launchd with one busy child, the child selected and its detail read.
    fn app_on_child(detail: bool) -> App {
        let mut app = App::new("host".into());
        let mut child = process(1224, Some(1), 195.3);
        child.name = "VirtualMachine".into();
        let mut root = process(1, None, 0.0);
        root.name = "launchd".into();
        app.apply(reading_of(vec![root, child]));
        app.selected = 1;
        if detail {
            app.detail = Some((
                (1224, 0),
                Detail {
                    command: "/System/Library/VirtualMachine --vm-id 42".into(),
                    state: "Sleeping".into(),
                    run_time: 2 * 86_400 + 16 * 3_600 + 5,
                    cpu_time: (38 * 3_600 + 17 * 60 + 24) * 1_000,
                    threads: Some(27),
                },
            ));
        }
        app
    }

    fn drawn(app: &App, width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, app);
        buf
    }

    fn text(buf: &Buffer) -> String {
        (0..buf.area.height)
            .map(|y| row(buf, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_side_pane_gives_the_name_the_command_and_the_facts() {
        let shown = text(&drawn(&app_on_child(true), 64, 23));
        for part in [
            " detail ",
            "1224",
            "VirtualMachine",
            "--vm-id 42",
            "1 launchd",
            "dev",
            "2d 16h",
            "1d 14h",
            "27",
            "sleeping",
        ] {
            assert!(shown.contains(part), "{part} in\n{shown}");
        }
    }

    #[test]
    fn a_strip_puts_the_facts_on_one_line() {
        let buf = drawn(&app_on_child(true), 80, 9);
        let facts = row(&buf, 3);
        assert!(
            facts.contains("parent 1 launchd · dev · up 2d 16h · 27 threads · 1d 14h cpu"),
            "{facts}"
        );
    }

    #[test]
    fn a_pane_with_no_detail_yet_shows_dashes() {
        let shown = text(&drawn(&app_on_child(false), 64, 23));
        assert!(shown.contains("VirtualMachine"), "{shown}");
        assert!(shown.contains("1 launchd"), "{shown}");
        assert!(!shown.contains("27"), "{shown}");
    }

    #[test]
    fn a_tiny_pane_draws_inside_its_area() {
        for (width, height) in [(1, 1), (5, 3), (20, 4)] {
            drawn(&app_on_child(true), width, height);
        }
    }
}
