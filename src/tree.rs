//! Orders the processes for the proc panel: as a tree or as a flat list, sorted, filtered, and
//! with idle subtrees folded.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::sample::Process;

/// A subtree whose CPU in total stays under this share of one core, and whose GPU in total stays
/// under this share of the GPU, counts as idle.
pub const IDLE: f32 = 0.05;

/// The order of the rows. The busiest or largest come first, a pid or a name in rising order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Cpu,
    Gpu,
    Memory,
    Pid,
    Name,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Cpu => Self::Gpu,
            Self::Gpu => Self::Memory,
            Self::Memory => Self::Pid,
            Self::Pid => Self::Name,
            Self::Name => Self::Cpu,
        }
    }

    /// The column name, with an arrow that gives the direction.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "cpu ↓",
            Self::Gpu => "gpu ↓",
            Self::Memory => "mem ↓",
            Self::Pid => "pid ↑",
            Self::Name => "name ↑",
        }
    }
}

/// How the proc panel shows the processes.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub sort: Sort,
    /// A flat list when true.
    pub flat: bool,
    /// Text that a name or a pid must hold. A filter shows a flat list of the matches.
    pub filter: String,
    /// The pids whose fold the reader turned the other way: open when idle, shut when busy.
    pub toggled: HashSet<u32>,
}

/// The CPU and GPU share and the memory of one process or of a group.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Load {
    pub cpu: f32,
    /// `None` where the system gives no GPU time per process.
    pub gpu: Option<f32>,
    pub memory: u64,
}

impl Load {
    pub fn of(process: &Process) -> Self {
        Self {
            cpu: process.cpu,
            gpu: process.gpu,
            memory: process.memory,
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            cpu: self.cpu + other.cpu,
            gpu: match (self.gpu, other.gpu) {
                (Some(a), Some(b)) => Some(a + b),
                (a, b) => a.or(b),
            },
            memory: self.memory + other.memory,
        }
    }

    fn idle(self) -> bool {
        self.cpu < IDLE && self.gpu.unwrap_or(0.0) < IDLE
    }
}

/// One line of the list: a process, the branch drawing before its name, and how many
/// descendants its fold hides.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub process: Process,
    pub branch: String,
    pub hidden: usize,
    /// The load of the whole group in the tree, of the process alone in a flat list.
    pub load: Load,
    /// The pid and the start time of each process that `load` counts.
    pub members: Vec<(u32, u64)>,
}

/// The rows of `processes`. `steady` holds the load of each over the last seconds. The tree
/// ranks by it, so one busy tick moves no row, and each row shows its load of now.
pub fn rows(processes: &[Process], steady: &[Load], view: &View) -> Vec<Row> {
    let filter = view.filter.to_lowercase();
    if view.flat || !filter.is_empty() {
        let mut list: Vec<&Process> = processes
            .iter()
            .filter(|p| {
                filter.is_empty()
                    || p.name.to_lowercase().contains(&filter)
                    || p.pid.to_string().contains(&filter)
            })
            .collect();
        list.sort_by(|a, b| compare(a, b, Load::of(a), Load::of(b), view.sort));
        return list
            .into_iter()
            .map(|process| Row {
                process: process.clone(),
                branch: String::new(),
                hidden: 0,
                load: Load::of(process),
                members: vec![(process.pid, process.start)],
            })
            .collect();
    }

    let index: HashMap<u32, usize> = processes
        .iter()
        .enumerate()
        .map(|(i, p)| (p.pid, i))
        .collect();
    let mut children = vec![Vec::new(); processes.len()];
    let mut roots = Vec::new();
    // The kernel, pid 0, starts the first process of the system. Every other process descends
    // from that one, so a row for it would only indent the whole tree.
    let first = |i: usize| processes[i].parent == Some(0);
    for (i, process) in processes.iter().enumerate() {
        match process.parent.and_then(|parent| index.get(&parent)) {
            Some(&parent) if first(parent) => roots.push(i),
            Some(&parent) if parent != i => children[parent].push(i),
            _ if first(i) => {}
            _ => roots.push(i),
        }
    }
    let mut totals = vec![None; processes.len()];
    for &root in &roots {
        subtree(root, steady, &children, &mut totals);
    }
    let total = |i: usize| totals[i].unwrap_or_default();
    let by_view = |a: &usize, b: &usize| {
        compare(
            &processes[*a],
            &processes[*b],
            total(*a),
            total(*b),
            view.sort,
        )
    };
    roots.sort_by(by_view);
    for list in &mut children {
        list.sort_by(by_view);
    }
    let tree = Tree {
        processes,
        children: &children,
        totals: &totals,
        toggled: &view.toggled,
    };
    let mut rows = Vec::with_capacity(processes.len());
    for &root in &roots {
        tree.walk(root, "", None, &mut rows);
    }
    rows
}

/// Orders two processes by the sort of the view, with the load that each one ranks by.
fn compare(a: &Process, b: &Process, a_load: Load, b_load: Load, sort: Sort) -> Ordering {
    let gpu = |load: Load| load.gpu.unwrap_or(0.0);
    let by_cpu = b_load.cpu.total_cmp(&a_load.cpu);
    let by_memory = b_load.memory.cmp(&a_load.memory);
    let order = match sort {
        Sort::Cpu => by_cpu.then(by_memory),
        Sort::Gpu => gpu(b_load).total_cmp(&gpu(a_load)).then(by_cpu),
        Sort::Memory => by_memory.then(by_cpu),
        Sort::Pid => Ordering::Equal,
        Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    };
    order.then(a.pid.cmp(&b.pid))
}

/// The load of a process and all its descendants, kept in `totals` so each is summed once.
fn subtree(i: usize, loads: &[Load], children: &[Vec<usize>], totals: &mut [Option<Load>]) -> Load {
    if let Some(total) = totals[i] {
        return total;
    }
    let total = children[i]
        .iter()
        .map(|&child| subtree(child, loads, children, totals))
        .fold(loads[i], Load::plus);
    totals[i] = Some(total);
    total
}

struct Tree<'a> {
    processes: &'a [Process],
    children: &'a [Vec<usize>],
    totals: &'a [Option<Load>],
    toggled: &'a HashSet<u32>,
}

impl Tree<'_> {
    /// Adds `i` and, unless its fold is shut, its descendants. `last` is `None` for a root,
    /// else whether `i` is the youngest of its siblings.
    fn walk(&self, i: usize, indent: &str, last: Option<bool>, rows: &mut Vec<Row>) {
        let (branch, below) = match last {
            None => (String::new(), String::new()),
            Some(true) => (format!("{indent}└─"), format!("{indent}  ")),
            Some(false) => (format!("{indent}├─"), format!("{indent}│ ")),
        };
        let process = &self.processes[i];
        let idle = self.totals[i].unwrap_or_default().idle();
        let shut = !self.children[i].is_empty() && idle != self.toggled.contains(&process.pid);
        let mut group = Vec::new();
        self.gather(i, &mut group);
        rows.push(Row {
            process: process.clone(),
            branch,
            hidden: if shut { group.len() - 1 } else { 0 },
            load: group
                .iter()
                .map(|&member| Load::of(&self.processes[member]))
                .fold(Load::default(), Load::plus),
            members: group
                .iter()
                .map(|&member| (self.processes[member].pid, self.processes[member].start))
                .collect(),
        });
        if shut {
            return;
        }
        let count = self.children[i].len();
        for (n, &child) in self.children[i].iter().enumerate() {
            self.walk(child, &below, Some(n + 1 == count), rows);
        }
    }

    /// Adds `i` and all its descendants to `group`.
    fn gather(&self, i: usize, group: &mut Vec<usize>) {
        group.push(i);
        for &child in &self.children[i] {
            self.gather(child, group);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: u32, parent: Option<u32>, cpu: f32) -> Process {
        Process {
            pid,
            parent,
            name: format!("p{pid}"),
            user: "dev".into(),
            cpu,
            gpu: Some(0.0),
            memory: 1,
            start: 0,
        }
    }

    /// The rows of a machine whose load has held still.
    fn rows(processes: &[Process], view: &View) -> Vec<Row> {
        let steady: Vec<Load> = processes.iter().map(Load::of).collect();
        super::rows(processes, &steady, view)
    }

    fn tree(processes: &[Process]) -> Vec<Row> {
        rows(processes, &View::default())
    }

    #[test]
    fn a_group_ranks_by_its_total_and_its_row_shows_it() {
        let mut helper = process(3, Some(2), 63.0);
        helper.gpu = Some(20.0);
        let rows = tree(&[process(1, None, 40.0), process(2, None, 3.0), helper]);
        assert_eq!(pids(&rows), vec![2, 3, 1]);
        assert_eq!(
            rows[0].load,
            Load {
                cpu: 66.0,
                gpu: Some(20.0),
                memory: 2
            }
        );
        assert_eq!(rows[0].members, vec![(2, 0), (3, 0)]);
        assert_eq!(rows[1].load.cpu, 63.0);
    }

    #[test]
    fn the_memory_sort_ranks_a_group_by_its_total() {
        let mut big = process(1, None, 0.0);
        big.memory = 5;
        let mut child = process(3, Some(2), 1.0);
        child.memory = 6;
        let view = View {
            sort: Sort::Memory,
            ..View::default()
        };
        assert_eq!(
            pids(&rows(&[big, process(2, None, 0.0), child], &view)),
            vec![2, 3, 1]
        );
    }

    #[test]
    fn the_rank_follows_the_steady_load_and_the_row_shows_the_load_now() {
        let now = [process(1, None, 90.0), process(2, None, 10.0)];
        let steady = [process(1, None, 5.0), process(2, None, 10.0)].map(|p| Load::of(&p));
        let rows = super::rows(&now, &steady, &View::default());
        assert_eq!(pids(&rows), vec![2, 1]);
        assert_eq!(rows[1].load.cpu, 90.0);
    }

    #[test]
    fn the_first_process_of_the_system_has_no_row_in_the_tree() {
        let processes = [
            process(1, Some(0), 0.3),
            process(5, Some(1), 2.0),
            process(6, Some(1), 9.0),
        ];
        assert_eq!(order(&tree(&processes)), vec![(6, ""), (5, "")]);
        let flat = View {
            flat: true,
            ..View::default()
        };
        assert_eq!(pids(&rows(&processes, &flat)), vec![6, 5, 1]);
    }

    #[test]
    fn a_flat_row_shows_the_process_alone() {
        let view = View {
            flat: true,
            ..View::default()
        };
        let rows = rows(&[process(1, None, 1.0), process(2, Some(1), 7.0)], &view);
        assert_eq!(rows[1].load.cpu, 1.0);
        assert_eq!(rows[1].members, vec![(1, 0)]);
    }

    fn order(rows: &[Row]) -> Vec<(u32, &str)> {
        rows.iter()
            .map(|r| (r.process.pid, r.branch.as_str()))
            .collect()
    }

    fn pids(rows: &[Row]) -> Vec<u32> {
        rows.iter().map(|r| r.process.pid).collect()
    }

    #[test]
    fn children_follow_their_parent_with_branches() {
        let rows = tree(&[
            process(1, None, 0.0),
            process(10, Some(1), 5.0),
            process(11, Some(1), 50.0),
            process(12, Some(10), 1.0),
        ]);
        assert_eq!(
            order(&rows),
            vec![(1, ""), (11, "├─"), (10, "└─"), (12, "  └─")]
        );
    }

    #[test]
    fn a_middle_child_continues_the_line_to_its_younger_siblings() {
        let rows = tree(&[
            process(1, None, 0.0),
            process(10, Some(1), 9.0),
            process(11, Some(1), 1.0),
            process(12, Some(10), 1.0),
        ]);
        assert_eq!(
            order(&rows),
            vec![(1, ""), (10, "├─"), (12, "│ └─"), (11, "└─")]
        );
    }

    #[test]
    fn a_process_whose_parent_is_missing_is_a_root() {
        let rows = tree(&[process(5, Some(999), 1.0), process(6, None, 2.0)]);
        assert_eq!(order(&rows), vec![(6, ""), (5, "")]);
    }

    #[test]
    fn a_process_that_names_itself_as_parent_is_a_root() {
        let rows = tree(&[process(0, Some(0), 1.0)]);
        assert_eq!(order(&rows), vec![(0, "")]);
    }

    #[test]
    fn an_idle_parent_of_a_busy_child_sorts_before_an_idle_parent_of_idle_children() {
        let rows = tree(&[
            process(1, None, 0.0),
            process(2, None, 0.0),
            process(3, Some(2), 80.0),
        ]);
        assert_eq!(order(&rows), vec![(2, ""), (3, "└─"), (1, "")]);
    }

    #[test]
    fn an_idle_subtree_folds_and_counts_what_it_hides() {
        let rows = tree(&[
            process(1, None, 0.0),
            process(2, Some(1), 0.0),
            process(3, Some(2), 0.0),
            process(4, None, 3.0),
        ]);
        assert_eq!(pids(&rows), vec![4, 1]);
        assert_eq!(rows[1].hidden, 2);
        assert_eq!(rows[0].hidden, 0);
    }

    #[test]
    fn a_subtree_that_uses_only_the_gpu_stays_open() {
        let mut child = process(2, Some(1), 0.0);
        child.gpu = Some(30.0);
        let rows = tree(&[process(1, None, 0.0), child]);
        assert_eq!(pids(&rows), vec![1, 2]);
        assert_eq!(rows[0].hidden, 0);
    }

    #[test]
    fn the_gpu_sort_lifts_an_idle_parent_of_a_child_on_the_gpu() {
        let mut child = process(3, Some(2), 0.0);
        child.gpu = Some(30.0);
        let view = View {
            sort: Sort::Gpu,
            ..View::default()
        };
        let rows = rows(
            &[process(1, None, 5.0), process(2, None, 0.0), child],
            &view,
        );
        assert_eq!(pids(&rows), vec![2, 3, 1]);
    }

    #[test]
    fn the_sort_cycle_puts_gpu_after_cpu_and_comes_back() {
        let mut sort = Sort::Cpu;
        let mut labels = Vec::new();
        for _ in 0..5 {
            labels.push(sort.label());
            sort = sort.next();
        }
        assert_eq!(labels, ["cpu ↓", "gpu ↓", "mem ↓", "pid ↑", "name ↑"]);
        assert_eq!(sort, Sort::Cpu);
    }

    #[test]
    fn a_toggled_pid_opens_an_idle_fold_and_shuts_a_busy_one() {
        let processes = [
            process(1, None, 0.0),
            process(2, Some(1), 0.0),
            process(3, None, 0.0),
            process(4, Some(3), 9.0),
        ];
        let view = View {
            toggled: HashSet::from([1, 3]),
            ..View::default()
        };
        let rows = rows(&processes, &view);
        assert_eq!(pids(&rows), vec![3, 1, 2]);
        assert_eq!(rows[0].hidden, 1);
    }

    #[test]
    fn a_flat_view_sorts_every_process_without_branches() {
        let view = View {
            flat: true,
            ..View::default()
        };
        let rows = rows(&[process(1, None, 1.0), process(2, Some(1), 7.0)], &view);
        assert_eq!(order(&rows), vec![(2, ""), (1, "")]);
    }

    #[test]
    fn each_sort_orders_its_own_column() {
        let mut a = process(3, None, 1.0);
        a.name = "beta".into();
        a.memory = 10;
        a.gpu = Some(50.0);
        let mut b = process(1, None, 5.0);
        b.name = "Alpha".into();
        b.memory = 30;
        let mut c = process(2, None, 9.0);
        c.name = "gamma".into();
        c.memory = 20;
        c.gpu = None;
        let all = [a, b, c];
        let sorted = |sort| {
            let view = View {
                sort,
                flat: true,
                ..View::default()
            };
            pids(&rows(&all, &view))
        };
        assert_eq!(sorted(Sort::Cpu), vec![2, 1, 3]);
        assert_eq!(sorted(Sort::Gpu), vec![3, 2, 1], "no reading counts as 0");
        assert_eq!(sorted(Sort::Memory), vec![1, 2, 3]);
        assert_eq!(sorted(Sort::Pid), vec![1, 2, 3]);
        assert_eq!(sorted(Sort::Name), vec![1, 3, 2]);
    }

    #[test]
    fn a_filter_lists_the_matches_by_name_or_pid_in_any_case() {
        let mut named = process(7, None, 1.0);
        named.name = "Ghostty".into();
        let processes = [named, process(1234, None, 2.0), process(9, None, 3.0)];
        let by = |filter: &str| {
            let view = View {
                filter: filter.into(),
                ..View::default()
            };
            pids(&rows(&processes, &view))
        };
        assert_eq!(by("ghost"), vec![7]);
        assert_eq!(by("123"), vec![1234]);
    }
}
