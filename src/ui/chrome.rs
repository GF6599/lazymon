//! The powerline bar on the top row and the key list on the bottom row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::app::{App, Mode, Pane, TICK};
use crate::theme::Palette;
use crate::ui::keys::{ALWAYS, KEYS};

/// The powerline separators. Ghostty and other modern terminals draw them without a Nerd Font.
const POINT_RIGHT: &str = "\u{e0b0}";
const POINT_LEFT: &str = "\u{e0b2}";

struct Segment {
    text: String,
    fg: Color,
    bg: Color,
    bold: bool,
}

impl Segment {
    fn new(text: impl Into<String>, fg: Color, bg: Color) -> Self {
        Self {
            text: format!(" {} ", text.into()),
            fg,
            bg,
            bold: false,
        }
    }

    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    fn span(&self) -> Span<'static> {
        let mut style = Style::new().fg(self.fg).bg(self.bg);
        if self.bold {
            style = style.add_modifier(Modifier::BOLD);
        }
        Span::styled(self.text.clone(), style)
    }
}

/// Segments that point right, starting at the left edge.
fn left(theme: &Palette, segments: &[Segment]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let next = segments.get(i + 1).map_or(theme.base, |s| s.bg);
        spans.push(segment.span());
        spans.push(Span::styled(
            POINT_RIGHT,
            Style::new().fg(segment.bg).bg(next),
        ));
    }
    Line::from(spans)
}

/// Segments that point left, ending at the right edge.
fn right(theme: &Palette, segments: &[Segment]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let before = if i == 0 {
            theme.base
        } else {
            segments[i - 1].bg
        };
        spans.push(Span::styled(
            POINT_LEFT,
            Style::new().fg(segment.bg).bg(before),
        ));
        spans.push(segment.span());
    }
    Line::from(spans)
}

pub fn top(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.palette();
    let row = Rect { height: 1, ..area };
    let mut marks = vec![
        Segment::new("{lazymon}", theme.base, theme.iris).bold(),
        Segment::new(app.host.clone(), theme.text, theme.overlay),
    ];
    if let Some(seconds) = app.uptime {
        marks.push(Segment::new(
            format!("up {}", uptime(seconds)),
            theme.subtle,
            theme.highlight_med,
        ));
    }
    let mark = left(theme, &marks);
    let mut states = Vec::new();
    let hidden: Vec<String> = Pane::ALL
        .into_iter()
        .filter(|pane| !app.shown.has(*pane))
        .map(|pane| format!("{} {}", pane.number(), pane.name()))
        .collect();
    if !hidden.is_empty() {
        let text = format!("hidden {}", hidden.join(" "));
        states.push(Segment::new(text, theme.subtle, theme.overlay));
    }
    if let Some([one, five, fifteen]) = app.load {
        states.push(Segment::new(
            format!("load {one:.2} {five:.2} {fifteen:.2}"),
            theme.subtle,
            theme.highlight_med,
        ));
    }
    states.push(Segment::new(format!("{}ms", TICK.as_millis()), theme.base, theme.foam).bold());
    let status = right(theme, &states);
    let status_width = u16::try_from(status.width()).unwrap_or(u16::MAX);
    frame.render_widget(mark, row);
    if status_width + 20 <= row.width {
        let at = Rect {
            x: row.x + row.width - status_width,
            width: status_width,
            ..row
        };
        frame.render_widget(status, at);
    }
}

/// Seconds as days, hours and minutes, such as `1d 2h 3m`.
fn uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = seconds % 86_400 / 3_600;
    let minutes = seconds % 3_600 / 60;
    format!("{days}d {hours}h {minutes}m")
}

pub fn keys(frame: &mut Frame, area: Rect, app: &App) {
    let theme = app.palette();
    if area.height == 0 {
        return;
    }
    let row = Rect {
        y: area.y + area.height - 1,
        height: 1,
        ..area
    };
    let key = Style::new().fg(theme.gold).add_modifier(Modifier::BOLD);
    let label = Style::new().fg(theme.muted);
    let hint = |spans: &mut Vec<Span<'static>>, k: &'static str, l: &str| {
        spans.push(Span::styled(k, key));
        spans.push(Span::styled(format!(" {l}  "), label));
    };
    let mut spans = vec![Span::raw(" ")];
    match &app.mode {
        Mode::Filter => {
            spans.push(Span::styled("/", key));
            spans.push(Span::styled(
                app.view.filter.clone(),
                Style::new().fg(theme.text),
            ));
            spans.push(Span::styled("▏  ", Style::new().fg(theme.gold)));
            hint(&mut spans, "⏎", "keep");
            hint(&mut spans, "esc", "clear");
        }
        Mode::Confirm { pid, name, .. } => {
            spans.push(Span::styled(
                format!("kill {pid} {name}?  "),
                Style::new().fg(theme.love).add_modifier(Modifier::BOLD),
            ));
            hint(&mut spans, "y", "yes");
            hint(&mut spans, "any key", "no");
        }
        Mode::Browse | Mode::Help(_) => {
            let zoom = if app.zoom { " zoom" } else { "" };
            let place = format!("{} {}{zoom}", app.focus.number(), app.focus.name());
            spans = left(theme, &[Segment::new(place, theme.base, theme.gold).bold()]).spans;
            spans.push(Span::raw(" "));
            if let Some(notice) = &app.notice {
                let notice = format!("{notice}  ");
                spans.push(Span::styled(notice, Style::new().fg(theme.text)));
            }
            let width = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
            let mut last = Vec::new();
            for (k, l) in ALWAYS {
                hint(&mut last, k, l);
            }
            // The two blank cells after the last hint need no room.
            let room = usize::from(row.width) + 2;
            for (k, l) in KEYS
                .iter()
                .filter(|key| key.scope.covers(app.focus))
                .filter_map(|key| key.hint)
            {
                let mut next = Vec::new();
                hint(&mut next, k, l);
                if width(&spans) + width(&next) + width(&last) > room {
                    break;
                }
                spans.append(&mut next);
            }
            spans.append(&mut last);
        }
    }
    frame.render_widget(Line::from(spans), row);
}
