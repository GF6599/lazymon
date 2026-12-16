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
pub fn split(area: Rect, shown: Shown) -> [Rect; Pane::ALL.len()] {
    let body = body(area);
    let wide = body.width >= NARROW;
    let order = if wide {
        [Pane::Mem, Pane::Net, Pane::Disk, Pane::Gpu]
    } else {
        [Pane::Mem, Pane::Gpu, Pane::Net, Pane::Disk]
    };
    let small: Vec<Pane> = order.into_iter().filter(|p| shown.has(*p)).collect();
    let per_row = if wide { small.len().max(1) } else { 2 };
    let percent = |share: u32| (u32::from(body.height) * share / 100) as u16;
    let cpu_height = if !shown.has(Pane::Cpu) {
        0
    } else if wide {
        percent(28).clamp(8, 16)
    } else {
        percent(25).clamp(12, 18)
    };
    let row_height = if wide {
        percent(15).clamp(7, 9)
    } else {
        percent(15).clamp(6, 10)
    };
    let wanted = cpu_height + row_height * small.chunks(per_row).len() as u16;
    // Four rows fit the list frame, column names and one selected process.
    let budget = body.height.saturating_sub(4).min(wanted);
    let mut y = body.y;
    let mut take = |height: u16| {
        let height = height * budget / wanted.max(1);
        let row = Rect::new(body.x, y, body.width, height);
        y += height;
        row
    };
    let mut areas = [Rect::default(); Pane::ALL.len()];
    areas[Pane::Cpu as usize] = take(cpu_height);
    for group in small.chunks(per_row) {
        let row = take(row_height);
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
            areas[*panel as usize] = Rect::new(x, row.y, w, row.height);
        }
    }
    let list = Rect::new(body.x, y, body.width, body.bottom() - y);
    areas[Pane::Proc as usize] = list;
    if !shown.has(Pane::Detail) {
        return areas;
    }
    if list.width >= SIDE {
        let width = (list.width - NARROW).min(SIDE_MOST);
        areas[Pane::Proc as usize].width -= width;
        areas[Pane::Detail as usize] = Rect::new(list.right() - width, list.y, width, list.height);
    } else if list.height >= LIST_LEAST + STRIP {
        areas[Pane::Proc as usize].height -= STRIP;
        areas[Pane::Detail as usize] = Rect::new(list.x, list.bottom() - STRIP, list.width, STRIP);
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
        assert_eq!(areas[Pane::Cpu as usize].y, 1);
        let row = [
            areas[Pane::Mem as usize],
            areas[Pane::Net as usize],
            areas[Pane::Disk as usize],
            areas[Pane::Gpu as usize],
        ];
        assert!(
            row.iter()
                .all(|r| r.y == areas[Pane::Cpu as usize].bottom() && !r.is_empty())
        );
        assert_eq!(areas[Pane::Gpu as usize].right(), 200);
        assert_eq!(
            areas[Pane::Proc as usize].y,
            areas[Pane::Mem as usize].bottom()
        );
        assert_eq!(areas[Pane::Proc as usize].bottom(), 49);
    }

    #[test]
    fn a_narrow_screen_puts_them_two_by_two() {
        let areas = split(Rect::new(0, 0, 60, 60), Shown::default());
        assert_eq!(areas[Pane::Mem as usize].y, areas[Pane::Gpu as usize].y);
        assert_eq!(areas[Pane::Net as usize].y, areas[Pane::Disk as usize].y);
        assert_eq!(
            areas[Pane::Net as usize].y,
            areas[Pane::Mem as usize].bottom()
        );
        assert_eq!(areas[Pane::Gpu as usize].right(), 60);
        assert_eq!(
            areas[Pane::Proc as usize].y,
            areas[Pane::Net as usize].bottom()
        );
    }

    #[test]
    fn the_shown_small_panels_share_the_row() {
        let areas = split(Rect::new(0, 0, 200, 50), only(&[Pane::Mem, Pane::Disk]));
        assert!(
            areas[Pane::Cpu as usize].is_empty()
                && areas[Pane::Net as usize].is_empty()
                && areas[Pane::Gpu as usize].is_empty()
        );
        assert_eq!(areas[Pane::Mem as usize].y, 1);
        assert_eq!(areas[Pane::Mem as usize].width, 100);
        assert_eq!(areas[Pane::Disk as usize].right(), 200);
    }

    #[test]
    fn proc_takes_the_rows_of_the_hidden_panels() {
        let all = split(Rect::new(0, 0, 200, 50), Shown::default());
        let none = split(Rect::new(0, 0, 200, 50), only(&[]));
        assert!(none[Pane::Proc as usize].height > all[Pane::Proc as usize].height);
        assert_eq!(
            (
                none[Pane::Proc as usize].y,
                none[Pane::Proc as usize].bottom()
            ),
            (1, 49)
        );
    }

    #[test]
    fn a_wide_screen_gives_the_small_panels_seven_rows_and_proc_the_rest() {
        let areas = split(Rect::new(0, 0, 164, 46), Shown::default());
        assert_eq!(areas[Pane::Mem as usize].height, 7);
        assert_eq!(
            areas[Pane::Proc as usize].y,
            areas[Pane::Mem as usize].bottom()
        );
        assert_eq!(areas[Pane::Proc as usize].bottom(), 45);
    }

    #[test]
    fn a_wide_screen_puts_the_detail_right_of_the_list() {
        let areas = split(Rect::new(0, 0, 164, 46), Shown::default());
        assert_eq!(areas[Pane::Proc as usize].width, 100);
        assert_eq!(
            areas[Pane::Detail as usize],
            Rect::new(
                100,
                areas[Pane::Proc as usize].y,
                64,
                areas[Pane::Proc as usize].height
            )
        );
        let wider = split(Rect::new(0, 0, 250, 46), Shown::default());
        assert_eq!(wider[Pane::Detail as usize].width, 72);
        assert_eq!(wider[Pane::Proc as usize].width, 178);
    }

    #[test]
    fn a_narrow_screen_puts_the_detail_under_a_list_of_ten_rows_or_more() {
        let areas = split(Rect::new(0, 0, 80, 46), Shown::default());
        assert_eq!(areas[Pane::Detail as usize].height, 9);
        assert_eq!(
            areas[Pane::Detail as usize].y,
            areas[Pane::Proc as usize].bottom()
        );
        assert_eq!(areas[Pane::Detail as usize].width, 80);
        assert!(areas[Pane::Proc as usize].height >= 10);
        assert!(split(Rect::new(0, 0, 80, 24), Shown::default())[Pane::Detail as usize].is_empty());
    }

    #[test]
    fn proc_takes_the_room_of_a_hidden_detail_pane() {
        for (width, height) in [(164, 46), (80, 46)] {
            let mut shown = Shown::default();
            shown.hide(Pane::Detail);
            let areas = split(Rect::new(0, 0, width, height), shown);
            assert!(areas[Pane::Detail as usize].is_empty());
            assert_eq!(
                (
                    areas[Pane::Proc as usize].width,
                    areas[Pane::Proc as usize].bottom()
                ),
                (width, height - 1)
            );
        }
    }

    #[test]
    fn a_narrow_screen_gives_a_lone_small_panel_the_whole_row() {
        let areas = split(Rect::new(0, 0, 60, 60), only(&[Pane::Cpu, Pane::Net]));
        assert_eq!(areas[Pane::Net as usize].x, 0);
        assert_eq!(areas[Pane::Net as usize].width, 60);
        assert_eq!(
            areas[Pane::Net as usize].y,
            areas[Pane::Cpu as usize].bottom()
        );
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
                for r in a {
                    assert!(inside(screen, r), "{r:?} outside {screen:?}");
                }
                assert!(
                    a[Pane::Proc as usize]
                        .intersection(a[Pane::Detail as usize])
                        .is_empty()
                );
            }
        }
    }
}
