//! The detail pane: the selected process beyond its row.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};

use crate::app::{App, LINE, Pane};
use crate::theme::Palette;
use crate::tree::{Load, Row};
use crate::ui::proc::{SPARK_FLOOR, clip};
use crate::ui::units::{bytes, span};
use crate::ui::widgets::{SAMPLES, braille, pane};
use crate::ui::{cpu, gpu, mem};

/// A pane at least this tall lists the facts in two columns, a lower one puts them on one line.
const TALL: u16 = 12;
/// The lines of a long command that a tall pane shows.
const COMMAND_LINES: usize = 3;
/// The cells of a fact label in a tall pane.
const LABEL: u16 = 10;
/// The rows of the memory and of the GPU graph in a tall pane, each with its label.
const SMALL_GRAPH: u16 = 3;

/// One graph of the pane: a label with the current figure over the samples.
struct Graph {
    label: String,
    colour: Color,
    samples: Vec<f32>,
    /// The lowest top of the scale. Each graph scales to its own peak above it.
    floor: f32,
    colours: Vec<Color>,
}

impl Graph {
    fn draw(&self, buf: &mut Buffer, theme: &Palette, area: Rect, note: &str) {
        if area.height == 0 {
            return;
        }
        buf.set_stringn(
            area.x,
            area.y,
            &self.label,
            usize::from(area.width),
            Style::new().fg(self.colour),
        );
        let used = u16::try_from(self.label.chars().count()).unwrap_or(u16::MAX);
        let wanted = u16::try_from(note.chars().count()).unwrap_or(u16::MAX);
        if !note.is_empty() && used + wanted + 2 <= area.width {
            buf.set_string(
                area.right() - wanted,
                area.y,
                note,
                Style::new().fg(theme.muted),
            );
        }
        let top = self.samples.iter().fold(self.floor, |a, b| a.max(*b));
        let graph = Rect::new(area.x, area.y + 1, area.width, area.height - 1);
        let columns = usize::from(area.width) * usize::from(SAMPLES);
        if columns == 0 || graph.height == 0 {
            return;
        }
        if columns >= LINE {
            braille(buf, graph, &self.samples, top, &self.colours);
        } else {
            // Each dot keeps the peak in its interval. A young process starts at the right.
            let mut peaks = vec![0.0_f32; columns];
            let first = LINE - self.samples.len();
            for (tick, &value) in (first..LINE).zip(&self.samples) {
                let column = tick * columns / LINE;
                peaks[column] = peaks[column].max(value);
            }
            braille(buf, graph, &peaks, top, &self.colours);
        }
    }
}

/// The three graphs of the pane.
struct Graphs {
    theme: &'static Palette,
    cpu: Graph,
    mem: Graph,
    gpu: Graph,
}

impl Graphs {
    /// The graphs of `members` added up. `load` is their load of now, and `of` goes before each
    /// label.
    fn new(app: &App, of: &str, load: Load, members: &[(u32, u64)]) -> Self {
        let theme = app.palette();
        let line = app.samples(members);
        let memory = if load.memory == 0 {
            "-".to_owned()
        } else {
            bytes(load.memory)
        };
        let gpu = load
            .gpu
            .map_or_else(|| "-".to_owned(), |g| format!("{g:.1}%"));
        Self {
            theme,
            cpu: Graph {
                label: format!("{of}cpu {:.1}%", load.cpu),
                colour: cpu::level(theme, load.cpu),
                samples: line.cpu,
                floor: SPARK_FLOOR,
                colours: cpu::graph_colours(theme),
            },
            mem: Graph {
                label: format!("{of}mem {memory}"),
                colour: theme.foam,
                samples: line.memory,
                floor: 1.0,
                colours: mem::graph_colours(theme),
            },
            gpu: Graph {
                label: format!("{of}gpu {gpu}"),
                colour: theme.leaf,
                samples: line.gpu,
                floor: SPARK_FLOOR,
                colours: gpu::graph_colours(theme),
            },
        }
    }

    /// The CPU and the memory beside each other, for a low pane.
    fn side_by_side(&self, buf: &mut Buffer, area: Rect) {
        if area.height < 2 || area.width < 4 {
            return;
        }
        let half = area.width / 2;
        let mut left = area;
        left.width = half - 1;
        let mut right = area;
        right.x += half;
        right.width -= half;
        self.cpu.draw(buf, self.theme, left, "");
        self.mem.draw(buf, self.theme, right, "");
    }

    /// All three under each other, or the CPU alone where the rows run out.
    fn stacked(&self, buf: &mut Buffer, area: Rect) {
        let note = format!("last {} min", crate::app::LINE_SPAN.as_secs() / 60);
        if area.height < 2 {
            return;
        }
        if area.height < 2 * SMALL_GRAPH + 2 {
            self.cpu.draw(buf, self.theme, area, &note);
            return;
        }
        let mut place = area;
        place.height = area.height - 2 * SMALL_GRAPH;
        self.cpu.draw(buf, self.theme, place, &note);
        place.y = place.bottom();
        place.height = SMALL_GRAPH;
        self.mem.draw(buf, self.theme, place, "");
        place.y = place.bottom();
        self.gpu.draw(buf, self.theme, place, "");
    }
}

pub fn draw(buf: &mut Buffer, area: Rect, app: &App) {
    let theme = app.palette();
    let Some(row) = app.rows.get(app.selected) else {
        pane(buf, area, app, Pane::Detail, "");
        return;
    };
    let title = row
        .process
        .as_ref()
        .map_or_else(String::new, |p| p.pid.to_string());
    let inner = pane(buf, area, app, Pane::Detail, &title);
    if inner.is_empty() || row.members.is_empty() {
        return;
    }
    let Some(process) = &row.process else {
        several(buf, inner, app, row);
        return;
    };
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
    let started = detail.and_then(|d| d.run_time).map_or_else(dash, span);
    let started_ago = detail
        .and_then(|d| d.run_time)
        .map_or_else(dash, |s| format!("{} ago", span(s)));
    let cpu_time = detail
        .and_then(|d| d.cpu_time)
        .map_or_else(dash, |ms| span(ms / 1_000));
    let threads = detail
        .and_then(|d| d.threads)
        .map_or_else(dash, |n| n.to_string());
    let state = detail.map_or_else(dash, |d| d.state.to_lowercase());
    let command = detail
        .map(|d| d.command.as_str())
        .filter(|c| !c.is_empty())
        .unwrap_or("-");

    // A group has figures of its own, so the figures of its process need a name.
    let group = (row.members.len() > 1).then(|| summary(row));
    let graphs = Graphs::new(
        app,
        if group.is_some() { "own " } else { "" },
        Load::of(process),
        &[(process.pid, process.start)],
    );

    let width = usize::from(inner.width);
    let mut y = inner.y;
    let mut line = |buf: &mut Buffer, text: &str, style: Style| {
        if y < inner.bottom() {
            buf.set_stringn(inner.x, y, text, width, style);
            y += 1;
        }
    };
    let name = Style::new().fg(theme.marked()).add_modifier(Modifier::BOLD);
    line(buf, &process.name, name);
    if let Some(group) = group {
        line(buf, &group, Style::new().fg(theme.foam));
    }
    let muted = Style::new().fg(theme.muted);
    if inner.height < TALL {
        line(buf, &clip(command, width), muted);
        let facts =
            format!("parent {parent} · {user} · up {started} · {threads} threads · {cpu_time} cpu");
        line(buf, &facts, Style::new().fg(theme.subtle));
        let rest = Rect::new(inner.x, y, inner.width, inner.bottom().saturating_sub(y));
        graphs.side_by_side(buf, rest);
        return;
    }
    let chars: Vec<char> = clip(command, width * COMMAND_LINES).chars().collect();
    for part in chars.chunks(width.max(1)).take(COMMAND_LINES) {
        line(buf, &part.iter().collect::<String>(), muted);
    }
    line(buf, "", muted);
    let facts = [
        ("parent", parent),
        ("user", user),
        ("started", started_ago),
        ("cpu time", cpu_time),
        ("threads", threads),
        ("state", state),
    ];
    let column = inner.width / 2;
    let facts_y = y;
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
            Style::new().fg(theme.subtle),
        );
        buf.set_stringn(
            x + LABEL,
            at,
            clip(&value, room),
            room,
            Style::new().fg(theme.text),
        );
    }
    // The graphs start one row under the facts.
    let top = facts_y + 4;
    let rest = Rect::new(
        inner.x,
        top,
        inner.width,
        inner.bottom().saturating_sub(top),
    );
    graphs.stacked(buf, rest);
}

/// The pane of a line that stands for several groups: its name, its sum and its graphs.
fn several(buf: &mut Buffer, inner: Rect, app: &App, row: &Row) {
    let theme = app.palette();
    let width = usize::from(inner.width);
    let name = Style::new().fg(theme.marked()).add_modifier(Modifier::BOLD);
    buf.set_stringn(inner.x, inner.y, &row.name, width, name);
    if inner.height < 2 {
        return;
    }
    let figures = Style::new().fg(theme.foam);
    buf.set_stringn(inner.x, inner.y + 1, summary(row), width, figures);
    let graphs = Graphs::new(app, "", row.load, &row.members);
    let gap = if inner.height < TALL { 2 } else { 3 };
    let rest = Rect::new(
        inner.x,
        inner.y + gap,
        inner.width,
        inner.height.saturating_sub(gap),
    );
    if inner.height < TALL {
        graphs.side_by_side(buf, rest);
    } else {
        graphs.stacked(buf, rest);
    }
}

/// The figures of the whole group of a row on one line.
fn summary(row: &Row) -> String {
    let load = row.load;
    format!(
        "{} processes · cpu {:.1}% · gpu {} · mem {}",
        row.members.len(),
        load.cpu,
        load.gpu
            .map_or_else(|| "-".to_owned(), |g| format!("{g:.1}%")),
        bytes(load.memory),
    )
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
        let mut root = process(1, None, 1.0);
        root.name = "launchd".into();
        for _ in 0..20 {
            app.apply(reading_of(vec![root.clone(), child.clone()]));
        }
        app.selected = 1;
        if detail {
            app.detail = Some((
                (1224, 0),
                Detail {
                    command: "/System/Library/VirtualMachine --vm-id 42".into(),
                    state: "Sleeping".into(),
                    run_time: Some(2 * 86_400 + 16 * 3_600 + 5),
                    cpu_time: Some((38 * 3_600 + 17 * 60 + 24) * 1_000),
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
    fn a_pane_on_a_group_gives_the_group_and_the_process_alone() {
        let mut app = app_on_child(false);
        app.selected = 0;
        for (width, height) in [(64, 23), (80, 9)] {
            let shown = text(&drawn(&app, width, height));
            assert!(
                shown.contains("2 processes · cpu 196.3% · gpu 0.0% · mem 2.0M"),
                "{shown}"
            );
            assert!(shown.contains("own cpu 1.0%"), "{shown}");
        }
    }

    #[test]
    fn a_pane_on_a_more_line_gives_the_sum_of_its_groups() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 5.0),
            process(2, None, 0.0),
            process(3, None, 0.0),
        ]));
        app.selected = 1;
        for (width, height) in [(64, 23), (80, 9), (20, 3)] {
            let buf = drawn(&app, width, height);
            assert!(row(&buf, 1).contains("+2 more"), "{}", text(&buf));
        }
        let shown = text(&drawn(&app, 64, 23));
        assert!(shown.contains("2 processes · cpu 0.0%"), "{shown}");
        assert!(
            !shown.contains("parent") && !shown.contains("own"),
            "{shown}"
        );
    }

    fn has_braille(text: &str) -> bool {
        text.chars().any(|c| ('\u{2801}'..='\u{28ff}').contains(&c))
    }

    #[test]
    fn a_side_pane_graphs_the_cpu_memory_and_gpu_of_the_last_two_minutes() {
        let buf = drawn(&app_on_child(true), 64, 23);
        let shown = text(&buf);
        for part in ["cpu 195.3%", "last 2 min", "mem 1.0M", "gpu 0.0%"] {
            assert!(shown.contains(part), "{part} in\n{shown}");
        }
        let graph: String = (9..14).map(|y| row(&buf, y)).collect();
        assert!(has_braille(&graph), "{shown}");
    }

    #[test]
    fn a_narrow_detail_graph_keeps_an_early_cpu_peak() {
        let mut app = App::new("host".into());
        for tick in 0..LINE {
            let cpu = if tick == LINE / 4 { 100.0 } else { 0.0 };
            app.apply(reading_of(vec![process(42, None, cpu)]));
        }
        let buf = drawn(&app, 64, 23);
        let cpu_label = (0..buf.area.height)
            .find(|&y| row(&buf, y).contains("last 2 min"))
            .unwrap();
        let graph = row(&buf, cpu_label + 1);
        let peak = graph
            .chars()
            .position(|c| ('\u{2801}'..='\u{28ff}').contains(&c));
        assert_eq!(peak, Some(16), "{graph}");
    }

    #[test]
    fn a_strip_graphs_the_cpu_and_the_memory_side_by_side() {
        let buf = drawn(&app_on_child(true), 80, 9);
        let label = row(&buf, 4);
        assert!(
            label.contains("cpu 195.3%") && label.contains("mem 1.0M"),
            "{label}"
        );
        assert!(has_braille(&row(&buf, 5)), "{}", text(&buf));
    }

    #[test]
    fn a_command_that_does_not_fit_ends_in_an_ellipsis() {
        let mut app = app_on_child(true);
        if let Some((_, detail)) = app.detail.as_mut() {
            detail.command = "x".repeat(300);
        }
        let tall = drawn(&app, 64, 23);
        assert!(
            row(&tall, 4)
                .trim_end_matches('│')
                .trim_end()
                .ends_with('…')
        );
        let strip = drawn(&app, 80, 9);
        assert!(
            row(&strip, 2)
                .trim_end_matches('│')
                .trim_end()
                .ends_with('…')
        );
    }

    #[test]
    fn hidden_times_read_as_dashes() {
        let mut app = app_on_child(true);
        if let Some((_, detail)) = app.detail.as_mut() {
            detail.run_time = None;
            detail.cpu_time = None;
            detail.threads = None;
        }
        let tall = text(&drawn(&app, 64, 23));
        assert!(!tall.contains("ago"), "{tall}");
        assert!(tall.contains("cpu time  -"), "{tall}");
        let strip = row(&drawn(&app, 80, 9), 3);
        assert!(strip.contains("up - · - threads · - cpu"), "{strip}");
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
