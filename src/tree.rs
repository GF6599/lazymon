//! Orders the processes as a tree: each child under its parent, siblings by CPU.

use std::cmp::Ordering;
use std::collections::HashMap;

use crate::sample::Process;

/// One line of the tree: a process and the branch drawing before its name.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub process: Process,
    pub branch: String,
}

/// Flattens `processes` depth first. A process whose parent is not in the list is a root.
/// Siblings sort by their own CPU, then by the CPU of their whole subtree, then by memory, so
/// a busy process and the idle parent of busy children both rise to the top.
pub fn rows(processes: &[Process]) -> Vec<Row> {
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
    let by_load = |a: &usize, b: &usize| -> Ordering {
        let (pa, pb) = (&processes[*a], &processes[*b]);
        pb.cpu
            .total_cmp(&pa.cpu)
            .then(
                totals[*b]
                    .unwrap_or(0.0)
                    .total_cmp(&totals[*a].unwrap_or(0.0)),
            )
            .then(pb.memory.cmp(&pa.memory))
    };
    roots.sort_by(by_load);
    for list in &mut children {
        list.sort_by(by_load);
    }
    let mut rows = Vec::with_capacity(processes.len());
    for &root in &roots {
        walk(root, "", None, processes, &children, &mut rows);
    }
    rows
}

/// The CPU of a process and all its descendants, kept in `totals` so each is summed once.
fn subtree(
    i: usize,
    processes: &[Process],
    children: &[Vec<usize>],
    totals: &mut [Option<f32>],
) -> f32 {
    if let Some(total) = totals[i] {
        return total;
    }
    let total = processes[i].cpu
        + children[i]
            .iter()
            .map(|&child| subtree(child, processes, children, totals))
            .sum::<f32>();
    totals[i] = Some(total);
    total
}

/// Adds `i` and its descendants. `last` is `None` for a root, else whether `i` is the youngest.
fn walk(
    i: usize,
    indent: &str,
    last: Option<bool>,
    processes: &[Process],
    children: &[Vec<usize>],
    rows: &mut Vec<Row>,
) {
    let (branch, below) = match last {
        None => (String::new(), String::new()),
        Some(true) => (format!("{indent}└─"), format!("{indent}  ")),
        Some(false) => (format!("{indent}├─"), format!("{indent}│ ")),
    };
    rows.push(Row {
        process: processes[i].clone(),
        branch,
    });
    let count = children[i].len();
    for (n, &child) in children[i].iter().enumerate() {
        walk(
            child,
            &below,
            Some(n + 1 == count),
            processes,
            children,
            rows,
        );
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
            memory: 1,
        }
    }

    fn order(rows: &[Row]) -> Vec<(u32, &str)> {
        rows.iter()
            .map(|r| (r.process.pid, r.branch.as_str()))
            .collect()
    }

    #[test]
    fn children_follow_their_parent_with_branches() {
        let rows = rows(&[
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
        let rows = rows(&[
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
        let rows = rows(&[process(5, Some(999), 1.0), process(6, None, 2.0)]);
        assert_eq!(order(&rows), vec![(6, ""), (5, "")]);
    }

    #[test]
    fn a_process_that_names_itself_as_parent_is_a_root() {
        let rows = rows(&[process(0, Some(0), 1.0)]);
        assert_eq!(order(&rows), vec![(0, "")]);
    }

    #[test]
    fn an_idle_parent_of_a_busy_child_sorts_before_an_idle_parent_of_idle_children() {
        let rows = rows(&[
            process(1, None, 0.0),
            process(2, None, 0.0),
            process(3, Some(2), 80.0),
        ]);
        assert_eq!(order(&rows), vec![(2, ""), (3, "└─"), (1, "")]);
    }
}
