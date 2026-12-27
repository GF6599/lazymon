//! The state of the monitor. Keys change it, and the interface reads it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use crate::sample::{Detail, HISTORY, History, Process, Reading, Sample};
use crate::theme::{self, Background, Palette, ROSE_PINE};
use crate::tree::{self, Key, Load, Row, View};

/// How often the monitor takes a sample and redraws.
pub const TICK: Duration = Duration::from_millis(500);
/// The time of the sample after the one due at `due`, read at `now`. A loop that fell behind,
/// such as after the Mac slept, starts again one tick from now instead of catching up.
pub fn next_tick(due: Instant, now: Instant) -> Instant {
    let next = due + TICK;
    if next <= now { now + TICK } else { next }
}

/// How far back the samples of each process reach.
pub const LINE_SPAN: Duration = Duration::from_secs(120);
/// How many samples each process keeps: [`LINE_SPAN`] at the tick.
pub const LINE: usize = (LINE_SPAN.as_millis() / TICK.as_millis()) as usize;

/// How many samples the rank of a row in the tree averages: 5 seconds at the tick.
const RANK: usize = 10;

/// The samples of one process. Each holds up to twice [`LINE`], so the oldest half goes in one
/// move and not one sample per tick.
#[derive(Debug, Default)]
struct Samples {
    cpu: Vec<f32>,
    memory: Vec<u64>,
    gpu: Vec<f32>,
}

/// The samples of one process or the sum of a group, oldest first.
#[derive(Debug, Default, Clone)]
pub struct Line {
    pub cpu: Vec<f32>,
    pub memory: Vec<f32>,
    pub gpu: Vec<f32>,
}

fn keep<T>(samples: &mut Vec<T>, value: T) {
    samples.push(value);
    if samples.len() >= 2 * LINE {
        samples.drain(..samples.len() - LINE);
    }
}

/// Adds the newest `values` to the end of `sum`, because a young process has fewer samples.
fn add<T: Copy>(sum: &mut [f32], values: &[T], number: fn(T) -> f32) {
    for (total, value) in sum.iter_mut().rev().zip(values.iter().rev()) {
        *total += number(*value);
    }
}

/// How many samples `h` and `l` move on a graph: one cell.
const STEP: isize = 2;
/// How many samples `b` and `w` move on a graph: 10 seconds at the tick.
const LEAP: isize = 20;

/// How far one step of the mouse wheel moves the selection.
const WHEEL: isize = 3;

/// A part of the screen that can have the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Cpu,
    Mem,
    Net,
    Disk,
    Gpu,
    Proc,
    Detail,
}

impl Pane {
    /// In the order of their keys, `1` to `7`.
    pub const ALL: [Self; 7] = [
        Self::Cpu,
        Self::Mem,
        Self::Net,
        Self::Disk,
        Self::Gpu,
        Self::Proc,
        Self::Detail,
    ];

    /// The key that goes to the pane.
    pub fn number(self) -> usize {
        self as usize + 1
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Mem => "mem",
            Self::Net => "net",
            Self::Disk => "disk",
            Self::Gpu => "gpu",
            Self::Proc => "proc",
            Self::Detail => "detail",
        }
    }

    /// Whether the keys of the process list act in the pane. The detail pane follows the
    /// selection, so they act there too.
    pub fn lists(self) -> bool {
        matches!(self, Self::Proc | Self::Detail)
    }
}

/// Which panes show. Every pane shows at start, and proc always does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown([bool; Pane::ALL.len()]);

impl Default for Shown {
    fn default() -> Self {
        Self([true; Pane::ALL.len()])
    }
}

impl Shown {
    pub fn has(self, pane: Pane) -> bool {
        self.0[pane as usize]
    }

    pub fn show(&mut self, pane: Pane) {
        self.0[pane as usize] = true;
    }

    pub fn hide(&mut self, pane: Pane) {
        self.0[pane as usize] = pane == Pane::Proc;
    }
}

/// The first key of a command of two keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prefix {
    /// `g`, before another `g`.
    Go,
    /// `Ctrl-w`, before the direction of a pane.
    Window,
}

/// Where a pane lies from the focused one.
#[derive(Debug, Clone, Copy)]
enum Direction {
    Left,
    Down,
    Up,
    Right,
}

impl Direction {
    /// How far `to` lies from `from` this way, and how many cells of their sides face each
    /// other. `None` when `to` lies another way.
    fn gap(self, from: Rect, to: Rect) -> Option<(u16, u16)> {
        let far = match self {
            Self::Left => from.x.checked_sub(to.right()),
            Self::Right => to.x.checked_sub(from.right()),
            Self::Up => from.y.checked_sub(to.bottom()),
            Self::Down => to.y.checked_sub(from.bottom()),
        }?;
        let facing = match self {
            Self::Left | Self::Right => from
                .bottom()
                .min(to.bottom())
                .saturating_sub(from.y.max(to.y)),
            Self::Up | Self::Down => from
                .right()
                .min(to.right())
                .saturating_sub(from.x.max(to.x)),
        };
        (facing > 0).then_some((far, facing))
    }
}

/// What the keys do now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Mode {
    /// Keys move the selection and change the view.
    #[default]
    Browse,
    /// Keys type the filter.
    Filter,
    /// Page of the open key list, starting at zero.
    Help(usize),
    /// `y` ends the process, any other key keeps it.
    Confirm { pid: u32, start: u64, name: String },
}

#[derive(Debug)]
pub struct App {
    pub host: String,
    /// The brand of the CPU, such as `Apple M4 Pro`.
    pub cpu_name: String,
    /// The name of the volume that the disk panel follows.
    pub disk_name: String,
    /// The model of the GPU, such as `Apple M4 Pro`.
    pub gpu_name: String,
    pub should_quit: bool,
    pub history: History,
    /// The processes of the last reading, so a change of view needs no new reading.
    processes: Vec<Process>,
    /// The last CPU samples of each running process, oldest first, by pid and start time, so a
    /// new process that takes a used pid starts a line of its own.
    lines: HashMap<(u32, u64), Samples>,
    pub view: View,
    pub theme: &'static Palette,
    pub background: Background,
    /// Whether the reader chose `theme` since the loop last saved it.
    pub save_theme: bool,
    pub shown: Shown,
    /// The pane that has the keys.
    pub focus: Pane,
    /// Where the last frame laid out each pane, in the order of [`Pane::ALL`], as if nothing was
    /// zoomed. A pane that was hidden or got no room has an empty area.
    pub areas: [Rect; Pane::ALL.len()],
    /// The screen without the top and the bottom row, which a zoomed pane takes.
    pub screen: Rect,
    /// Whether the focused pane takes the whole screen.
    pub zoom: bool,
    /// How many samples before the newest one the focused graph pane reads. `None` reads the
    /// newest one. A new sample adds one, so the pane stays on its moment.
    pub back: Option<usize>,
    /// The oldest sample on the graph of the focused pane, counted the same way.
    pub reach: usize,
    /// The processes as the view shows them.
    pub rows: Vec<Row>,
    /// The index of the selected row.
    pub selected: usize,
    /// The row the reader moved the selection to. The selection follows it when the order
    /// changes. Before the first move, and after Home, it is `None` and the top row stays
    /// selected, so the busiest process stays in view.
    followed: Option<Key>,
    /// The first row the proc panel shows. The panel keeps the selection in view.
    pub proc_offset: usize,
    pub mode: Mode,
    /// The first key of a command of two keys, until the next key.
    prefix: Option<Prefix>,
    /// The pid and start time of a process the reader confirmed to end. The loop checks that
    /// the process still runs, sends the signal and clears it.
    pub kill: Option<(u32, u64)>,
    /// The detail of a process, with the pid and the start time it was read for.
    pub detail: Option<((u32, u64), Detail)>,
    /// A message for the key row, such as the result of a kill. The next key clears it.
    pub notice: Option<String>,
    /// Seconds since boot, from the last reading.
    pub uptime: Option<u64>,
    /// The 1, 5 and 15 minute load averages, from the last reading.
    pub load: Option<[f64; 3]>,
}

impl App {
    /// The process `pid` of the last reading.
    pub fn process(&self, pid: u32) -> Option<&Process> {
        self.processes.iter().find(|p| p.pid == pid)
    }

    /// The pid and the start time of the selected row.
    pub fn selection(&self) -> Option<(u32, u64)> {
        self.rows
            .get(self.selected)
            .and_then(|row| row.process.as_ref())
            .map(|process| (process.pid, process.start))
    }

    /// The detail, when it was read for the selected row.
    pub fn selected_detail(&self) -> Option<&Detail> {
        self.detail
            .as_ref()
            .filter(|(key, _)| Some(*key) == self.selection())
            .map(|(_, detail)| detail)
    }

    /// The colours to draw with: the theme as it is on the background.
    pub fn palette(&self) -> &'static Palette {
        self.theme.on(self.background)
    }

    pub fn new(host: String) -> Self {
        Self {
            host,
            cpu_name: String::new(),
            disk_name: String::new(),
            gpu_name: String::new(),
            should_quit: false,
            history: History::new(HISTORY),
            processes: Vec::new(),
            lines: HashMap::new(),
            view: View::default(),
            theme: &ROSE_PINE,
            background: Background::default(),
            save_theme: false,
            shown: Shown::default(),
            focus: Pane::Proc,
            areas: [Rect::default(); Pane::ALL.len()],
            screen: Rect::default(),
            zoom: false,
            back: None,
            reach: 0,
            rows: Vec::new(),
            selected: 0,
            followed: None,
            proc_offset: 0,
            mode: Mode::default(),
            prefix: None,
            kill: None,
            detail: None,
            notice: None,
            uptime: None,
            load: None,
        }
    }

    pub fn apply(&mut self, reading: Reading) {
        self.history.push(reading.sample);
        let oldest = self.history.iter().len() - 1;
        self.back = self.back.map(|back| (back + 1).min(oldest));
        self.processes = reading.processes;
        let mut lines = HashMap::with_capacity(self.processes.len());
        for p in &self.processes {
            let key = (p.pid, p.start);
            let mut samples = self.lines.remove(&key).unwrap_or_default();
            keep(&mut samples.cpu, p.cpu);
            keep(&mut samples.memory, p.memory);
            keep(&mut samples.gpu, p.gpu.unwrap_or(0.0));
            lines.insert(key, samples);
        }
        self.view.toggled.retain(|key| {
            key.process_owner()
                .is_none_or(|owner| lines.contains_key(&owner))
        });
        self.lines = lines;

        self.uptime = reading.uptime;
        self.load = reading.load;
        if let Mode::Confirm { pid, start, .. } = self.mode
            && !self
                .processes
                .iter()
                .any(|p| p.pid == pid && p.start == start)
        {
            self.mode = Mode::Browse;
            self.notice = Some(format!("{pid} ended before the answer"));
        }
        self.rebuild();
    }

    /// The last two minutes of samples for `members`, summed from the newest back.
    pub fn samples(&self, members: &[(u32, u64)]) -> Line {
        let found: Vec<&Samples> = members
            .iter()
            .filter_map(|key| self.lines.get(key))
            .collect();
        let longest = found.iter().map(|s| s.cpu.len()).max().unwrap_or(0);
        let empty = vec![0.0; longest.min(LINE)];
        let mut line = Line {
            cpu: empty.clone(),
            memory: empty.clone(),
            gpu: empty,
        };
        for samples in found {
            add(&mut line.cpu, &samples.cpu, |v| v);
            add(&mut line.memory, &samples.memory, |v| v as f32);
            add(&mut line.gpu, &samples.gpu, |v| v);
        }
        line
    }

    /// The mean load of each process over the last [`RANK`] samples.
    fn steady(&self) -> Vec<Load> {
        let mean = |values: &[f32]| {
            let recent = &values[values.len().saturating_sub(RANK)..];
            recent.iter().sum::<f32>() / recent.len() as f32
        };
        self.processes
            .iter()
            .map(|p| {
                let line = &self.lines[&(p.pid, p.start)];
                Load {
                    cpu: mean(&line.cpu),
                    gpu: p.gpu.map(|_| mean(&line.gpu)),
                    memory: p.memory,
                }
            })
            .collect()
    }

    /// Sums CPU use into the trailing cells, aligned to the latest sample.
    pub fn cpu_tail<'a>(&self, members: &[(u32, u64)], cells: &'a mut [f32]) -> &'a [f32] {
        cells.fill(0.0);
        let mut count = 0;
        for line in members.iter().filter_map(|key| self.lines.get(key)) {
            add(cells, &line.cpu, |value| value);
            count = count.max(line.cpu.len());
        }
        &cells[cells.len().saturating_sub(count)..]
    }

    /// Orders the rows again and keeps the selection on its process while it is listed.
    fn rebuild(&mut self) {
        self.rows = tree::rows(&self.processes, &self.steady(), &self.view);
        let Some(key) = &self.followed else {
            self.selected = 0;
            return;
        };
        if let Some(index) = self.rows.iter().position(|row| row.key == *key) {
            self.selected = index;
            return;
        }
        let running = match key {
            Key::Process(process) if self.lines.contains_key(process) => Some(*process),
            _ => None,
        };
        // A process inside a fold or a `more` line selects the smallest row that holds it, and
        // gets the selection back when it has a row again.
        let holder = running.and_then(|process| {
            let holds = |(_, row): &(usize, &Row)| row.members.contains(&process);
            let rows = self.rows.iter().enumerate().filter(holds);
            rows.min_by_key(|(_, row)| row.members.len())
        });
        self.selected = holder.map_or_else(
            || self.selected.min(self.rows.len().saturating_sub(1)),
            |(index, _)| index,
        );
        // A process that a filter hides still runs, so the selection goes back to it when the
        // filter clears. A row that is gone hands the selection to the row in its place.
        if running.is_none() {
            self.followed = self.rows.get(self.selected).map(|row| row.key.clone());
        }
    }

    fn select(&mut self, index: usize) {
        self.selected = index.min(self.rows.len().saturating_sub(1));
        self.followed = self.rows.get(self.selected).map(|row| row.key.clone());
    }

    /// How many processes the rows stand for: the matches of a filter, or all of them.
    pub fn listed(&self) -> usize {
        if self.view.filter.is_empty() {
            self.processes.len()
        } else {
            self.rows.len()
        }
    }

    fn move_by(&mut self, rows: isize) {
        self.select(self.selected.saturating_add_signed(rows));
    }

    fn area(&self, pane: Pane) -> Rect {
        self.areas[pane as usize]
    }

    /// The sample that `pane` shows: the newest one, or the one that the reader went back to.
    pub fn sample(&self, pane: Pane) -> Option<&Sample> {
        let back = self.back_in(pane).unwrap_or(0);
        self.history.iter().rev().nth(back)
    }

    /// How many samples back `pane` reads, when it is the one that the reader reads back in.
    pub fn back_in(&self, pane: Pane) -> Option<usize> {
        self.back.filter(|_| pane == self.focus)
    }

    /// Follows the machine again once the keys are back on the list, whose rows have no past.
    fn end_moment(&mut self) {
        if self.focus.lists() {
            self.back = None;
        }
    }

    /// Reads `samples` further back on the graph, or forward when negative. Past the newest
    /// sample the pane follows the machine again.
    fn read_back(&mut self, samples: isize) {
        let oldest = self.reach.min(self.history.iter().len().saturating_sub(1));
        let back = self.back.unwrap_or(0).saturating_add_signed(samples);
        self.back = (back > 0 && oldest > 0).then_some(back.min(oldest));
    }

    /// Where `pane` is on the screen, with the zoom applied.
    pub fn drawn(&self, pane: Pane) -> Rect {
        match (self.zoom, pane == self.focus) {
            (false, _) => self.area(pane),
            (true, true) => self.screen,
            (true, false) => Rect::default(),
        }
    }

    /// Gives the keys to `pane`, and shows it when it was hidden.
    fn go_to(&mut self, pane: Pane) {
        self.shown.show(pane);
        self.focus = pane;
    }

    /// Gives the keys to the nearest pane that way. Of two as near, the one that faces more of
    /// the focused pane wins, then the one with the lower number.
    fn go_towards(&mut self, direction: Direction) {
        let from = self.area(self.focus);
        let nearest = Pane::ALL
            .into_iter()
            .filter(|pane| !self.area(*pane).is_empty())
            .filter_map(|pane| Some((pane, direction.gap(from, self.area(pane))?)))
            .min_by_key(|(_, (far, facing))| (*far, u16::MAX - facing));
        if let Some((pane, _)) = nearest {
            self.focus = pane;
        }
    }

    /// Gives the keys to the next or the previous pane on the screen, in the order of the
    /// numbers and around the end.
    fn go_along(&mut self, forward: bool) {
        let panes: Vec<Pane> = Pane::ALL
            .into_iter()
            .filter(|pane| *pane == self.focus || !self.area(*pane).is_empty())
            .collect();
        let at = panes.iter().position(|pane| *pane == self.focus);
        let step = if forward { 1 } else { panes.len() - 1 };
        self.focus = panes[(at.unwrap_or(0) + step) % panes.len()];
    }

    /// Hides the focused pane and gives the keys back to the list.
    fn hide(&mut self) {
        if self.focus == Pane::Proc {
            self.notice = Some("proc always shows".into());
            return;
        }
        self.shown.hide(self.focus);
        self.focus = Pane::Proc;
        self.zoom = false;
    }

    /// How many rows the list shows: the panel without its frame and the column names.
    fn page(&self) -> isize {
        isize::try_from(self.drawn(Pane::Proc).height.saturating_sub(3).max(1)).unwrap_or(1)
    }

    /// Selects the top row and keeps it selected when the order changes.
    fn select_top(&mut self) {
        self.selected = 0;
        self.followed = None;
    }

    /// Whether rows under the selected one belong to it.
    fn is_open(&self) -> bool {
        let Some(row) = self.rows.get(self.selected) else {
            return false;
        };
        let below = self.rows.get(self.selected + 1);
        // The line that shuts the rest again stands under the rows it opened, and has no members.
        row.members.is_empty() || below.is_some_and(|next| next.depth() > row.depth())
    }

    /// Opens the selected group, unless it is open or has nothing to open.
    fn open(&mut self) {
        let Some(row) = self.rows.get(self.selected) else {
            return;
        };
        if row.members.len() > 1 && !self.is_open() {
            self.toggle();
        }
    }

    /// Shuts the selected group. A row with nothing to shut moves the selection to its parent.
    fn shut(&mut self) {
        if self.is_open() {
            self.toggle();
            return;
        }
        let above = self.rows.iter().take(self.selected);
        let Some(depth) = self.rows.get(self.selected).map(Row::depth) else {
            return;
        };
        if let Some(parent) = above.enumerate().rev().find(|(_, row)| row.depth() < depth) {
            self.select(parent.0);
        }
    }

    /// Opens the selected group when it is shut, and shuts it when it is open.
    fn toggle(&mut self) {
        if let Some(row) = self.rows.get(self.selected) {
            let key = row.key.clone();
            if !self.view.toggled.remove(&key) {
                self.view.toggled.insert(key);
            }
            self.rebuild();
        }
    }

    /// The wheel moves the selection, and a click gives the keys to the pane under it. A click on
    /// a process row selects it too. A click closes the key list.
    pub fn on_mouse(&mut self, event: MouseEvent) {
        let click = event.kind == MouseEventKind::Down(MouseButton::Left);
        match self.mode {
            Mode::Help(_) => {
                if click {
                    self.mode = Mode::Browse;
                }
                return;
            }
            Mode::Browse => {}
            Mode::Filter | Mode::Confirm { .. } => return,
        }
        match event.kind {
            // A zoomed graph covers the list, so the wheel would move a selection out of sight.
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
                if self.zoom && !self.focus.lists() => {}
            MouseEventKind::ScrollDown => self.move_by(WHEEL),
            MouseEventKind::ScrollUp => self.move_by(-WHEEL),
            _ if click => self.click(Position::new(event.column, event.row)),
            _ => {}
        }
    }

    fn click(&mut self, at: Position) {
        let Some(pane) = Pane::ALL
            .into_iter()
            .find(|pane| self.drawn(*pane).contains(at))
        else {
            return;
        };
        self.focus = pane;
        self.end_moment();
        // The list starts under the top rule and the column names, and ends above the bottom rule.
        let list = self.drawn(Pane::Proc);
        let top = list.y + 2;
        let bottom = list.bottom().saturating_sub(1);
        if pane == Pane::Proc && (top..bottom).contains(&at.y) {
            let index = self.proc_offset + usize::from(at.y - top);
            if index < self.rows.len() {
                self.select(index);
            }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.should_quit = true;
            return;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match self.mode.clone() {
            Mode::Filter if control => self.on_filter_control(key.code),
            Mode::Filter => self.on_filter_key(key.code),
            Mode::Confirm { pid, start, .. } => {
                if key.code == KeyCode::Char('y') {
                    if start == 0 {
                        self.notice = Some(format!("cannot end {pid}: start time unavailable"));
                    } else if pid == std::process::id() {
                        self.should_quit = true;
                    } else {
                        self.kill = Some((pid, start));
                    }
                }
                self.mode = Mode::Browse;
            }
            Mode::Help(page) => match key.code {
                KeyCode::PageDown => self.mode = Mode::Help(page.saturating_add(1)),
                KeyCode::PageUp => self.mode = Mode::Help(page.saturating_sub(1)),
                _ => self.mode = Mode::Browse,
            },
            Mode::Browse => {
                self.notice = None;
                let prefix = self.prefix.take();
                if prefix == Some(Prefix::Window) {
                    self.on_window_key(key.code);
                } else if control {
                    self.on_browse_control(key.code);
                } else {
                    self.on_browse_key(key.code, prefix);
                }
                self.end_moment();
            }
        }
    }

    fn on_filter_control(&mut self, code: KeyCode) {
        let filter = &mut self.view.filter;
        match code {
            KeyCode::Char('u') => filter.clear(),
            KeyCode::Char('w') => {
                let rest = filter.trim_end().rfind(' ').map_or(0, |space| space + 1);
                filter.truncate(rest);
            }
            _ => return,
        }
        self.rebuild();
    }

    fn on_filter_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char(c) => self.view.filter.push(c),
            KeyCode::Backspace => {
                self.view.filter.pop();
            }
            KeyCode::Enter => self.mode = Mode::Browse,
            KeyCode::Esc => {
                self.view.filter.clear();
                self.mode = Mode::Browse;
            }
            _ => return,
        }
        self.rebuild();
    }

    /// The key after `Ctrl-w`, which a reader can still hold `Ctrl` for.
    fn on_window_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('h') | KeyCode::Left => self.go_towards(Direction::Left),
            KeyCode::Char('j') | KeyCode::Down => self.go_towards(Direction::Down),
            KeyCode::Char('k') | KeyCode::Up => self.go_towards(Direction::Up),
            KeyCode::Char('l') | KeyCode::Right => self.go_towards(Direction::Right),
            KeyCode::Char('w') => self.go_along(true),
            _ => {}
        }
    }

    fn on_browse_control(&mut self, code: KeyCode) {
        if code == KeyCode::Char('w') {
            self.prefix = Some(Prefix::Window);
            return;
        }
        if !self.focus.lists() {
            return;
        }
        match code {
            KeyCode::Char('d') => self.move_by((self.page() / 2).max(1)),
            KeyCode::Char('u') => self.move_by(-(self.page() / 2).max(1)),
            KeyCode::Char('f') => self.move_by(self.page()),
            KeyCode::Char('b') => self.move_by(-self.page()),
            _ => {}
        }
    }

    fn on_browse_key(&mut self, code: KeyCode, prefix: Option<Prefix>) {
        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('/') => {
                self.go_to(Pane::Proc);
                self.mode = Mode::Filter;
            }
            KeyCode::Char('?') => self.mode = Mode::Help(0),
            KeyCode::Char(c @ '1'..='7') => {
                self.go_to(Pane::ALL[usize::from(c as u8 - b'1')]);
            }
            KeyCode::Tab => self.go_along(true),
            KeyCode::BackTab => self.go_along(false),
            KeyCode::Char('x') => self.hide(),
            KeyCode::Char('z') => self.zoom = !self.zoom,
            KeyCode::Esc if self.zoom => self.zoom = false,
            KeyCode::Esc if self.focus != Pane::Proc => self.focus = Pane::Proc,
            KeyCode::Esc => {
                self.view.filter.clear();
                self.rebuild();
            }
            KeyCode::Char('s') => {
                self.view.sort = self.view.sort.next();
                self.rebuild();
            }
            KeyCode::Char('t') => {
                self.view.shape = self.view.shape.next();
                self.rebuild();
            }
            KeyCode::Char('T') => {
                self.theme = theme::after(self.theme);
                self.save_theme = true;
                self.notice = Some(format!("theme {}", self.theme.name));
            }
            _ if self.focus.lists() => self.on_list_key(code, prefix),
            KeyCode::Char('h') | KeyCode::Left => self.read_back(STEP),
            KeyCode::Char('l') | KeyCode::Right => self.read_back(-STEP),
            KeyCode::Char('b') => self.read_back(LEAP),
            KeyCode::Char('w') => self.read_back(-LEAP),
            _ => {}
        }
    }

    fn on_list_key(&mut self, code: KeyCode, prefix: Option<Prefix>) {
        match code {
            KeyCode::Char('j') | KeyCode::Down => self.move_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_by(-1),
            KeyCode::Char('l') | KeyCode::Right => self.open(),
            KeyCode::Char('h') | KeyCode::Left => self.shut(),
            KeyCode::PageDown => self.move_by(self.page()),
            KeyCode::PageUp => self.move_by(-self.page()),
            KeyCode::Char('g') if prefix == Some(Prefix::Go) => self.select_top(),
            KeyCode::Char('g') => self.prefix = Some(Prefix::Go),
            KeyCode::Home => self.select_top(),
            KeyCode::Char('G') | KeyCode::End => self.select(self.rows.len().saturating_sub(1)),
            KeyCode::Char('d') => {
                let row = self.rows.get(self.selected);
                if let Some(process) = row.and_then(|row| row.process.as_ref()) {
                    self.mode = Mode::Confirm {
                        pid: process.pid,
                        start: process.start,
                        name: process.name.clone(),
                    };
                } else {
                    self.notice = Some("this row is not one process".into());
                }
            }
            KeyCode::Enter => self.toggle(),
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sample::Process;
    use crate::tree::Shape;

    pub fn process(pid: u32, parent: Option<u32>, cpu: f32) -> Process {
        Process {
            pid,
            parent,
            name: format!("p{pid}"),
            user: "dev".into(),
            path: String::new(),
            cpu,
            gpu: Some(0.0),
            memory: 1 << 20,
            start: 0,
        }
    }

    pub fn reading_of(processes: Vec<Process>) -> Reading {
        Reading {
            sample: Sample {
                cores: vec![0.0],
                cpu: 0.0,
                mem_used: 1,
                mem_total: 2,
                swap_used: 0,
                swap_total: 0,
                ..Sample::default()
            },
            processes,
            uptime: None,
            load: None,
        }
    }

    fn selected_pid(app: &App) -> u32 {
        app.selection().map_or(0, |(pid, _)| pid)
    }

    fn three_roots(a: f32, b: f32, c: f32) -> Reading {
        reading_of(vec![
            process(1, None, a),
            process(2, None, b),
            process(3, None, c),
        ])
    }

    #[test]
    fn the_detail_shows_only_for_the_row_it_was_read_for() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        let first = (1, 0);
        assert_eq!(app.selection(), Some(first));
        app.detail = Some((
            first,
            Detail {
                command: "p1 --flag".into(),
                ..Detail::default()
            },
        ));
        assert_eq!(
            app.selected_detail().map(|d| d.command.as_str()),
            Some("p1 --flag")
        );
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        assert_ne!(app.selection(), Some(first));
        assert!(app.selected_detail().is_none());
    }

    fn press_char(app: &mut App, c: char) {
        press(app, KeyCode::Char(c), KeyModifiers::NONE);
    }

    #[test]
    fn a_slash_types_a_filter_that_takes_every_key_until_enter() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press_char(&mut app, '/');
        press_char(&mut app, 'q');
        assert!(!app.should_quit);
        press(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
        press_char(&mut app, 'p');
        press_char(&mut app, '2');
        assert_eq!(app.view.filter, "p2");
        assert_eq!(app.rows.len(), 1);
        press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.mode, Mode::Browse);
        assert_eq!(app.view.filter, "p2");
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(app.view.filter, "");
        assert_eq!(app.rows.len(), 3);
    }

    #[test]
    fn s_moves_to_the_next_sort_and_t_switches_tree_and_list() {
        let mut app = App::new("host".into());
        press_char(&mut app, 's');
        assert_eq!(app.view.sort, crate::tree::Sort::Gpu);
        press_char(&mut app, 't');
        assert_eq!(app.view.shape, Shape::Apps);
        press_char(&mut app, 't');
        assert_eq!(app.view.shape, Shape::List);
    }

    #[test]
    fn a_hidden_start_refuses_the_confirmed_signal() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![process(42, None, 5.0)]));
        press_char(&mut app, 'd');
        press_char(&mut app, 'y');
        assert_eq!(app.kill, None);
        assert!(
            app.notice
                .as_deref()
                .is_some_and(|notice| notice.contains("start time"))
        );
    }

    #[test]
    fn confirming_the_monitor_itself_quits() {
        let mut app = App::new("host".into());
        let mut monitor = process(std::process::id(), None, 5.0);
        monitor.start = 100;
        app.apply(reading_of(vec![monitor]));
        press_char(&mut app, 'd');
        press_char(&mut app, 'y');
        assert!(app.should_quit);
        assert_eq!(app.kill, None);
    }

    #[test]
    fn d_asks_and_y_ends_the_selected_process() {
        let mut app = App::new("host".into());
        let mut reading = three_roots(30.0, 20.0, 10.0);
        reading.processes[1].start = 42;
        app.apply(reading);
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        press_char(&mut app, 'd');
        assert_eq!(
            app.mode,
            Mode::Confirm {
                pid: 2,
                start: 42,
                name: "p2".into()
            }
        );
        press_char(&mut app, 'y');
        assert_eq!(app.kill, Some((2, 42)));
        assert_eq!(app.mode, Mode::Browse);
    }

    #[test]
    fn a_reading_without_the_asked_process_withdraws_the_question() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press_char(&mut app, 'd');
        let mut reused = process(1, None, 30.0);
        reused.start = 99;
        app.apply(reading_of(vec![reused]));
        assert_eq!(app.mode, Mode::Browse);
        assert!(app.notice.as_deref().unwrap_or("").contains("ended"));
        press_char(&mut app, 'y');
        assert_eq!(app.kill, None);
    }

    #[test]
    fn q_closes_the_help_without_quitting() {
        let mut app = App::new("host".into());
        press_char(&mut app, '?');
        assert_eq!(app.mode, Mode::Help(0));
        press_char(&mut app, 'q');
        assert_eq!(app.mode, Mode::Browse);
        assert!(!app.should_quit);
    }

    /// The panes as a wide screen lays them out.
    fn on_a_wide_screen() -> App {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        app.areas = [
            Rect::new(0, 1, 160, 13),
            Rect::new(0, 14, 40, 7),
            Rect::new(40, 14, 40, 7),
            Rect::new(80, 14, 40, 7),
            Rect::new(120, 14, 40, 7),
            Rect::new(0, 21, 100, 28),
            Rect::new(100, 21, 60, 28),
        ];
        app
    }

    #[test]
    fn x_hides_the_focused_pane_and_its_number_brings_it_back() {
        let mut app = on_a_wide_screen();
        assert_eq!(app.focus, Pane::Proc);
        press_char(&mut app, '3');
        assert_eq!(app.focus, Pane::Net);
        assert!(app.shown.has(Pane::Net));
        press_char(&mut app, 'x');
        assert!(!app.shown.has(Pane::Net));
        assert!(app.shown.has(Pane::Mem));
        assert_eq!(app.focus, Pane::Proc);
        press_char(&mut app, '3');
        assert!(app.shown.has(Pane::Net));
        assert_eq!(app.focus, Pane::Net);
    }

    #[test]
    fn z_zooms_the_focused_pane_and_the_zoom_moves_with_the_keys() {
        let mut app = on_a_wide_screen();
        app.screen = Rect::new(0, 1, 160, 48);
        let on_screen = |app: &App| -> Vec<Pane> {
            let panes = Pane::ALL.into_iter();
            panes.filter(|pane| !app.drawn(*pane).is_empty()).collect()
        };
        press_char(&mut app, 'z');
        assert_eq!(on_screen(&app), [Pane::Proc]);
        assert_eq!(app.drawn(Pane::Proc), app.screen);
        press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        press_char(&mut app, 'l');
        assert_eq!(on_screen(&app), [Pane::Detail]);
        press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(on_screen(&app), [Pane::Cpu]);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 10, 30);
        assert_eq!(app.focus, Pane::Cpu);
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!((on_screen(&app).len(), app.focus), (7, Pane::Cpu));
        press_char(&mut app, 'z');
        press_char(&mut app, 'x');
        assert!(!app.zoom);
    }

    fn with_cpu(cpu: f32) -> Reading {
        let mut reading = reading_of(Vec::new());
        reading.sample.cpu = cpu;
        reading
    }

    #[test]
    fn h_and_l_read_a_graph_back_in_time() {
        let mut app = on_a_wide_screen();
        for cpu in 1..=50_u8 {
            app.apply(with_cpu(f32::from(cpu)));
        }
        app.reach = 30;
        let cpu = |app: &App| app.sample(Pane::Cpu).map(|sample| sample.cpu);
        press_char(&mut app, '1');
        assert_eq!(cpu(&app), Some(50.0));
        press_char(&mut app, 'h');
        assert_eq!(cpu(&app), Some(48.0));
        // A new sample moves the graph, and the pane stays on its moment.
        app.apply(with_cpu(99.0));
        assert_eq!(cpu(&app), Some(48.0));
        press_char(&mut app, 'b');
        assert_eq!(cpu(&app), Some(28.0));
        press_char(&mut app, 'b');
        assert_eq!((cpu(&app), app.back), (Some(21.0), Some(30)));
        for _ in 0..2 {
            press_char(&mut app, 'w');
        }
        assert_eq!((cpu(&app), app.back), (Some(99.0), None));
    }

    #[test]
    fn the_moment_goes_with_the_keys_to_another_graph_and_ends_at_proc() {
        let mut app = on_a_wide_screen();
        for cpu in [10.0, 20.0, 30.0, 40.0] {
            app.apply(with_cpu(cpu));
        }
        app.reach = 100;
        press_char(&mut app, '1');
        press_char(&mut app, 'h');
        press_char(&mut app, '5');
        let cpu = |pane| app.sample(pane).map(|sample| sample.cpu);
        assert_eq!((cpu(Pane::Gpu), cpu(Pane::Cpu)), (Some(20.0), Some(40.0)));
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        press_char(&mut app, '1');
        assert_eq!(app.sample(Pane::Cpu).map(|sample| sample.cpu), Some(40.0));
    }

    #[test]
    fn capital_t_goes_around_the_themes_and_names_each() {
        let mut app = on_a_wide_screen();
        let mut names = Vec::new();
        for _ in 0..5 {
            press_char(&mut app, 'T');
            assert!(std::mem::take(&mut app.save_theme));
            let notice = app.notice.clone().unwrap_or_default();
            assert_eq!(notice, format!("theme {}", app.theme.name));
            names.push(app.theme.name);
        }
        assert_eq!(
            names,
            [
                "catppuccin-mocha",
                "tokyo-night",
                "gruvbox-dark",
                "nord",
                "rose-pine"
            ]
        );
    }

    #[test]
    fn proc_never_hides() {
        let mut app = on_a_wide_screen();
        press_char(&mut app, 'x');
        assert!(app.shown.has(Pane::Proc));
        assert!(app.notice.is_some());
    }

    #[test]
    fn control_w_goes_to_the_nearest_pane_that_way() {
        let mut app = on_a_wide_screen();
        for (key, pane) in [
            ('l', Pane::Detail),
            ('l', Pane::Detail),
            ('k', Pane::Gpu),
            ('h', Pane::Disk),
            ('h', Pane::Net),
            ('j', Pane::Proc),
            ('k', Pane::Mem),
            ('k', Pane::Cpu),
            ('j', Pane::Mem),
            ('w', Pane::Net),
        ] {
            press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
            press_char(&mut app, key);
            assert_eq!(app.focus, pane, "{key}");
        }
        press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        press(&mut app, KeyCode::Char('l'), KeyModifiers::CONTROL);
        assert_eq!(app.focus, Pane::Disk);
    }

    #[test]
    fn control_w_stays_when_no_pane_lies_beside_the_focused_one() {
        let mut app = on_a_wide_screen();
        app.areas[Pane::Detail as usize] = Rect::default();
        press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        press_char(&mut app, 'l');
        assert_eq!(app.focus, Pane::Proc);
    }

    #[test]
    fn tab_goes_around_the_panes_on_the_screen() {
        let mut app = on_a_wide_screen();
        app.areas[Pane::Cpu as usize] = Rect::default();
        app.areas[Pane::Gpu as usize] = Rect::default();
        for pane in [Pane::Detail, Pane::Mem, Pane::Net] {
            press(&mut app, KeyCode::Tab, KeyModifiers::NONE);
            assert_eq!(app.focus, pane);
        }
        for pane in [Pane::Mem, Pane::Detail, Pane::Proc, Pane::Disk] {
            press(&mut app, KeyCode::BackTab, KeyModifiers::SHIFT);
            assert_eq!(app.focus, pane);
        }
    }

    #[test]
    fn the_list_keys_act_in_proc_and_detail_only() {
        let mut app = on_a_wide_screen();
        press_char(&mut app, '7');
        press_char(&mut app, 'j');
        assert_eq!(selected_pid(&app), 2);
        press_char(&mut app, '1');
        for key in ['j', 'd', 'G'] {
            press_char(&mut app, key);
        }
        press(&mut app, KeyCode::Char('d'), KeyModifiers::CONTROL);
        assert_eq!(selected_pid(&app), 2);
        assert_eq!(app.mode, Mode::Browse);
    }

    #[test]
    fn esc_goes_back_to_proc_before_it_clears_the_filter() {
        let mut app = on_a_wide_screen();
        press_char(&mut app, '1');
        press_char(&mut app, '/');
        assert_eq!(app.focus, Pane::Proc);
        press_char(&mut app, '2');
        press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        press_char(&mut app, '1');
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!((app.focus, app.view.filter.as_str()), (Pane::Proc, "2"));
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(app.view.filter, "");
    }

    #[test]
    fn any_other_key_than_y_keeps_the_process() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press_char(&mut app, 'd');
        press_char(&mut app, 'n');
        assert_eq!(app.kill, None);
        assert_eq!(app.mode, Mode::Browse);
    }

    #[test]
    fn enter_opens_and_shuts_the_fold_of_the_selected_process() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 0.0),
            process(2, Some(1), 0.0),
        ]));
        assert_eq!(app.rows.len(), 1);
        press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.rows.len(), 2);
        press(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(app.rows.len(), 1);
    }

    #[test]
    fn the_arrows_move_the_selection_and_stop_at_the_ends() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 1);
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 2);
        press(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 3);
        press(&mut app, KeyCode::Home, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 1);
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 3);
    }

    /// Applies a load for as long as the rank of a row looks back.
    fn hold(app: &mut App, a: f32, b: f32, c: f32) {
        for _ in 0..RANK {
            app.apply(three_roots(a, b, c));
        }
    }

    #[test]
    fn until_the_reader_moves_the_selection_stays_on_the_top_row() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        hold(&mut app, 10.0, 20.0, 30.0);
        assert_eq!(app.selected, 0);
        assert_eq!(selected_pid(&app), 3);
    }

    #[test]
    fn home_returns_the_selection_to_the_top_row_for_good() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        press(&mut app, KeyCode::Home, KeyModifiers::NONE);
        hold(&mut app, 10.0, 20.0, 30.0);
        assert_eq!(selected_pid(&app), 3);
    }

    #[test]
    fn the_selection_stays_on_its_process_when_the_order_changes() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        hold(&mut app, 10.0, 20.0, 30.0);
        assert_eq!(selected_pid(&app), 2);
        assert_eq!(app.selected, 1);
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        hold(&mut app, 10.0, 20.0, 30.0);
        assert_eq!(selected_pid(&app), 1);
    }

    #[test]
    fn a_filter_that_hides_the_selection_gives_it_back_when_cleared() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        press_char(&mut app, '/');
        press_char(&mut app, '3');
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 2);
    }

    #[test]
    fn the_selection_stays_in_the_list_when_its_process_ends() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        app.apply(reading_of(vec![process(1, None, 30.0)]));
        assert_eq!(app.selected, 0);
    }

    fn press(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
        app.on_key(KeyEvent::new(code, modifiers));
    }

    #[test]
    fn the_next_tick_follows_the_last_one_when_the_loop_keeps_up() {
        let due = Instant::now();
        assert_eq!(next_tick(due, due + TICK / 5), due + TICK);
    }

    #[test]
    fn the_next_tick_starts_from_now_after_the_loop_fell_behind() {
        let due = Instant::now();
        let now = due + Duration::from_secs(3600);
        assert_eq!(next_tick(due, now), now + TICK);
    }

    #[test]
    fn each_process_keeps_two_minutes_of_cpu_memory_and_gpu() {
        assert_eq!(TICK * u32::try_from(LINE).unwrap_or(0), LINE_SPAN);
        let mut app = App::new("host".into());
        for n in 1..=LINE + 5 {
            let mut p = process(1, None, n as f32);
            p.memory = n as u64;
            p.gpu = Some(n as f32);
            app.apply(reading_of(vec![p]));
        }
        let line = app.samples(&[(1, 0)]);
        assert_eq!(line.cpu.len(), LINE);
        assert_eq!(line.cpu.first(), Some(&6.0));
        assert_eq!(line.cpu.last(), Some(&((LINE + 5) as f32)));
        assert_eq!(line.memory.first(), Some(&6.0));
        assert_eq!(line.gpu.last(), Some(&((LINE + 5) as f32)));
    }

    #[test]
    fn a_process_that_ends_drops_its_samples_and_a_reused_pid_starts_fresh() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![process(1, None, 50.0)]));
        let mut reused = process(1, None, 5.0);
        reused.start = 7;
        app.apply(reading_of(vec![reused]));
        assert_eq!(app.samples(&[(1, 7)]).cpu, [5.0]);
        assert!(app.samples(&[(1, 0)]).cpu.is_empty());
    }

    #[test]
    fn the_samples_of_a_group_add_up_from_the_newest_back() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![process(1, None, 5.0)]));
        app.apply(reading_of(vec![
            process(1, None, 6.0),
            process(2, Some(1), 30.0),
        ]));
        let both = [(1, 0), (2, 0)];
        assert_eq!(app.samples(&both).cpu, [5.0, 36.0]);
        assert_eq!(app.cpu_tail(&both, &mut [0.0]), [36.0]);
    }

    #[test]
    fn a_process_that_goes_quiet_leaves_the_selection_on_the_line_that_holds_it() {
        let group = |cpu: f32| {
            reading_of(vec![
                process(1, None, 5.0),
                process(2, Some(1), 9.0),
                process(3, Some(1), cpu),
                process(4, Some(1), 0.0),
            ])
        };
        let mut app = App::new("host".into());
        app.apply(group(3.0));
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        press(&mut app, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 3);
        for _ in 0..RANK {
            app.apply(group(0.0));
        }
        assert_eq!(app.rows[app.selected].name, "+2 more");
        app.apply(group(30.0));
        assert_eq!(selected_pid(&app), 3);
    }

    #[test]
    fn the_selection_stays_on_its_process_in_every_shape() {
        let mut app = App::new("host".into());
        let mut parts = vec![
            process(5, None, 9.0),
            process(6, None, 3.0),
            process(7, None, 8.0),
        ];
        for part in &mut parts[..2] {
            part.path = "/Applications/Brave.app/Contents/MacOS/Brave".into();
        }
        app.apply(reading_of(parts));
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        assert_eq!(selected_pid(&app), 6);
        for _ in 0..3 {
            press_char(&mut app, 't');
            assert_eq!(selected_pid(&app), 6);
        }
    }

    #[test]
    fn d_never_asks_to_end_a_row_of_several_processes() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 5.0),
            process(2, None, 0.0),
            process(3, None, 0.0),
        ]));
        press(&mut app, KeyCode::End, KeyModifiers::NONE);
        assert_eq!(app.rows[app.selected].name, "+2 more");
        press_char(&mut app, 'd');
        assert_eq!(app.mode, Mode::Browse);
        assert!(app.notice.is_some());
    }

    #[test]
    fn one_busy_tick_does_not_move_a_process_to_the_top() {
        let mut app = App::new("host".into());
        hold(&mut app, 30.0, 20.0, 10.0);
        app.apply(three_roots(30.0, 20.0, 90.0));
        assert_eq!(app.rows[0].key, Key::Process((1, 0)));
        hold(&mut app, 30.0, 20.0, 90.0);
        assert_eq!(app.rows[0].key, Key::Process((3, 0)));
    }

    fn mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
        app.on_mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    }

    fn many_roots(count: u32) -> Reading {
        reading_of(
            (1..=count)
                .map(|pid| process(pid, None, (count - pid) as f32))
                .collect(),
        )
    }

    #[test]
    fn the_wheel_moves_the_selection() {
        let mut app = App::new("host".into());
        app.apply(many_roots(20));
        mouse(&mut app, MouseEventKind::ScrollDown, 5, 5);
        assert_eq!(app.selected, 3);
        mouse(&mut app, MouseEventKind::ScrollUp, 5, 5);
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn a_click_on_a_process_row_selects_it() {
        let mut app = App::new("host".into());
        app.apply(many_roots(20));
        app.areas[Pane::Proc as usize] = Rect::new(0, 10, 120, 12);
        app.proc_offset = 4;
        // The frame takes row 10 and the column names row 11, so row 14 shows row 4 + 2.
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, 14);
        assert_eq!(app.selected, 6);
        assert_eq!(selected_pid(&app), 7);
    }

    #[test]
    fn a_click_on_the_column_names_or_beside_the_list_selects_nothing() {
        let mut app = App::new("host".into());
        app.apply(many_roots(3));
        app.areas[Pane::Proc as usize] = Rect::new(0, 10, 120, 12);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, 11);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, 19);
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn a_click_gives_the_keys_to_the_pane_under_it() {
        let mut app = on_a_wide_screen();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 10, 14);
        assert_eq!(app.focus, Pane::Mem);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 30, 24);
        assert_eq!((app.focus, selected_pid(&app)), (Pane::Proc, 2));
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 10, 0);
        assert_eq!(app.focus, Pane::Proc);
    }

    #[test]
    fn a_click_closes_the_key_list_and_does_nothing_else() {
        let mut app = on_a_wide_screen();
        press_char(&mut app, '?');
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 10, 14);
        assert_eq!((&app.mode, app.focus), (&Mode::Browse, Pane::Proc));
    }

    #[test]
    fn vim_keys_move_the_selection() {
        let mut app = App::new("host".into());
        app.apply(many_roots(40));
        app.areas[Pane::Proc as usize] = Rect::new(0, 10, 120, 23);
        for (key, pid) in [('j', 2), ('j', 3), ('k', 2), ('G', 40)] {
            press_char(&mut app, key);
            assert_eq!(selected_pid(&app), pid, "{key}");
        }
        press_char(&mut app, 'g');
        assert_eq!(selected_pid(&app), 40);
        press_char(&mut app, 'g');
        assert_eq!(selected_pid(&app), 1);
        // The frame and the column names take 3 of the 23 rows, so half a page is 10 rows.
        for (key, pid) in [('d', 11), ('d', 21), ('u', 11), ('f', 31), ('b', 11)] {
            press(&mut app, KeyCode::Char(key), KeyModifiers::CONTROL);
            assert_eq!(selected_pid(&app), pid, "ctrl-{key}");
        }
        assert_eq!(app.mode, Mode::Browse);
    }

    #[test]
    fn a_g_before_another_key_changes_nothing() {
        let mut app = App::new("host".into());
        app.apply(three_roots(30.0, 20.0, 10.0));
        for key in ['j', 'g', 'j', 'g'] {
            press_char(&mut app, key);
        }
        assert_eq!(selected_pid(&app), 3);
    }

    fn family() -> App {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 5.0),
            process(2, Some(1), 9.0),
            process(3, Some(2), 8.0),
            process(4, Some(1), 7.0),
        ]));
        app
    }

    #[test]
    fn a_replacement_process_starts_with_its_own_folds() {
        // Given a folded family that still runs while its row is filtered out.
        let mut app = family();
        press_char(&mut app, 'h');
        press_char(&mut app, '/');
        press_char(&mut app, '4');
        let family = app.processes.clone();
        app.apply(reading_of(family.clone()));
        press(&mut app, KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(
            app.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["p1"]
        );

        // When a replacement with the same pid starts and has children of its own.
        let mut replacement = family;
        for p in &mut replacement {
            p.start = 5;
        }
        app.apply(reading_of(replacement));

        // Then its family opens by default.
        assert_eq!(
            app.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            ["p1", "p2", "p3", "p4"]
        );
        assert!(app.view.toggled.is_empty(), "the old fold is gone");
    }

    #[test]
    fn h_shuts_a_group_then_climbs_to_its_parent_and_l_opens_it() {
        let mut app = family();
        let pids = |app: &App| -> Vec<u32> {
            let found = app.rows.iter().filter_map(|row| row.process.as_ref());
            found.map(|p| p.pid).collect()
        };
        assert_eq!(pids(&app), [1, 2, 3, 4]);
        press_char(&mut app, 'j');
        press_char(&mut app, 'h');
        assert_eq!((pids(&app), selected_pid(&app)), (vec![1, 2, 4], 2));
        press_char(&mut app, 'l');
        assert_eq!((pids(&app), selected_pid(&app)), (vec![1, 2, 3, 4], 2));
        press_char(&mut app, 'l');
        assert_eq!(pids(&app), [1, 2, 3, 4]);
        press_char(&mut app, 'G');
        assert_eq!(selected_pid(&app), 4);
        press_char(&mut app, 'h');
        assert_eq!((pids(&app), selected_pid(&app)), (vec![1, 2, 3, 4], 1));
    }

    #[test]
    fn l_opens_the_line_of_the_rest_and_h_shuts_it() {
        let mut app = App::new("host".into());
        app.apply(reading_of(vec![
            process(1, None, 5.0),
            process(2, None, 0.0),
            process(3, None, 0.0),
        ]));
        press_char(&mut app, 'G');
        press_char(&mut app, 'l');
        assert_eq!(app.rows.len(), 4);
        assert_eq!(app.rows[app.selected].key, Key::Rest);
        press_char(&mut app, 'l');
        assert_eq!(app.rows.len(), 4);
        press_char(&mut app, 'h');
        assert_eq!(app.rows.len(), 2);
    }

    #[test]
    fn control_w_takes_a_word_from_the_filter_and_control_u_clears_it() {
        let mut app = App::new("host".into());
        for key in "/web kit".chars() {
            press_char(&mut app, key);
        }
        press(&mut app, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(app.view.filter, "web ");
        press(&mut app, KeyCode::Char('x'), KeyModifiers::CONTROL);
        assert_eq!(app.view.filter, "web ");
        press(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);
        assert_eq!((app.view.filter.as_str(), &app.mode), ("", &Mode::Filter));
    }

    #[test]
    fn q_quits() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('q'), KeyModifiers::NONE);
        assert!(app.should_quit);
    }

    #[test]
    fn control_c_quits() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(app.should_quit);
    }

    #[test]
    fn a_plain_c_does_not_quit() {
        let mut app = App::new("host".into());
        press(&mut app, KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!app.should_quit);
    }
}
