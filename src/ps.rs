//! Reads the processes that the system hides from a normal user.
//!
//! macOS gives sysinfo no parent, user, memory or CPU for about a quarter of the processes, such
//! as `WindowServer`. `/bin/ps` runs with root rights and reads them all. One run takes about
//! 50 ms, so it runs on its own thread and the screen never waits for it.

use std::collections::HashMap;
use std::process::Command;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::sample::{Process, printable};

/// Whether the system hides processes from sysinfo. Linux shows them all, so `ps` never runs there.
const HIDES: bool = cfg!(target_os = "macos");

/// The time between two runs of `ps`.
const EVERY: Duration = Duration::from_secs(2);

/// What `ps` gives for one process.
#[derive(Debug, Clone, PartialEq)]
struct Figures {
    parent: u32,
    user: String,
    memory: u64,
    /// The CPU time since the start, in hundredths of a second.
    time: u64,
    /// The path of the program.
    path: String,
}

#[derive(Debug)]
struct Snapshot {
    at: Instant,
    rows: HashMap<u32, Figures>,
}

#[derive(Debug)]
pub struct Reader {
    job: Option<JoinHandle<Option<Snapshot>>>,
    due: Instant,
    last: Option<Snapshot>,
    /// The share of one core that each process used between the last two snapshots.
    shares: HashMap<u32, f32>,
}

impl Reader {
    /// Waits for one run, so the first screen already has the parent of every process.
    pub fn new() -> Self {
        Self::with(if HIDES { run() } else { None })
    }

    fn with(last: Option<Snapshot>) -> Self {
        Self {
            job: None,
            due: Instant::now(),
            last,
            shares: HashMap::new(),
        }
    }

    /// Takes the result of a run that has ended, and starts the next one when it is due.
    pub fn poll(&mut self) {
        if let Some(job) = self.job.take_if(|job| job.is_finished()) {
            self.take(job.join().ok().flatten());
        }
        let now = Instant::now();
        if HIDES && self.job.is_none() && now >= self.due {
            self.due = now + EVERY;
            self.job = std::thread::Builder::new().spawn(run).ok();
        }
    }

    fn take(&mut self, next: Option<Snapshot>) {
        self.shares.clear();
        if let (Some(last), Some(next)) = (&self.last, &next) {
            let hundredths = next.at.duration_since(last.at).as_secs_f64() * 100.0;
            for (pid, figures) in &next.rows {
                // A process that was not in the last run has no time to compare with.
                if let Some(before) = last.rows.get(pid)
                    && hundredths > 0.0
                {
                    let used = figures.time.saturating_sub(before.time) as f64;
                    self.shares.insert(*pid, (used / hundredths * 100.0) as f32);
                }
            }
        }
        self.last = next;
    }

    /// Fills in a process that sysinfo could not read, which has 0 as its start.
    pub fn fill(&self, process: &mut Process) {
        if process.start != 0 {
            return;
        }
        let Some(figures) = self.last.as_ref().and_then(|s| s.rows.get(&process.pid)) else {
            return;
        };
        process.parent = Some(figures.parent);
        process.user.clone_from(&figures.user);
        process.memory = figures.memory;
        process.path.clone_from(&figures.path);
        process.cpu = self.shares.get(&process.pid).copied().unwrap_or(0.0);
    }
}

fn run() -> Option<Snapshot> {
    let at = Instant::now();
    let output = Command::new("/bin/ps")
        .args(["-axo", "pid=,ppid=,user=,rss=,time=,comm="])
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(Snapshot {
        at,
        rows: parse(&String::from_utf8_lossy(&output.stdout)),
    })
}

fn parse(text: &str) -> HashMap<u32, Figures> {
    text.lines().filter_map(parse_line).collect()
}

fn parse_line(line: &str) -> Option<(u32, Figures)> {
    // The path comes last, because it can hold spaces.
    let mut rest = line;
    let mut words = std::iter::from_fn(|| {
        let (word, after) = rest.trim_start().split_once(' ')?;
        rest = after;
        Some(word)
    });
    let pid = words.next()?.parse().ok()?;
    let parent = words.next()?.parse().ok()?;
    let user = printable(words.next()?);
    let memory = words.next()?.parse::<u64>().ok()? * 1_024;
    let time = hundredths(words.next()?)?;
    let path = printable(rest.trim());
    Some((
        pid,
        Figures {
            parent,
            user,
            memory,
            time,
            path,
        },
    ))
}

/// A `ps` time, `minutes:seconds` or `hours:minutes:seconds`, in hundredths of a second.
fn hundredths(text: &str) -> Option<u64> {
    let (rest, seconds) = text.rsplit_once(':')?;
    let mut minutes = 0;
    for part in rest.split(':') {
        minutes = minutes * 60 + part.parse::<u64>().ok()?;
    }
    let seconds: f64 = seconds.parse().ok()?;
    Some(minutes * 6_000 + (seconds * 100.0).round() as u64)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;
    use crate::app::tests::process;

    /// Three lines of `ps -axo pid=,ppid=,user=,rss=,time=,comm=`, 2026-12-16.
    const SAMPLE: &str = "    1     0 root              18880  24:12.36 /sbin/launchd
  416     1 _windowserver     62256 1342:02.06 /System/Library/PrivateFrameworks/SkyLight.framework/Resources/WindowServer
  709     1 dev              614000   0:42.76 /Applications/Brave Browser.app/Contents/MacOS/Brave Browser
";

    fn snapshot(at: Instant, text: &str) -> Snapshot {
        Snapshot {
            at,
            rows: parse(text),
        }
    }

    fn hidden(pid: u32) -> Process {
        let mut hidden = process(pid, None, 0.0);
        hidden.user = String::new();
        hidden.memory = 0;
        hidden
    }

    #[test]
    fn parse_reads_every_process() {
        let rows = parse(SAMPLE);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.get(&416),
            Some(&Figures {
                parent: 1,
                user: "_windowserver".into(),
                memory: 62_256 * 1_024,
                time: (1_342 * 60 + 2) * 100 + 6,
                path: "/System/Library/PrivateFrameworks/SkyLight.framework/Resources/WindowServer"
                    .into(),
            })
        );
        assert_eq!(
            rows.get(&709).map(|f| f.path.as_str()),
            Some("/Applications/Brave Browser.app/Contents/MacOS/Brave Browser")
        );
    }

    #[test]
    fn a_time_can_carry_hours() {
        assert_eq!(hundredths("0:42.76"), Some(4_276));
        assert_eq!(hundredths("1:02:03"), Some(3_723 * 100));
        assert_eq!(hundredths("soon"), None);
    }

    #[test]
    fn a_hidden_process_gets_its_parent_user_memory_and_cpu() {
        let start = Instant::now();
        let mut reader = Reader::with(Some(snapshot(start, SAMPLE)));
        let later = SAMPLE.replace("1342:02.06", "1342:02.66");
        reader.take(Some(snapshot(start + EVERY, &later)));
        let mut server = hidden(416);
        reader.fill(&mut server);
        assert_eq!(server.parent, Some(1));
        assert_eq!(server.user, "_windowserver");
        assert!(server.path.ends_with("/WindowServer"));
        assert_eq!(server.memory, 62_256 * 1_024);
        assert!((server.cpu - 30.0).abs() < 0.01, "{}", server.cpu);
    }

    #[test]
    fn a_process_that_sysinfo_reads_keeps_its_own_figures() {
        let reader = Reader::with(Some(snapshot(Instant::now(), SAMPLE)));
        let mut seen = process(709, Some(5), 7.0);
        seen.start = 9;
        let before = seen.clone();
        reader.fill(&mut seen);
        assert_eq!(seen, before);
    }

    #[test]
    fn a_process_that_is_new_to_ps_has_no_share_yet() {
        let start = Instant::now();
        let mut reader = Reader::with(Some(snapshot(start, "")));
        reader.take(Some(snapshot(start + EVERY, SAMPLE)));
        let mut server = hidden(416);
        reader.fill(&mut server);
        assert_eq!(server.cpu, 0.0);
        assert!(server.memory > 0);
    }

    #[test]
    fn a_failed_run_drops_the_old_figures() {
        let mut reader = Reader::with(Some(snapshot(Instant::now(), SAMPLE)));
        reader.take(None);
        let mut server = hidden(416);
        reader.fill(&mut server);
        assert_eq!(server, hidden(416));
    }
}
