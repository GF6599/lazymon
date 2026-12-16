//! The one list of keys. The bottom row shows the short form of some, and `?` shows them all.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::widgets::{Clear, Widget};

use crate::theme;
use crate::ui::widgets::panel;

/// The width of the key column of the list.
const KEY_WIDTH: u16 = 18;

/// One key or group of keys.
#[derive(Debug)]
pub struct Key {
    /// The keys as the `?` list names them.
    pub keys: &'static str,
    /// What they do, as the `?` list says it.
    pub action: &'static str,
    /// The glyph and the word on the bottom row, for the keys that earn a place there.
    pub hint: Option<(&'static str, &'static str)>,
}

pub const KEYS: &[Key] = &[
    Key {
        keys: "q, Ctrl-C",
        action: "Quit",
        hint: Some(("q", "quit")),
    },
    Key {
        keys: "j, k",
        action: "Move the selection a row. The arrow keys work too",
        hint: Some(("j k", "move")),
    },
    Key {
        keys: "h, l",
        action: "Shut or open the selected group. h on a shut one goes to its parent",
        hint: Some(("h l", "fold")),
    },
    Key {
        keys: "gg, G",
        action: "Go to the first or the last row",
        hint: None,
    },
    Key {
        keys: "Ctrl-d, Ctrl-u",
        action: "Move half a page down or up. Ctrl-f and Ctrl-b move a page",
        hint: None,
    },
    Key {
        keys: "/",
        action: "Type a filter. Enter keeps it, Esc clears it",
        hint: Some(("/", "filter")),
    },
    Key {
        keys: "Esc",
        action: "Clear the filter",
        hint: None,
    },
    Key {
        keys: "s",
        action: "Sort by the next column: cpu, gpu, mem, pid, name",
        hint: Some(("s", "sort")),
    },
    Key {
        keys: "t",
        action: "Go to the next layout: tree, apps, list",
        hint: Some(("t", "layout")),
    },
    Key {
        keys: "Enter",
        action: "Open or shut the selected group or the line of the rest",
        hint: None,
    },
    Key {
        keys: "d",
        action: "End the selected process, after you answer y",
        hint: Some(("d", "kill")),
    },
    Key {
        keys: "1 to 5",
        action: "Show or hide the cpu, mem, net, disk or gpu panel",
        hint: Some(("1-5", "panels")),
    },
    Key {
        keys: "Mouse",
        action: "Wheel to move, click a row to select it, click a panel title to hide it",
        hint: None,
    },
    Key {
        keys: "?",
        action: "Show this list",
        hint: Some(("?", "keys")),
    },
];

/// Draws the list of every key in a framed panel in the middle of `area`.
pub fn draw(buf: &mut Buffer, area: Rect) {
    let longest = KEYS
        .iter()
        .map(|key| key.action.chars().count())
        .max()
        .unwrap_or(0);
    let width = (KEY_WIDTH + u16::try_from(longest).unwrap_or(u16::MAX) + 4).min(area.width);
    let height = (u16::try_from(KEYS.len()).unwrap_or(u16::MAX) + 2).min(area.height);
    let frame = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    Clear.render(frame, buf);
    let inner = panel(buf, frame, "keys", "any key closes", true);
    let action_width = usize::from(inner.width.saturating_sub(KEY_WIDTH));
    for (y, key) in (inner.y..inner.bottom()).zip(KEYS) {
        buf.set_stringn(
            inner.x + 1,
            y,
            key.keys,
            usize::from(KEY_WIDTH.min(inner.width)),
            Style::new().fg(theme::GOLD).add_modifier(Modifier::BOLD),
        );
        if action_width > 0 {
            buf.set_stringn(
                inner.x + KEY_WIDTH,
                y,
                key.action,
                action_width,
                Style::new().fg(theme::TEXT),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::ui::tests::row;

    #[test]
    fn the_list_names_every_key_and_its_action() {
        let area = Rect::new(0, 0, 100, 30);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area);
        let all: String = (0..30).map(|y| row(&buf, y) + "\n").collect();
        assert!(all.contains(" keys "), "{all}");
        for key in KEYS {
            assert!(all.contains(key.keys), "{} in {all}", key.keys);
            assert!(all.contains(key.action), "{} in {all}", key.action);
        }
    }

    #[test]
    fn the_list_stays_inside_a_small_screen() {
        let area = Rect::new(0, 0, 30, 6);
        let mut buf = Buffer::empty(area);
        draw(&mut buf, area);
    }
}
