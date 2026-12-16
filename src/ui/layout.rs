//! Splits the screen into the panel grid: cpu on top, the small panels, then proc. A hidden
//! panel gives its rows to proc.

use ratatui::layout::Rect;

use crate::app::{Panel, Shown};
use crate::ui::cpu::NARROW;

/// Where each panel goes. A hidden panel, or one that gets no room, has an empty area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Areas {
    pub cpu: Rect,
    pub mem: Rect,
    pub net: Rect,
    pub disk: Rect,
    pub gpu: Rect,
    pub proc: Rect,
}

impl Areas {
    fn set(&mut self, panel: Panel, area: Rect) {
        *match panel {
            Panel::Cpu => &mut self.cpu,
            Panel::Mem => &mut self.mem,
            Panel::Net => &mut self.net,
            Panel::Disk => &mut self.disk,
            Panel::Gpu => &mut self.gpu,
        } = area;
    }
}

/// Lays out the screen between the chrome row and the key row. A wide screen puts the shown
/// small panels side by side in one row. A narrow one puts them two to a row, in the order
/// mem, gpu, net, disk.
pub fn split(area: Rect, shown: Shown) -> Areas {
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
    let mut areas = Areas::default();
    let wide = body.width >= NARROW;
    if shown.has(Panel::Cpu) {
        areas.cpu = if wide {
            take(28, 8, 16)
        } else {
            take(25, 12, 18)
        };
    }
    let order = if wide {
        [Panel::Mem, Panel::Net, Panel::Disk, Panel::Gpu]
    } else {
        [Panel::Mem, Panel::Gpu, Panel::Net, Panel::Disk]
    };
    let small: Vec<Panel> = order.into_iter().filter(|p| shown.has(*p)).collect();
    let per_row = if wide { small.len().max(1) } else { 2 };
    for group in small.chunks(per_row) {
        let row = if wide {
            take(22, 7, 12)
        } else {
            take(15, 6, 10)
        };
        let count = u16::try_from(group.len()).unwrap_or(1);
        let width = row.width / count;
        for (n, panel) in (0..).zip(group) {
            let x = row.x + n * width;
            // The last panel of a row takes the cells that the division leaves.
            let w = if n + 1 == count {
                row.right() - x
            } else {
                width
            };
            areas.set(*panel, Rect::new(x, row.y, w, row.height));
        }
    }
    areas.proc = take(100, 0, u16::MAX);
    areas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.is_empty() || outer.intersection(inner) == inner
    }

    fn only(panels: &[Panel]) -> Shown {
        let mut shown = Shown::default();
        for panel in Panel::ALL {
            if !panels.contains(&panel) {
                shown.toggle(panel);
            }
        }
        shown
    }

    #[test]
    fn a_wide_screen_puts_the_four_small_panels_in_one_row() {
        let areas = split(Rect::new(0, 0, 200, 50), Shown::default());
        assert_eq!(areas.cpu.y, 1);
        let row = [areas.mem, areas.net, areas.disk, areas.gpu];
        assert!(
            row.iter()
                .all(|r| r.y == areas.cpu.bottom() && !r.is_empty())
        );
        assert_eq!(areas.gpu.right(), 200);
        assert_eq!(areas.proc.y, areas.mem.bottom());
        assert_eq!(areas.proc.bottom(), 49);
    }

    #[test]
    fn a_narrow_screen_puts_them_two_by_two() {
        let areas = split(Rect::new(0, 0, 60, 60), Shown::default());
        assert_eq!(areas.mem.y, areas.gpu.y);
        assert_eq!(areas.net.y, areas.disk.y);
        assert_eq!(areas.net.y, areas.mem.bottom());
        assert_eq!(areas.gpu.right(), 60);
        assert_eq!(areas.proc.y, areas.net.bottom());
    }

    #[test]
    fn the_shown_small_panels_share_the_row() {
        let areas = split(Rect::new(0, 0, 200, 50), only(&[Panel::Mem, Panel::Disk]));
        assert!(areas.cpu.is_empty() && areas.net.is_empty() && areas.gpu.is_empty());
        assert_eq!(areas.mem.y, 1);
        assert_eq!(areas.mem.width, 100);
        assert_eq!(areas.disk.right(), 200);
    }

    #[test]
    fn proc_takes_the_rows_of_the_hidden_panels() {
        let all = split(Rect::new(0, 0, 200, 50), Shown::default());
        let none = split(Rect::new(0, 0, 200, 50), only(&[]));
        assert!(none.proc.height > all.proc.height);
        assert_eq!(none.proc, Rect::new(0, 1, 200, 48));
    }

    #[test]
    fn a_narrow_screen_gives_a_lone_small_panel_the_whole_row() {
        let areas = split(Rect::new(0, 0, 60, 60), only(&[Panel::Cpu, Panel::Net]));
        assert_eq!(areas.net.x, 0);
        assert_eq!(areas.net.width, 60);
        assert_eq!(areas.net.y, areas.cpu.bottom());
    }

    #[test]
    fn every_area_stays_on_the_screen_with_any_panels() {
        for mask in 0..32_u8 {
            let panels: Vec<Panel> = Panel::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, p)| p)
                .collect();
            for (width, height) in [(1, 1), (20, 5), (60, 24), (99, 30), (100, 30), (240, 70)] {
                let screen = Rect::new(0, 0, width, height);
                let a = split(screen, only(&panels));
                for r in [a.cpu, a.mem, a.net, a.disk, a.gpu, a.proc] {
                    assert!(inside(screen, r), "{r:?} outside {screen:?}");
                }
            }
        }
    }
}
