//! The proc panel: the process tree with the selected row in a gold bracket.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};

use crate::app::{App, Pane};
use crate::tree::IDLE;
use crate::ui::cpu::{NARROW, level};
use crate::ui::units::bytes;
use crate::ui::widgets::{pane, spark};

const PID: u16 = 7;
const USER: u16 = 9;
const MEM: u16 = 7;
const GPU: u16 = 7;
const CPU: u16 = 7;
const BAR: u16 = 10;
/// The CPU samples that the sparkline of a row draws.
const SPARK: usize = 10;
/// The lowest top of the scale of a row sparkline, as a share of one core. Each line scales to
/// its own peak, so a light load still shows its shape, and this floor keeps a flicker of a few
/// percent from looking like a full core.
pub const SPARK_FLOOR: f32 = 25.0;

pub fn draw(buf: &mut Buffer, area: Rect, app: &mut App) {
    let theme = app.palette();
    let view = &app.view;
    let shape = view.shown().label();
    let filter = if view.filter.is_empty() {
        String::new()
    } else {
        format!("/{} · ", view.filter)
    };
    let note = format!(
        "{filter}{shape} · {} · {} processes",
        view.sort.label(),
        app.listed()
    );
    let inner = pane(buf, area, app, Pane::Proc, &note);
    let wide = area.width >= NARROW;
    let fixed = PID + 1 + MEM + GPU + CPU + if wide { USER + BAR } else { 0 };
    if inner.height < 2 || inner.width < fixed + 8 {
        return;
    }
    let name_width = inner.width - fixed;
    let marker_x = inner.x + PID;
    let name_x = marker_x + 1;
    let user_x = name_x + name_width;
    let mem_x = user_x + if wide { USER } else { 0 };
    let gpu_x = mem_x + MEM;
    let cpu_x = gpu_x + GPU;
    let bar_x = cpu_x + CPU;

    let head = Style::new().fg(theme.muted).add_modifier(Modifier::BOLD);
    buf.set_string(inner.x, inner.y, format!("{:>6}", "pid"), head);
    buf.set_string(name_x, inner.y, "name", head);
    if wide {
        buf.set_string(user_x, inner.y, "user", head);
    }
    buf.set_string(mem_x, inner.y, format!("{:>6}", "mem"), head);
    buf.set_string(gpu_x, inner.y, format!("{:>6}", "gpu%"), head);
    buf.set_string(cpu_x, inner.y, format!("{:>6}", "cpu%"), head);

    let height = usize::from(inner.height - 1);
    if app.selected < app.proc_offset {
        app.proc_offset = app.selected;
    } else if app.selected >= app.proc_offset + height {
        app.proc_offset = app.selected + 1 - height;
    }
    app.proc_offset = app.proc_offset.min(app.rows.len().saturating_sub(height));

    for (i, row) in app
        .rows
        .iter()
        .enumerate()
        .skip(app.proc_offset)
        .take(height)
    {
        let y = inner.y + 1 + u16::try_from(i - app.proc_offset).unwrap_or(u16::MAX);
        let process = row.process.as_ref();
        let load = row.load;
        let on = i == app.selected;
        if row.head {
            let band = Rect::new(inner.x, y, inner.width, 1);
            buf.set_style(band, Style::new().bg(theme.overlay));
        }
        let pid_colour = if on { theme.marked() } else { theme.subtle };
        buf.set_string(
            inner.x,
            y,
            process.map_or_else(String::new, |p| format!("{:>6}", p.pid)),
            Style::new().fg(pid_colour),
        );

        let branch_width = u16::try_from(row.branch.chars().count()).unwrap_or(u16::MAX);
        buf.set_stringn(
            name_x,
            y,
            &row.branch,
            usize::from(name_width),
            Style::new().fg(theme.branch()),
        );
        // One cell stays free after the name for the closing bracket.
        let room = usize::from(name_width.saturating_sub(branch_width + 1));
        let name = clip(&row.name, room);
        let name_style = if on {
            Style::new().fg(theme.marked()).add_modifier(Modifier::BOLD)
        } else if row.head {
            Style::new().fg(theme.text).add_modifier(Modifier::BOLD)
        } else if process.is_some() && load.cpu.max(load.gpu.unwrap_or(0.0)) >= 10.0 {
            Style::new().fg(theme.text)
        } else if process.is_none() {
            Style::new().fg(theme.muted)
        } else {
            Style::new().fg(theme.subtle)
        };
        let name_end = buf
            .set_stringn(name_x + branch_width, y, &name, room, name_style)
            .0;
        if on {
            let marker = if app.focus == Pane::Proc {
                theme.marker()
            } else {
                theme.muted
            };
            let marker = Style::new().fg(marker).add_modifier(Modifier::BOLD);
            buf.set_string(marker_x, y, "[", marker);
            buf.set_string(name_end, y, "]", marker);
        }
        if row.count > 1 {
            let after = name_end + 2;
            if after + 1 < user_x {
                buf.set_stringn(
                    after,
                    y,
                    format!("{} processes", row.count),
                    usize::from(user_x - after - 1),
                    Style::new().fg(theme.muted),
                );
            }
        }

        if row.members.is_empty() {
            continue;
        }
        if let Some(process) = process.filter(|_| wide) {
            let user = clip(or_dash(&process.user), usize::from(USER - 1));
            buf.set_string(user_x, y, user, Style::new().fg(theme.muted));
        }
        buf.set_string(
            mem_x,
            y,
            format!(
                "{:>6}",
                if load.memory == 0 {
                    "-".to_owned()
                } else {
                    bytes(load.memory)
                }
            ),
            Style::new().fg(theme.foam),
        );
        let (gpu, gpu_colour) = load.gpu.map_or_else(
            || ("-".to_owned(), theme.muted),
            |gpu| (format!("{gpu:.1}"), level(theme, gpu)),
        );
        buf.set_string(gpu_x, y, format!("{gpu:>6}"), Style::new().fg(gpu_colour));
        let colour = level(theme, load.cpu);
        buf.set_string(
            cpu_x,
            y,
            format!("{:>6.1}", load.cpu),
            Style::new().fg(colour),
        );
        if !wide {
            continue;
        }
        let mut cells = [0.0; SPARK];
        let line = app.cpu_tail(&row.members, &mut cells);
        // An idle process draws no line, so the hundreds of idle rows stay quiet.
        if line.iter().any(|cpu| *cpu >= IDLE) {
            let top = line.iter().fold(SPARK_FLOOR, |a, b| a.max(*b));
            spark(buf, Rect::new(bar_x + 1, y, BAR - 1, 1), line, top, colour);
        }
    }
}

/// The system hides the user and the memory of another user's process, and a dash says so.
fn or_dash(text: &str) -> &str {
    if text.is_empty() { "-" } else { text }
}

/// Cuts `text` to `width` characters, ending in `…` when it was longer.
pub fn clip(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_owned()
    } else {
        let mut cut: String = text.chars().take(width.saturating_sub(1)).collect();
        cut.push('…');
        cut
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::app::tests::{process, reading_of};
    use crate::theme::ROSE_PINE;
    use crate::tree::Shape;
    use crate::ui::tests::row;

    fn app_with(count: u32) -> App {
        let mut app = App::new("host".into());
        let processes = (1..=count)
            .map(|pid| process(pid, None, (count - pid) as f32))
            .collect();
        app.apply(reading_of(processes));
        app
    }

    fn drawn(app: &mut App, width: u16, height: u16) -> Buffer {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area, app);
        buf
    }

    #[test]
    fn the_panel_is_focused_and_counts_the_processes() {
        let buf = drawn(&mut app_with(3), 120, 10);
        assert_eq!(buf[(0, 0)].fg, ROSE_PINE.marker());
        let top = row(&buf, 0);
        assert!(top.contains(" proc "), "{top}");
        assert!(top.contains("3 processes"), "{top}");
    }

    #[test]
    fn a_wide_panel_heads_every_column() {
        let header = row(&drawn(&mut app_with(3), 120, 10), 1);
        for name in ["pid", "name", "user", "mem", "gpu%", "cpu%"] {
            assert!(header.contains(name), "{name} in {header}");
        }
    }

    #[test]
    fn a_narrow_panel_drops_the_user() {
        let header = row(&drawn(&mut app_with(3), 60, 10), 1);
        assert!(!header.contains("user"), "{header}");
        assert!(
            header.contains("gpu%") && header.contains("cpu%"),
            "{header}"
        );
    }

    #[test]
    fn the_selected_row_sits_in_a_gold_bracket() {
        let mut app = app_with(3);
        app.selected = 1;
        let buf = drawn(&mut app, 120, 10);
        let line = row(&buf, 3);
        assert!(line.contains("[p2]"), "{line}");
        let open = line.find('[').unwrap();
        let x = u16::try_from(line[..open].chars().count()).unwrap();
        assert_eq!(buf[(x, 3)].fg, ROSE_PINE.marker());
        assert_eq!(buf[(x + 1, 3)].fg, ROSE_PINE.marked());
        assert!(!row(&buf, 2).contains('['), "{}", row(&buf, 2));
    }

    #[test]
    fn the_bracket_turns_grey_when_another_pane_has_the_keys() {
        let mut app = app_with(3);
        app.focus = Pane::Cpu;
        let buf = drawn(&mut app, 120, 10);
        let line = row(&buf, 2);
        let open = line.find('[').unwrap();
        let x = u16::try_from(line[..open].chars().count()).unwrap();
        assert_eq!(buf[(x, 2)].fg, app.palette().muted);
        assert_eq!(buf[(0, 0)].fg, app.palette().border());
    }

    #[test]
    fn the_list_scrolls_to_keep_the_selection_in_view() {
        let mut app = app_with(50);
        app.selected = 30;
        let buf = drawn(&mut app, 120, 10);
        let shown: String = (2..9).map(|y| row(&buf, y)).collect();
        assert!(shown.contains("[p31]"), "{shown}");
        assert!(app.proc_offset > 0);
    }

    #[test]
    fn the_title_gives_the_shape_the_sort_and_the_filter() {
        let mut app = app_with(3);
        app.view.shape = Shape::List;
        app.view.sort = crate::tree::Sort::Memory;
        app.view.filter = "p".into();
        let top = row(&drawn(&mut app, 120, 10), 0);
        assert!(top.contains("/p · list · mem ↓ · 3 processes"), "{top}");
    }

    #[test]
    fn a_folded_row_counts_what_it_hides() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 0.0),
            process(2, Some(1), 0.0),
            process(3, Some(2), 0.0),
        ]));
        let line = row(&drawn(&mut app, 120, 10), 2);
        assert!(line.contains("p1] 3 processes"), "{line}");
    }

    #[test]
    fn an_app_header_has_a_band_and_the_title_names_the_shape() {
        let mut app = App::new("host".into());
        app.view.shape = Shape::Apps;
        let mut helper = process(2, Some(1), 4.0);
        helper.name = "helper".into();
        app.apply(reading_of(vec![process(1, None, 3.0), helper]));
        let buf = drawn(&mut app, 120, 10);
        assert!(row(&buf, 0).contains("apps · cpu ↓"), "{}", row(&buf, 0));
        assert_eq!(buf[(1, 2)].bg, ROSE_PINE.overlay);
        assert_eq!(buf[(118, 2)].bg, ROSE_PINE.overlay);
        assert_ne!(buf[(1, 3)].bg, ROSE_PINE.overlay);
    }

    #[test]
    fn a_more_line_has_the_sum_but_no_pid_and_the_title_counts_every_process() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(71, None, 5.0),
            process(72, None, 0.0),
            process(73, None, 0.0),
        ]));
        let buf = drawn(&mut app, 120, 10);
        let line = row(&buf, 3);
        assert!(line.starts_with("│        +2 more"), "{line}");
        assert!(line.contains("2.0M"), "{line}");
        assert!(row(&buf, 0).contains("3 processes"), "{}", row(&buf, 0));
    }

    #[test]
    fn a_figure_the_system_hides_reads_as_a_dash() {
        let mut hidden = process(1, None, 0.0);
        hidden.user = String::new();
        hidden.memory = 0;
        hidden.gpu = None;
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![hidden]));
        let line = row(&drawn(&mut app, 120, 10), 2);
        let figures: Vec<&str> = line.split_whitespace().collect();
        assert!(figures.ends_with(&["-", "-", "-", "0.0", "│"]), "{line}");
    }

    #[test]
    fn a_wide_row_ends_in_a_sparkline_of_its_cpu() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![process(1, None, 0.0)]));
        app.apply(reading_of(vec![process(1, None, 100.0)]));
        let line = row(&drawn(&mut app, 120, 10), 2);
        assert!(line.contains("100.0") && line.contains("▁█│"), "{line}");
    }

    #[test]
    fn a_parent_row_gives_the_figures_of_its_group() {
        let mut helper = process(2, Some(1), 63.0);
        helper.gpu = Some(20.0);
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![process(1, None, 3.0), helper]));
        let line = row(&drawn(&mut app, 120, 10), 2);
        for figure in ["2.0M", "20.0", "66.0"] {
            assert!(line.contains(figure), "{figure} in {line}");
        }
    }

    #[test]
    fn a_light_load_still_shows_its_shape() {
        let mut app = App::new("host".into());
        for cpu in [5.0, 10.0] {
            app.apply(reading_of(vec![process(1, None, cpu)]));
        }
        let line = row(&drawn(&mut app, 120, 10), 2);
        assert!(line.contains("▂▄│"), "{line}");
    }

    #[test]
    fn a_row_gives_the_gpu_share_before_the_cpu() {
        let mut busy = process(1, None, 3.0);
        busy.gpu = Some(42.5);
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![busy]));
        let line = row(&drawn(&mut app, 60, 10), 2);
        let figures: Vec<&str> = line.split_whitespace().collect();
        assert!(figures.ends_with(&["42.5", "3.0", "│"]), "{line}");
    }

    #[test]
    fn a_row_gives_the_memory_and_the_cpu() {
        let line = row(&drawn(&mut app_with(3), 120, 10), 2);
        assert!(line.contains("1.0M"), "{line}");
        assert!(line.contains("2.0"), "{line}");
    }
}
