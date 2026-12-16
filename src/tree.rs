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

/// One line of the list: a process, the branch drawing before its name, and how many
/// descendants its fold hides.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub process: Process,
    pub branch: String,
    pub hidden: usize,
}

pub fn rows(processes: &[Process], view: &View) -> Vec<Row> {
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
    for (i, process) in processes.iter().enumerate() {
        match process.parent.and_then(|parent| index.get(&parent)) {
            Some(&parent) if parent != i => children[parent].push(i),
            _ => roots.push(i),
        }
    }
    let mut totals = vec![None; processes.len()];
    for &root in &roots {
        subtree(root, processes, &children, &mut totals);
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

/// The CPU and the GPU share of a process and all its descendants.
#[derive(Debug, Clone, Copy, Default)]
struct Load {
    cpu: f32,
    gpu: f32,
}

impl Load {
    fn of(process: &Process) -> Self {
        Self {
            cpu: process.cpu,
            gpu: gpu(process),
        }
    }

    fn idle(self) -> bool {
        self.cpu < IDLE && self.gpu < IDLE
    }
}

/// Orders two processes by the sort of the view. `a_total` and `b_total` are the load of each
/// whole subtree, which breaks a tie in CPU or GPU so an idle parent of busy children rises.
fn compare(a: &Process, b: &Process, a_total: Load, b_total: Load, sort: Sort) -> Ordering {
    match sort {
        Sort::Cpu => b
            .cpu
            .total_cmp(&a.cpu)
            .then(b_total.cpu.total_cmp(&a_total.cpu))
            .then(b.memory.cmp(&a.memory)),
        Sort::Gpu => gpu(b)
            .total_cmp(&gpu(a))
            .then(b_total.gpu.total_cmp(&a_total.gpu))
            .then(b.cpu.total_cmp(&a.cpu)),
        Sort::Memory => b.memory.cmp(&a.memory).then(b.cpu.total_cmp(&a.cpu)),
        Sort::Pid => a.pid.cmp(&b.pid),
        Sort::Name => a
            .name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.pid.cmp(&b.pid)),
    }
}

/// The GPU share of a process, with no reading as 0.
fn gpu(process: &Process) -> f32 {
    process.gpu.unwrap_or(0.0)
}

/// The load of a process and all its descendants, kept in `totals` so each is summed once.
fn subtree(
    i: usize,
    processes: &[Process],
    children: &[Vec<usize>],
    totals: &mut [Option<Load>],
) -> Load {
    if let Some(total) = totals[i] {
        return total;
    }
    let total = children[i]
        .iter()
        .map(|&child| subtree(child, processes, children, totals))
        .fold(Load::of(&processes[i]), |sum, load| Load {
            cpu: sum.cpu + load.cpu,
            gpu: sum.gpu + load.gpu,
        });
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
        rows.push(Row {
            process: process.clone(),
            branch,
            hidden: if shut { self.descendants(i) } else { 0 },
        });
        if shut {
            return;
        }
        let count = self.children[i].len();
        for (n, &child) in self.children[i].iter().enumerate() {
            self.walk(child, &below, Some(n + 1 == count), rows);
        }
    }

    fn descendants(&self, i: usize) -> usize {
        self.children[i]
            .iter()
            .map(|&child| 1 + self.descendants(child))
            .sum()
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

    fn tree(processes: &[Process]) -> Vec<Row> {
        rows(processes, &View::default())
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
