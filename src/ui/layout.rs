//! Splits the screen into the panel grid: cpu on top, the small panels, then proc with the detail
//! pane. A hidden panel gives its rows to proc.

use ratatui::layout::Rect;

use crate::app::{Pane, Shown};
use crate::ui::cpu::NARROW;

/// The least width of the list beside which the detail pane goes to the right.
const SIDE: u16 = NARROW + 50;
/// The most width of a detail pane on the right.
const SIDE_MOST: u16 = 72;
/// The height of a detail pane under the list.
const STRIP: u16 = 9;
/// The rows that the list keeps above a detail pane.
const LIST_LEAST: u16 = 10;

/// Where each panel goes. A hidden panel, or one that gets no room, has an empty area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Areas {
    pub cpu: Rect,
    pub mem: Rect,
    pub net: Rect,
    pub disk: Rect,
    pub gpu: Rect,
    pub proc: Rect,
    /// The detail pane: right of the list on a wide screen, under it on a narrow one.
    pub detail: Rect,
}

impl Areas {
    fn set(&mut self, pane: Pane, area: Rect) {
        *match pane {
            Pane::Cpu => &mut self.cpu,
            Pane::Mem => &mut self.mem,
            Pane::Net => &mut self.net,
            Pane::Disk => &mut self.disk,
            Pane::Gpu => &mut self.gpu,
            Pane::Proc => &mut self.proc,
            Pane::Detail => &mut self.detail,
        } = area;
    }

    /// The areas in the order of [`Pane::ALL`].
    pub fn list(self) -> [Rect; Pane::ALL.len()] {
        [
            self.cpu,
            self.mem,
            self.net,
            self.disk,
            self.gpu,
            self.proc,
            self.detail,
        ]
    }
}

/// The rows between the chrome row and the key row.
pub fn body(area: Rect) -> Rect {
    Rect::new(
        area.x,
        area.y + 1,
        area.width,
        area.height.saturating_sub(2),
    )
}

/// Lays out the screen between the chrome row and the key row. A wide screen puts the shown
/// small panels side by side in one row. A narrow one puts them two to a row, in the order
/// mem, gpu, net, disk.
pub fn split(area: Rect, shown: Shown) -> Areas {
    let body = body(area);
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
    if shown.has(Pane::Cpu) {
        areas.cpu = if wide {
            take(28, 8, 16)
        } else {
            take(25, 12, 18)
        };
    }
    let order = if wide {
        [Pane::Mem, Pane::Net, Pane::Disk, Pane::Gpu]
    } else {
        [Pane::Mem, Pane::Gpu, Pane::Net, Pane::Disk]
    };
    let small: Vec<Pane> = order.into_iter().filter(|p| shown.has(*p)).collect();
    let per_row = if wide { small.len().max(1) } else { 2 };
    for group in small.chunks(per_row) {
        let row = if wide {
            take(15, 7, 9)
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
    let list = take(100, 0, u16::MAX);
    areas.proc = list;
    if !shown.has(Pane::Detail) {
        return areas;
    }
    if list.width >= SIDE {
        let width = (list.width - NARROW).min(SIDE_MOST);
        areas.proc.width -= width;
        areas.detail = Rect::new(list.right() - width, list.y, width, list.height);
    } else if list.height >= LIST_LEAST + STRIP {
        areas.proc.height -= STRIP;
        areas.detail = Rect::new(list.x, list.bottom() - STRIP, list.width, STRIP);
    }
    areas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.is_empty() || outer.intersection(inner) == inner
    }

    fn only(panels: &[Pane]) -> Shown {
        let mut shown = Shown::default();
        for panel in Pane::ALL {
            if !panels.contains(&panel) {
                shown.hide(panel);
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
        let areas = split(Rect::new(0, 0, 200, 50), only(&[Pane::Mem, Pane::Disk]));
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
        assert_eq!((none.proc.y, none.proc.bottom()), (1, 49));
    }

    #[test]
    fn a_wide_screen_gives_the_small_panels_seven_rows_and_proc_the_rest() {
        let areas = split(Rect::new(0, 0, 164, 46), Shown::default());
        assert_eq!(areas.mem.height, 7);
        assert_eq!(areas.proc.y, areas.mem.bottom());
        assert_eq!(areas.proc.bottom(), 45);
    }

    #[test]
    fn a_wide_screen_puts_the_detail_right_of_the_list() {
        let areas = split(Rect::new(0, 0, 164, 46), Shown::default());
        assert_eq!(areas.proc.width, 100);
        assert_eq!(
            areas.detail,
            Rect::new(100, areas.proc.y, 64, areas.proc.height)
        );
        let wider = split(Rect::new(0, 0, 250, 46), Shown::default());
        assert_eq!(wider.detail.width, 72);
        assert_eq!(wider.proc.width, 178);
    }

    #[test]
    fn a_narrow_screen_puts_the_detail_under_a_list_of_ten_rows_or_more() {
        let areas = split(Rect::new(0, 0, 80, 46), Shown::default());
        assert_eq!(areas.detail.height, 9);
        assert_eq!(areas.detail.y, areas.proc.bottom());
        assert_eq!(areas.detail.width, 80);
        assert!(areas.proc.height >= 10);
        assert!(
            split(Rect::new(0, 0, 80, 24), Shown::default())
                .detail
                .is_empty()
        );
    }

    #[test]
    fn proc_takes_the_room_of_a_hidden_detail_pane() {
        for (width, height) in [(164, 46), (80, 46)] {
            let mut shown = Shown::default();
            shown.hide(Pane::Detail);
            let areas = split(Rect::new(0, 0, width, height), shown);
            assert!(areas.detail.is_empty());
            assert_eq!((areas.proc.width, areas.proc.bottom()), (width, height - 1));
        }
    }

    #[test]
    fn a_narrow_screen_gives_a_lone_small_panel_the_whole_row() {
        let areas = split(Rect::new(0, 0, 60, 60), only(&[Pane::Cpu, Pane::Net]));
        assert_eq!(areas.net.x, 0);
        assert_eq!(areas.net.width, 60);
        assert_eq!(areas.net.y, areas.cpu.bottom());
    }

    #[test]
    fn every_area_stays_on_the_screen_with_any_panels() {
        for mask in 0..128_u8 {
            let panels: Vec<Pane> = Pane::ALL
                .into_iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, p)| p)
                .collect();
            for (width, height) in [(1, 1), (20, 5), (60, 24), (99, 30), (100, 30), (240, 70)] {
                let screen = Rect::new(0, 0, width, height);
                let a = split(screen, only(&panels));
                for r in [a.cpu, a.mem, a.net, a.disk, a.gpu, a.proc, a.detail] {
                    assert!(inside(screen, r), "{r:?} outside {screen:?}");
                }
                assert!(a.proc.intersection(a.detail).is_empty());
            }
        }
    }
}
