//! Orders the processes for the proc panel: as a tree or as a flat list, sorted and filtered. The
//! tree ranks each group by its total, folds the quiet ones and limits the children of the rest.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use crate::sample::Process;

/// A process under this share of one core counts as idle, and its row draws no sparkline.
pub const IDLE: f32 = 0.05;

/// The share of one core or of the GPU that earns a process or a group a row of its own. Smaller
/// ones share a line, or a group with many small children would fill the screen.
const BUSY: f32 = 1.0;

/// When the rows sort by memory, a group that holds less than this counts as quiet.
const LIGHT: u64 = 100 << 20;

/// How many children a group shows before the rest share one line.
const CHILDREN: usize = 5;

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
    /// The rows that the reader opened or shut against the default.
    pub toggled: HashSet<Key>,
}

/// What a row stands for. It stays the same when the order changes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Process(u32),
    /// The children of a group past the first ones.
    More(Box<Key>),
    /// The quiet groups of the top level.
    Rest,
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

    fn quiet(self, sort: Sort) -> bool {
        match sort {
            Sort::Memory => self.memory < LIGHT,
            _ => self.cpu < BUSY && self.gpu.unwrap_or(0.0) < BUSY,
        }
    }
}

/// One line of the list: a process with its group, or a line that stands for several groups.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: Key,
    /// `None` on a line that stands for several groups.
    pub process: Option<Process>,
    /// The name of the process, with the idle parents that lead only to it before it.
    pub name: String,
    /// The lines of the tree before the name.
    pub branch: String,
    /// The process and its descendants, without the parents in `name`.
    pub count: usize,
    /// The load of the whole group in the tree, of the process alone in a flat list.
    pub load: Load,
    /// The pid and the start time of each process that `load` counts. Empty on the line that
    /// shuts a group again.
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
                key: Key::Process(process.pid),
                process: Some(process.clone()),
                name: process.name.clone(),
                branch: String::new(),
                count: 1,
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
        steady,
        children: &children,
        totals: &totals,
        view,
    };
    let mut rows = Vec::new();
    tree.top(&roots, &mut rows);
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
    steady: &'a [Load],
    children: &'a [Vec<usize>],
    totals: &'a [Option<Load>],
    view: &'a View,
}

impl Tree<'_> {
    /// Adds the groups of the top level: every busy one, then one line for the quiet ones.
    fn top(&self, roots: &[usize], rows: &mut Vec<Row>) {
        let busy = self.busy(roots);
        self.list(roots, &busy, &Key::Rest, None, rows);
    }

    /// Adds the children of `key` under it, unless the group is shut.
    fn below(&self, children: &[usize], key: &Key, indent: &str, rows: &mut Vec<Row>) {
        let mut first = self.busy(children);
        if first.is_empty() == self.view.toggled.contains(key) {
            // The reader opened a quiet group, so its first children show although none is busy.
            if first.is_empty() {
                first = children.to_vec();
            }
            first.truncate(CHILDREN);
            let more = Key::More(Box::new(key.clone()));
            self.list(children, &first, &more, Some(indent), rows);
        }
    }

    /// Adds the `first` of `all`, and the line `more` that stands for the others. `indent` is
    /// `None` at the top level, which draws no branches.
    fn list(
        &self,
        all: &[usize],
        first: &[usize],
        more: &Key,
        indent: Option<&str>,
        rows: &mut Vec<Row>,
    ) {
        let rest: Vec<usize> = all.iter().copied().filter(|i| !first.contains(i)).collect();
        // A lone quiet group takes one row, the same as the line that would stand for it.
        let spare = match rest[..] {
            [one] => self.total(one).quiet(self.view.sort),
            _ => rest.is_empty(),
        };
        let open = self.view.toggled.contains(more);
        let shown = if spare || open || first.is_empty() {
            all
        } else {
            first
        };
        let line = !spare && !first.is_empty();
        for (n, &i) in shown.iter().enumerate() {
            let last = n + 1 == shown.len() && !line;
            self.walk(i, indent.map(|indent| (indent, last)), rows);
        }
        if !line {
            return;
        }
        let branch = indent.map_or_else(String::new, |indent| format!("{indent}└─"));
        let group = if open { Vec::new() } else { self.group(&rest) };
        let name = if open {
            "− fewer".to_owned()
        } else {
            format!("+{} more", group.len())
        };
        rows.push(self.row(more.clone(), None, name, branch, 1, &group));
    }

    /// Adds the process `i` with its group. `place` is the indent of its siblings and whether
    /// it is the last of them, or `None` at the top level.
    fn walk(&self, mut i: usize, place: Option<(&str, bool)>, rows: &mut Vec<Row>) {
        let (branch, below) = match place {
            None => (String::new(), String::new()),
            Some((indent, true)) => (format!("{indent}└─"), format!("{indent}  ")),
            Some((indent, false)) => (format!("{indent}├─"), format!("{indent}│ ")),
        };
        let group = self.group(&[i]);
        let mut name = self.processes[i].name.clone();
        let mut parents = 0;
        while let [only] = self.children[i][..]
            && self.steady[i].quiet(self.view.sort)
            && !self.total(only).quiet(self.view.sort)
        {
            i = only;
            parents += 1;
            name = format!("{name} › {}", self.processes[i].name);
        }
        let process = &self.processes[i];
        let key = Key::Process(process.pid);
        let count = group.len() - parents;
        rows.push(self.row(
            key.clone(),
            Some(process.clone()),
            name,
            branch,
            count,
            &group,
        ));
        self.below(&self.children[i], &key, &below, rows);
    }

    fn row(
        &self,
        key: Key,
        process: Option<Process>,
        name: String,
        branch: String,
        count: usize,
        group: &[usize],
    ) -> Row {
        let members = group.iter().map(|&i| &self.processes[i]);
        Row {
            key,
            process,
            name,
            branch,
            count,
            load: members
                .clone()
                .map(Load::of)
                .fold(Load::default(), Load::plus),
            members: members.map(|p| (p.pid, p.start)).collect(),
        }
    }

    fn total(&self, i: usize) -> Load {
        self.totals[i].unwrap_or_default()
    }

    fn busy(&self, groups: &[usize]) -> Vec<usize> {
        groups
            .iter()
            .copied()
            .filter(|&i| !self.total(i).quiet(self.view.sort))
            .collect()
    }

    /// `roots` and all their descendants.
    fn group(&self, roots: &[usize]) -> Vec<usize> {
        let mut group = roots.to_vec();
        let mut next = 0;
        while let Some(&i) = group.get(next) {
            group.extend(&self.children[i]);
            next += 1;
        }
        group
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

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
        big.memory = 2 * LIGHT;
        let mut child = process(3, Some(2), 1.0);
        child.memory = 3 * LIGHT;
        let mut parent = process(2, None, 0.0);
        parent.memory = LIGHT;
        let view = View {
            sort: Sort::Memory,
            ..View::default()
        };
        assert_eq!(pids(&rows(&[big, parent, child], &view)), vec![2, 3, 1]);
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
            .filter_map(|r| Some((r.process.as_ref()?.pid, r.branch.as_str())))
            .collect()
    }

    fn pids(rows: &[Row]) -> Vec<u32> {
        order(rows).into_iter().map(|(pid, _)| pid).collect()
    }

    fn names(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    /// Pid 1 with `busy` children that use CPU, the highest pid the most, and `idle` ones.
    fn family(busy: u32, idle: u32) -> Vec<Process> {
        let child = |n: u32| {
            let cpu = if n < busy { (n + 1) as f32 } else { 0.0 };
            process(10 + n, Some(1), cpu)
        };
        std::iter::once(process(1, None, 1.0))
            .chain((0..busy + idle).map(child))
            .collect()
    }

    fn toggled(keys: impl IntoIterator<Item = Key>) -> View {
        View {
            toggled: keys.into_iter().collect(),
            ..View::default()
        }
    }

    #[test]
    fn a_parent_shows_its_five_busiest_children_and_the_sum_of_the_rest() {
        let rows = tree(&family(7, 3));
        assert_eq!(
            names(&rows),
            ["p1", "p16", "p15", "p14", "p13", "p12", "+5 more"]
        );
        let more = rows.last().unwrap();
        assert_eq!((more.load.cpu, more.load.memory), (3.0, 5));
        assert_eq!(more.branch, "└─");
        assert_eq!(more.process, None);
        assert_eq!(rows[0].count, 11);
    }

    #[test]
    fn a_group_of_small_children_stays_shut() {
        let mut processes = vec![process(1, None, 9.0)];
        processes.extend((2..6).map(|n| process(n, Some(1), 0.9)));
        let rows = tree(&processes);
        assert_eq!(names(&rows), ["p1"]);
        assert_eq!(rows[0].count, 5);
    }

    #[test]
    fn the_more_line_opens_the_rest_and_closes_it_again() {
        let more = Key::More(Box::new(Key::Process(1)));
        assert_eq!(tree(&family(7, 3)).last().unwrap().key, more);
        let rows = rows(&family(7, 3), &toggled([more.clone()]));
        assert_eq!(rows.len(), 12);
        let last = rows.last().unwrap();
        assert_eq!((last.name.as_str(), &last.key), ("− fewer", &more));
        assert!(last.members.is_empty());
    }

    #[test]
    fn one_idle_child_takes_the_line_that_would_count_it() {
        assert_eq!(names(&tree(&family(2, 1))), ["p1", "p11", "p10", "p12"]);
    }

    #[test]
    fn the_top_level_shows_every_busy_group_and_counts_the_idle_ones() {
        let mut processes: Vec<Process> = (1..=8).map(|n| process(n, None, n as f32)).collect();
        processes.extend((20..24).map(|n| process(n, None, 0.0)));
        let shown = tree(&processes);
        assert_eq!(shown.len(), 9);
        let rest = shown.last().unwrap();
        assert_eq!((rest.name.as_str(), &rest.key), ("+4 more", &Key::Rest));
        assert_eq!(rows(&processes, &toggled([Key::Rest])).len(), 13);
    }

    #[test]
    fn a_chain_of_idle_parents_takes_one_row() {
        let rows = tree(&[
            process(1, None, 2.0),
            process(2, Some(1), 0.0),
            process(3, Some(2), 0.0),
            process(4, Some(3), 9.0),
            process(5, Some(4), 0.0),
        ]);
        assert_eq!(names(&rows), ["p1", "p2 › p3 › p4"]);
        assert_eq!(rows[1].key, Key::Process(4));
        assert_eq!(
            rows[1].count, 2,
            "p4 and its child, not the parents in the name"
        );
        assert_eq!(rows[1].members.len(), 4);
    }

    #[test]
    fn an_idle_group_opens_by_hand() {
        let rows = rows(&family(0, 3), &toggled([Key::Process(1)]));
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn the_memory_sort_keeps_an_idle_group_that_holds_much_memory() {
        let mut idle = process(2, None, 0.0);
        idle.memory = LIGHT;
        let small = (5..8).map(|n| process(n, None, 1.0));
        let processes: Vec<Process> = std::iter::once(idle).chain(small).collect();
        let view = View {
            sort: Sort::Memory,
            ..View::default()
        };
        assert_eq!(names(&rows(&processes, &view)), ["p2", "+3 more"]);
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
            process(2, None, 1.0),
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
        assert_eq!(rows[1].count, 3);
        assert_eq!(rows[0].count, 1);
    }

    #[test]
    fn a_subtree_that_uses_only_the_gpu_stays_open() {
        let mut child = process(2, Some(1), 0.0);
        child.gpu = Some(30.0);
        let rows = tree(&[process(1, None, 1.0), child]);
        assert_eq!(pids(&rows), vec![1, 2]);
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
            &[process(1, None, 5.0), process(2, None, 1.0), child],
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
            process(3, None, 1.0),
            process(4, Some(3), 9.0),
        ];
        let rows = rows(&processes, &toggled([Key::Process(1), Key::Process(3)]));
        assert_eq!(pids(&rows), vec![3, 1, 2]);
        assert_eq!(rows[0].count, 2);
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
