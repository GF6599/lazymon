//! Splits the screen into the panel grid: cpu on top, the four small panels, then proc.

use ratatui::layout::Rect;

use crate::ui::cpu::NARROW;

/// Where each panel goes. A panel that gets no room has an empty area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Areas {
    pub cpu: Rect,
    pub mem: Rect,
    pub net: Rect,
    pub disk: Rect,
    pub gpu: Rect,
    pub proc: Rect,
}

/// Lays out the screen between the chrome row and the key row. A wide screen puts the four
/// small panels in one row. A narrow one puts them two by two, mem beside gpu over net beside
/// disk.
pub fn split(area: Rect) -> Areas {
    let body = Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    );
    let mut y = body.y;
    let mut take = |share: u16, least: u16, most: u16| {
        let wanted = (body.height * share / 100).clamp(least, most);
        let height = wanted.min(body.bottom().saturating_sub(y));
        let row = Rect::new(body.x, y, body.width, height);
        y += height;
        row
    };
    let half = body.width / 2;
    let left = |row: Rect| Rect { width: half, ..row };
    let right = |row: Rect| Rect::new(row.x + half, row.y, row.width - half, row.height);
    if body.width >= NARROW {
        let cpu = take(28, 8, 16);
        let row = take(22, 7, 12);
        let proc = take(100, 0, u16::MAX);
        let quarter = body.width / 4;
        let column = |n: u16| Rect::new(row.x + n * quarter, row.y, quarter, row.height);
        Areas {
            cpu,
            mem: column(0),
            net: column(1),
            disk: column(2),
            gpu: Rect::new(
                row.x + 3 * quarter,
                row.y,
                row.width - 3 * quarter,
                row.height,
            ),
            proc,
        }
    } else {
        let cpu = take(25, 12, 18);
        let upper = take(15, 6, 10);
        let lower = take(15, 6, 10);
        let proc = take(100, 0, u16::MAX);
        Areas {
            cpu,
            mem: left(upper),
            gpu: right(upper),
            net: left(lower),
            disk: right(lower),
            proc,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.is_empty() || outer.intersection(inner) == inner
    }

    #[test]
    fn a_wide_screen_puts_the_four_small_panels_in_one_row() {
        let areas = split(Rect::new(0, 0, 200, 50));
        assert_eq!(areas.cpu.y, 1);
        let row = [areas.mem, areas.net, areas.disk, areas.gpu];
        assert!(row.iter().all(|r| r.y == areas.cpu.bottom()));
        assert_eq!(areas.gpu.right(), 200);
        assert_eq!(areas.proc.y, areas.mem.bottom());
        assert_eq!(areas.proc.bottom(), 49);
    }

    #[test]
    fn a_narrow_screen_puts_them_two_by_two() {
        let areas = split(Rect::new(0, 0, 60, 60));
        assert_eq!(areas.mem.y, areas.gpu.y);
        assert_eq!(areas.net.y, areas.disk.y);
        assert_eq!(areas.net.y, areas.mem.bottom());
        assert_eq!(areas.gpu.right(), 60);
        assert_eq!(areas.proc.y, areas.net.bottom());
    }

    #[test]
    fn every_area_stays_on_the_screen() {
        for (width, height) in [(1, 1), (20, 5), (60, 24), (99, 30), (100, 30), (240, 70)] {
            let screen = Rect::new(0, 0, width, height);
            let a = split(screen);
            for r in [a.cpu, a.mem, a.net, a.disk, a.gpu, a.proc] {
                assert!(inside(screen, r), "{r:?} outside {screen:?}");
            }
        }
    }
}
