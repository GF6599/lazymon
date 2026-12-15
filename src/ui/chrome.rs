//! The powerline bar on the top row and the key list on the bottom row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::app::{App, TICK};
use crate::theme;

/// The powerline separators. Ghostty and other modern terminals draw them without a Nerd Font.
const POINT_RIGHT: &str = "\u{e0b0}";
const POINT_LEFT: &str = "\u{e0b2}";

/// The keys that work now, in the order the footer lists them.
const KEYS: &[(&str, &str)] = &[("q", "quit"), ("↑↓", "move")];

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
fn left(segments: &[Segment]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let next = segments.get(i + 1).map_or(theme::BASE, |s| s.bg);
        spans.push(segment.span());
        spans.push(Span::styled(
            POINT_RIGHT,
            Style::new().fg(segment.bg).bg(next),
        ));
    }
    Line::from(spans)
}

/// Segments that point left, ending at the right edge.
fn right(segments: &[Segment]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let before = if i == 0 {
            theme::BASE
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
    let row = Rect { height: 1, ..area };
    let mut marks = vec![
        Segment::new("{lazytop}", theme::BASE, theme::IRIS).bold(),
        Segment::new(app.host.clone(), theme::TEXT, theme::OVERLAY),
    ];
    if let Some(seconds) = app.uptime {
        marks.push(Segment::new(
            format!("up {}", uptime(seconds)),
            theme::SUBTLE,
            theme::HL_MED,
        ));
    }
    let mark = left(&marks);
    let mut states = Vec::new();
    if let Some([one, five, fifteen]) = app.load {
        states.push(Segment::new(
            format!("load {one:.2} {five:.2} {fifteen:.2}"),
            theme::SUBTLE,
            theme::HL_MED,
        ));
    }
    states.push(Segment::new(format!("{}ms", TICK.as_millis()), theme::BASE, theme::FOAM).bold());
    let status = right(&states);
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

pub fn keys(frame: &mut Frame, area: Rect) {
    if area.height == 0 {
        return;
    }
    let row = Rect {
        x: area.x + 1,
        y: area.y + area.height - 1,
        width: area.width.saturating_sub(1),
        height: 1,
    };
    let mut spans = Vec::new();
    for (key, label) in KEYS {
        spans.push(Span::styled(
            *key,
            Style::new().fg(theme::GOLD).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {label}  "),
            Style::new().fg(theme::MUTED),
        ));
    }
    frame.render_widget(Line::from(spans), row);
}
