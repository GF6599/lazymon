//! Reads the machine once per tick and keeps the history that the graphs draw.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, DiskRefreshKind, Disks, MemoryRefreshKind, Networks, ProcessRefreshKind,
    ProcessesToUpdate, System, UpdateKind, Users,
};

/// The volume that holds the user's files on macOS. The root volume beside it is the sealed
/// system, which stays nearly empty, so the disk panel follows this one where it exists.
const DATA_VOLUME: &str = "/System/Volumes/Data";

/// The parent of a process that sysinfo gives none. On Linux that is a child of the kernel, such
/// as `systemd`. On macOS the system hides the parent, and `ps` gives it later.
const KERNEL: Option<u32> = if cfg!(target_os = "linux") {
    Some(0)
} else {
    None
};

/// How many samples the history keeps. A graph draws one sample per braille dot column, two per
/// cell, so this covers a graph 512 cells wide, about 4 minutes at the 500 ms tick.
pub const HISTORY: usize = 1024;

/// The figures that the graphs draw over time. A rate is in bytes per second.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sample {
    /// The use of each core, 0 to 100.
    pub cores: Vec<f32>,
    /// The use of the whole CPU, 0 to 100.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    /// Received over every link but the loopback.
    pub net_rx: u64,
    /// Sent over every link but the loopback.
    pub net_tx: u64,
    pub disk_read: u64,
    pub disk_write: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    /// `None` where the system gives no GPU figures.
    pub gpu: Option<crate::gpu::Gpu>,
}

/// One process. `cpu` is the share of one core, so a process on four busy cores reads 400.
#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub user: String,
    /// The path of the program, empty where the system gives none.
    pub path: String,
    pub cpu: f32,
    /// The share of the GPU, 0 to 100 and more when work on several queues overlaps. `None`
    /// where the system gives no GPU time per process.
    pub gpu: Option<f32>,
    pub memory: u64,
    /// Seconds from the epoch to the start. With the pid it names one process, because the
    /// system gives the pid of an ended process to a new one.
    pub start: u64,
}

/// What the detail pane shows of one process beyond its row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Detail {
    /// The command line. Empty where the system hides another user's command.
    pub command: String,
    /// Such as `Sleeping` or `Runnable`.
    pub state: String,
    /// Seconds since the process started. `None` where the system hides the start.
    pub run_time: Option<u64>,
    /// The CPU time the process used, in milliseconds. `None` where the system hides it.
    pub cpu_time: Option<u64>,
    pub threads: Option<u32>,
}

/// Everything one tick reads.
#[derive(Debug, Clone)]
pub struct Reading {
    pub sample: Sample,
    pub processes: Vec<Process>,
    /// Seconds since boot, when the system reports it.
    pub uptime: Option<u64>,
    /// The 1, 5 and 15 minute load averages, when the system reports them.
    pub load: Option<[f64; 3]>,
}

#[derive(Debug)]
pub struct History {
    samples: VecDeque<Sample>,
    capacity: usize,
}

impl History {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: VecDeque::new(),
            capacity,
        }
    }

    pub fn push(&mut self, sample: Sample) {
        if self.samples.len() == self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Sample> + ExactSizeIterator {
        self.samples.iter()
    }
}

#[derive(Debug)]
pub struct Sampler {
    system: System,
    users: Users,
    networks: Networks,
    disks: Disks,
    /// The mount point of the disk that the disk panel follows.
    disk: PathBuf,
    disk_name: String,
    cpu_name: String,
    /// The GPU time of each process at the last reading, from [`crate::gpu::times`].
    gpu_times: Option<HashMap<u32, u64>>,
    ps: crate::ps::Reader,
    last: Instant,
}

/// `text` with each control character as `?`. A process picks its own name, so a name could
/// hold an escape sequence that the terminal would run instead of showing.
pub fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// The threads of `pid`. Linux lists them in a folder. macOS shows them through `ps` only.
fn threads(pid: u32) -> Option<u32> {
    if cfg!(target_os = "linux") {
        let threads = std::fs::read_dir(format!("/proc/{pid}/task")).ok()?;
        return u32::try_from(threads.count()).ok();
    }
    let output = Command::new("/bin/ps")
        .args(["-M", "-o", "pid=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    parse_threads(&String::from_utf8_lossy(&output.stdout), pid)
}

/// The threads in `ps -M -o pid=` output, where each thread line ends in the pid.
fn parse_threads(text: &str, pid: u32) -> Option<u32> {
    let pid = pid.to_string();
    let count = text
        .lines()
        .filter(|line| line.split_whitespace().last() == Some(pid.as_str()))
        .count();
    u32::try_from(count).ok().filter(|n| *n > 0)
}

/// The base of every process refresh. On Linux sysinfo lists each thread as a process unless told
/// not to, and its CPU would count twice.
fn no_threads() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing().without_tasks()
}

/// Bytes counted over `elapsed` as bytes per second.
fn rate(bytes: u64, elapsed: Duration) -> u64 {
    let seconds = elapsed.as_secs_f64();
    if seconds <= 0.0 {
        0
    } else {
        (bytes as f64 / seconds).round() as u64
    }
}

impl Sampler {
    /// Starts the CPU counters, so that the first [`Sampler::read`] after one tick has a usage.
    pub fn new() -> Result<Self, sysinfo::Error> {
        let mut system = System::new()?;
        system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        let cpu_name = system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().trim().to_owned())
            // An ARM machine on Linux can give no name, such as a virtual one.
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| std::env::consts::ARCH.to_owned());
        let disks = Disks::new_with_refreshed_list_specifics(
            DiskRefreshKind::nothing().with_storage().with_io_usage(),
        )?;
        let main = disks
            .iter()
            .find(|d| d.mount_point() == Path::new(DATA_VOLUME))
            .or_else(|| disks.iter().find(|d| d.mount_point() == Path::new("/")));
        let disk = main.map_or_else(|| PathBuf::from("/"), |d| d.mount_point().to_owned());
        let disk_name = main
            .map(|d| printable(&d.name().to_string_lossy()))
            .unwrap_or_default();
        Ok(Self {
            system,
            users: Users::new_with_refreshed_list()?,
            networks: Networks::new_with_refreshed_list()?,
            disks,
            disk,
            disk_name,
            cpu_name,
            gpu_times: crate::gpu::times(),
            ps: crate::ps::Reader::new(),
            last: Instant::now(),
        })
    }

    pub fn cpu_name(&self) -> &str {
        &self.cpu_name
    }

    /// Whether the process `pid` that started at `start` still runs. It reads that one process
    /// again, so a pid that a new process took since the last reading answers false.
    pub fn is_running(&mut self, pid: u32, start: u64) -> bool {
        if start == 0 {
            return false;
        }
        let pid = sysinfo::Pid::from_u32(pid);
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            no_threads(),
        );
        self.system
            .process(pid)
            .is_some_and(|p| p.start_time() == start)
    }

    /// The detail of the process `pid` that started at `start`, or `None` when it ended.
    pub fn detail(&mut self, pid: u32, start: u64) -> Option<Detail> {
        let id = sysinfo::Pid::from_u32(pid);
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[id]),
            true,
            no_threads().with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let process = self
            .system
            .process(id)
            .filter(|p| p.start_time() == start)?;
        // The system hides the task of another user's process, so its start reads as 0, 1970.
        let hidden = start == 0;
        let command = process
            .cmd()
            .iter()
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ");
        Some(Detail {
            command: printable(&command),
            state: process.status().to_string(),
            run_time: (!hidden).then(|| process.run_time()),
            cpu_time: (!hidden).then(|| process.accumulated_cpu_time()),
            threads: threads(pid),
        })
    }

    /// The name of the volume that the disk panel follows, such as `Macintosh HD - Data`.
    pub fn disk_name(&self) -> &str {
        &self.disk_name
    }

    pub fn read(&mut self) -> Reading {
        let now = Instant::now();
        let elapsed = now - self.last;
        self.last = now;
        self.networks.refresh(true);
        let (received, sent) = self
            .networks
            .iter()
            .filter(|(name, _)| !name.to_string_lossy().starts_with("lo"))
            .fold((0, 0), |(rx, tx), (_, data)| {
                (rx + data.received(), tx + data.transmitted())
            });
        self.disks.refresh_specifics(
            true,
            DiskRefreshKind::nothing().with_storage().with_io_usage(),
        );
        let disk = self.disks.iter().find(|d| d.mount_point() == self.disk);
        let usage = disk.map(|d| d.usage()).unwrap_or_default();
        let (disk_total, disk_free) =
            disk.map_or((0, 0), |d| (d.total_space(), d.available_space()));
        let gpu_times = crate::gpu::times();
        // With no earlier times, the whole time of each process would count as this tick.
        let gpu_shares = gpu_times.as_ref().map(|now| {
            self.gpu_times
                .as_ref()
                .map(|before| crate::gpu::shares(now, before, elapsed))
                .unwrap_or_default()
        });
        self.gpu_times = gpu_times;
        self.ps.poll();
        let system = &mut self.system;
        system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            no_threads()
                .with_cpu()
                .with_memory()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        let processes = system
            .processes()
            .values()
            .map(|p| {
                let mut process = Process {
                    pid: p.pid().as_u32(),
                    parent: p.parent().map(|parent| parent.as_u32()).or(KERNEL),
                    name: printable(&p.name().to_string_lossy()),
                    // A user created after start has no name in the list, so it shows its number.
                    user: p.user_id().map_or_else(String::new, |id| {
                        self.users
                            .get_user_by_id(id)
                            .map_or_else(|| (**id).to_string(), |user| printable(user.name()))
                    }),
                    path: p
                        .exe()
                        .map_or_else(String::new, |exe| printable(&exe.to_string_lossy())),
                    cpu: p.cpu_usage(),
                    gpu: gpu_shares
                        .as_ref()
                        .map(|shares| shares.get(&p.pid().as_u32()).copied().unwrap_or(0.0)),
                    memory: p.memory(),
                    start: p.start_time(),
                };
                self.ps.fill(&mut process);
                process
            })
            .collect();
        Reading {
            sample: Sample {
                cores: system
                    .cpus()
                    .iter()
                    .map(|cpu| cpu.usage().clamp(0.0, 100.0))
                    .collect(),
                cpu: system.global_cpu_usage().clamp(0.0, 100.0),
                mem_used: system.used_memory(),
                mem_total: system.total_memory(),
                swap_used: system.used_swap(),
                swap_total: system.total_swap(),
                net_rx: rate(received, elapsed),
                net_tx: rate(sent, elapsed),
                disk_read: rate(usage.read_bytes, elapsed),
                disk_write: rate(usage.written_bytes, elapsed),
                disk_used: disk_total.saturating_sub(disk_free),
                disk_total,
                gpu: crate::gpu::read(),
            },
            processes,
            uptime: System::uptime().ok(),
            load: System::load_average()
                .ok()
                .map(|load| [load.one, load.five, load.fifteen]),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    fn read_after_one_interval() -> Reading {
        let mut sampler = Sampler::new().unwrap();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        sampler.read()
    }

    #[test]
    fn a_reading_has_one_usage_per_core_in_range() {
        let reading = read_after_one_interval();
        let cores = std::thread::available_parallelism().unwrap().get();
        assert_eq!(reading.sample.cores.len(), cores);
        for usage in &reading.sample.cores {
            assert!((0.0..=100.0).contains(usage), "{usage}");
        }
        assert!((0.0..=100.0).contains(&reading.sample.cpu));
    }

    #[test]
    fn a_reading_has_memory_used_within_the_total() {
        let sample = read_after_one_interval().sample;
        assert!(sample.mem_used > 0);
        assert!(sample.mem_used <= sample.mem_total);
        assert!(sample.swap_used <= sample.swap_total);
    }

    #[test]
    fn a_reading_lists_this_test_process_with_its_parent_and_user() {
        let reading = read_after_one_interval();
        let me = reading
            .processes
            .iter()
            .find(|p| p.pid == std::process::id())
            .expect("this process");
        assert!(me.memory > 0);
        assert!(me.parent.is_some());
        assert!(!me.user.is_empty());
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn a_reading_gives_each_process_a_gpu_share_on_apple_silicon() {
        if crate::gpu::tests::skips_a_virtual_mac() {
            return;
        }
        let reading = read_after_one_interval();
        for process in &reading.processes {
            let share = process.gpu.expect("a GPU share");
            assert!(share >= 0.0, "{}: {share}", process.name);
        }
    }

    #[test]
    fn the_detail_of_this_test_process_has_its_command_and_threads() {
        let _second = parked_thread();
        let mut sampler = Sampler::new().unwrap();
        let me = sampler
            .read()
            .processes
            .into_iter()
            .find(|p| p.pid == std::process::id())
            .unwrap();
        let detail = sampler.detail(me.pid, me.start).expect("a detail");
        assert!(detail.command.contains("lazymon"), "{}", detail.command);
        assert!(!detail.state.is_empty());
        assert!(detail.threads.unwrap() >= 2);
        assert!(sampler.detail(me.pid, me.start + 1).is_none());
    }

    #[test]
    fn a_process_whose_start_the_system_hides_has_no_run_time_or_cpu_time() {
        let mut sampler = Sampler::new().unwrap();
        let launchd = sampler
            .read()
            .processes
            .into_iter()
            .find(|p| p.pid == 1)
            .expect("launchd");
        let detail = sampler.detail(1, launchd.start).expect("a detail");
        // A normal user cannot read the task of launchd, so its start reads as 0.
        if launchd.start == 0 {
            assert_eq!((detail.run_time, detail.cpu_time), (None, None));
        } else {
            assert!(detail.run_time.is_some());
        }
    }

    #[test]
    fn threads_counts_the_lines_that_end_in_the_pid() {
        let listing = "USER   PID   TT   %CPU STAT PRI     STIME     UTIME COMMAND      \n\
            root     1   ??    0.0 S    31T   0:00.10   0:00.00 /sbin/l     1\n\
                     1         0.0 S    37T   0:00.01   0:00.01             1\n\
            a name with a line break 1x\n";
        assert_eq!(parse_threads(listing, 1), Some(2));
        assert_eq!(parse_threads("", 1), None);
    }

    /// A thread that lives until the test drops the sender.
    fn parked_thread() -> std::sync::mpsc::Sender<()> {
        let (sender, receiver) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || receiver.recv());
        sender
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_reading_lists_no_thread_as_a_process() {
        let _second = parked_thread();
        let threads: Vec<u32> = std::fs::read_dir("/proc/self/task")
            .unwrap()
            .filter_map(|entry| entry.unwrap().file_name().to_str()?.parse().ok())
            .filter(|thread| *thread != std::process::id())
            .collect();
        assert!(!threads.is_empty());
        let reading = read_after_one_interval();
        let listed = |pid: &u32| reading.processes.iter().any(|p| p.pid == *pid);
        assert!(listed(&std::process::id()));
        assert!(!threads.iter().any(listed), "{threads:?}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_first_process_is_a_child_of_the_kernel() {
        let reading = read_after_one_interval();
        let first = reading.processes.iter().find(|p| p.pid == 1).unwrap();
        assert_eq!(first.parent, Some(0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_reading_has_the_user_and_the_memory_of_launchd() {
        let reading = read_after_one_interval();
        let launchd = reading.processes.iter().find(|p| p.pid == 1).unwrap();
        assert_eq!(launchd.user, "root");
        assert!(launchd.memory > 0);
        assert_eq!(launchd.path, "/sbin/launchd");
        let me = reading
            .processes
            .iter()
            .find(|p| p.pid == std::process::id());
        assert!(me.unwrap().path.contains("/lazymon"));
        let roots = reading.processes.iter().filter(|p| p.parent.is_none());
        assert!(roots.count() < 10, "hidden processes have a parent too");
    }

    #[test]
    fn printable_replaces_control_characters() {
        assert_eq!(printable("evil\u{1b}[2Jname"), "evil?[2Jname");
        assert_eq!(printable("tab\there\u{9b}"), "tab?here?");
        assert_eq!(printable("Zen GPU Helper"), "Zen GPU Helper");
    }

    #[test]
    fn a_rate_is_bytes_per_second() {
        assert_eq!(rate(1000, Duration::from_millis(500)), 2000);
        assert_eq!(rate(1000, Duration::ZERO), 0);
    }

    #[test]
    fn a_reading_has_the_space_of_the_main_disk() {
        let sample = read_after_one_interval().sample;
        assert!(sample.disk_total > 0);
        assert!(sample.disk_used > 0);
        assert!(sample.disk_used <= sample.disk_total);
    }

    #[test]
    fn the_sampler_names_the_main_disk() {
        assert!(!Sampler::new().unwrap().disk_name().is_empty());
    }

    #[test]
    fn a_process_runs_only_under_its_own_start_time() {
        let mut sampler = Sampler::new().unwrap();
        let me = sampler
            .read()
            .processes
            .into_iter()
            .find(|p| p.pid == std::process::id())
            .unwrap();
        assert!(sampler.is_running(me.pid, me.start));
        assert!(!sampler.is_running(me.pid, me.start + 1));
        // The system hides the start of launchd, so nothing proves which process has its pid.
        assert!(!sampler.is_running(1, 0));
    }

    #[test]
    fn the_sampler_names_the_cpu() {
        assert!(!Sampler::new().unwrap().cpu_name().is_empty());
    }

    #[test]
    fn a_reading_has_the_uptime_and_the_load() {
        let reading = read_after_one_interval();
        assert!(reading.uptime.unwrap() > 0);
        assert!(reading.load.unwrap().iter().all(|l| *l >= 0.0));
    }

    fn sample(cpu: f32) -> Sample {
        Sample {
            cores: vec![cpu],
            cpu,
            mem_used: 1,
            mem_total: 2,
            swap_used: 0,
            swap_total: 0,
            ..Sample::default()
        }
    }

    #[test]
    fn the_history_drops_the_oldest_sample_when_full() {
        let mut history = History::new(2);
        history.push(sample(1.0));
        history.push(sample(2.0));
        history.push(sample(3.0));
        let kept: Vec<f32> = history.iter().map(|s| s.cpu).collect();
        assert_eq!(kept, vec![2.0, 3.0]);
    }
}
