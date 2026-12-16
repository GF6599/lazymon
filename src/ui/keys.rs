//! The one list of keys. The bottom row shows the short form of some, and `?` shows them all.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Clear, Widget};

use crate::app::Pane;
use crate::theme::Palette;
use crate::ui::widgets::panel;

/// The width of the key column of the list.
const KEY_WIDTH: u16 = 18;

/// The panes that a key acts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The list of processes, and the detail pane that follows its selection.
    List,
    /// The panes with a graph of the whole machine.
    Graph,
    Any,
}

impl Scope {
    const ALL: [Self; 3] = [Self::List, Self::Graph, Self::Any];

    pub fn covers(self, pane: Pane) -> bool {
        match self {
            Self::List => pane.lists(),
            Self::Graph => !pane.lists(),
            Self::Any => true,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::List => "in proc and detail",
            Self::Graph => "in the graphs",
            Self::Any => "in every pane",
        }
    }
}

/// One key or group of keys.
#[derive(Debug)]
pub struct Key {
    pub scope: Scope,
    /// The keys as the `?` list names them.
    pub keys: &'static str,
    /// What they do, as the `?` list says it.
    pub action: &'static str,
    /// The glyph and the word on the bottom row, for the keys that earn a place there.
    pub hint: Option<(&'static str, &'static str)>,
}

/// The hints that the bottom row ends with at any width.
pub const ALWAYS: [(&str, &str); 2] = [("?", "keys"), ("q", "quit")];

/// The keys of each scope, in the order of the hints on the bottom row.
pub const KEYS: &[Key] = &[
    Key {
        scope: Scope::List,
        keys: "j, k",
        action: "Move the selection a row. The arrow keys work too",
        hint: Some(("j k", "move")),
    },
    Key {
        scope: Scope::List,
        keys: "h, l",
        action: "Shut or open the group. h on a shut one goes to its parent",
        hint: Some(("h l", "fold")),
    },
    Key {
        scope: Scope::List,
        keys: "Enter",
        action: "Open or shut the group, or the line of the rest",
        hint: None,
    },
    Key {
        scope: Scope::List,
        keys: "gg, G",
        action: "Go to the first or the last row",
        hint: None,
    },
    Key {
        scope: Scope::List,
        keys: "Ctrl-d, Ctrl-u",
        action: "Move half a page. Ctrl-f and Ctrl-b move a page",
        hint: None,
    },
    Key {
        scope: Scope::List,
        keys: "d",
        action: "End the selected process, after you answer y",
        hint: Some(("d", "kill")),
    },
    Key {
        scope: Scope::Graph,
        keys: "h, l",
        action: "Read the graph back in time, or forward to now",
        hint: Some(("h l", "time")),
    },
    Key {
        scope: Scope::Graph,
        keys: "b, w",
        action: "The same in steps of 10 seconds",
        hint: None,
    },
    Key {
        scope: Scope::Any,
        keys: "1 to 7",
        action: "Go to a pane by its number, and show it if it is hidden",
        hint: Some(("1-7", "pane")),
    },
    Key {
        scope: Scope::Any,
        keys: "Ctrl-w h j k l",
        action: "Go to the pane on that side",
        hint: Some(("^w hjkl", "go")),
    },
    Key {
        scope: Scope::Any,
        keys: "Tab, Shift-Tab",
        action: "Go to the next or the previous pane",
        hint: None,
    },
    Key {
        scope: Scope::Any,
        keys: "z",
        action: "Give the pane the whole screen, or give it back",
        hint: Some(("z", "zoom")),
    },
    Key {
        scope: Scope::Any,
        keys: "x",
        action: "Hide the pane",
        hint: Some(("x", "hide")),
    },
    Key {
        scope: Scope::Any,
        keys: "/",
        action: "Type a filter. Enter keeps it, Esc clears it",
        hint: Some(("/", "filter")),
    },
    Key {
        scope: Scope::Any,
        keys: "s",
        action: "Sort by the next column: cpu, gpu, mem, pid, name",
        hint: Some(("s", "sort")),
    },
    Key {
        scope: Scope::Any,
        keys: "t",
        action: "Go to the next layout: tree, apps, list",
        hint: Some(("t", "layout")),
    },
    Key {
        scope: Scope::Any,
        keys: "T",
        action: "Go to the next theme, and keep it for the next start",
        hint: Some(("T", "theme")),
    },
    Key {
        scope: Scope::Any,
        keys: "Esc",
        action: "End the zoom, then go back to proc, then clear the filter",
        hint: None,
    },
    Key {
        scope: Scope::Any,
        keys: "Mouse",
        action: "Wheel to move, click to go to a pane or to select a row",
        hint: None,
    },
    Key {
        scope: Scope::Any,
        keys: "?",
        action: "Show this list",
        hint: None,
    },
    Key {
        scope: Scope::Any,
        keys: "q, Ctrl-C",
        action: "Quit",
        hint: None,
    },
];

/// Draws the list of every key in a framed panel in the middle of `area`, each scope under its
/// heading.
pub fn draw(buf: &mut Buffer, theme: &Palette, area: Rect, page: &mut usize) {
    let mut lines: Vec<(&str, &str)> = Vec::new();
    for scope in Scope::ALL {
        if !lines.is_empty() {
            lines.push(("", ""));
        }
        lines.push((scope.heading(), ""));
        let keys = KEYS.iter().filter(|key| key.scope == scope);
        lines.extend(keys.map(|key| (key.keys, key.action)));
    }
    let longest = KEYS
        .iter()
        .map(|key| key.action.chars().count())
        .max()
        .unwrap_or(0);
    let width = (KEY_WIDTH + u16::try_from(longest).unwrap_or(u16::MAX) + 4).min(area.width);
    let height = (u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2).min(area.height);
    let frame = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    Clear.render(frame, buf);
    let page_size = usize::from(height.saturating_sub(2)).max(1);
    let last_page = lines.len().saturating_sub(1) / page_size;
    *page = (*page).min(last_page);
    let note = if last_page > 0 {
        "PgUp/PgDn · Esc closes"
    } else {
        "Esc closes"
    };
    let inner = panel(buf, theme, frame, "keys", note, true);
    let action_width = usize::from(inner.width.saturating_sub(KEY_WIDTH));
    for (y, (keys, action)) in
        (inner.y..inner.bottom()).zip(lines.into_iter().skip(*page * page_size))
    {
        let colour = if action.is_empty() {
            theme.subtle
        } else {
            theme.gold
        };
        buf.set_stringn(
            inner.x + 1,
            y,
            keys,
            usize::from(inner.width - 1),
            Style::new().fg(colour).add_modifier(Modifier::BOLD),
        );
        if action_width > 0 {
            buf.set_stringn(
                inner.x + KEY_WIDTH,
                y,
                action,
                action_width,
                Style::new().fg(theme.text),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::theme::ROSE_PINE;
    use crate::ui::tests::row;

    #[test]
    fn the_list_names_every_key_and_its_action() {
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, &ROSE_PINE, area, &mut 0);
        let all: String = (0..30).map(|y| row(&buf, y) + "\n").collect();
        assert!(all.contains(" keys "), "{all}");
        for key in KEYS {
            assert!(all.contains(key.keys), "{} in {all}", key.keys);
            assert!(all.contains(key.action), "{} in {all}", key.action);
        }
    }

    #[test]
    fn the_list_fits_every_small_screen() {
        for (width, height) in [(1, 1), (30, 2), (30, 6)] {
            let area = Rect::new(0, 0, width, height);
            draw(&mut Buffer::empty(area), &ROSE_PINE, area, &mut 9);
        }
    }
}
