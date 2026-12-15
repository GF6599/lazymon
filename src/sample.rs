//! Reads the machine once per tick and keeps the history that the graphs draw.

use std::collections::VecDeque;

use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
    Users,
};

/// How many samples the history keeps. A graph draws one sample per braille dot column, two per
/// cell, so this covers a graph 512 cells wide, about 4 minutes at the 500 ms tick.
pub const HISTORY: usize = 1024;

/// The figures that the graphs draw over time.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// The use of each core, 0 to 100.
    pub cores: Vec<f32>,
    /// The use of the whole CPU, 0 to 100.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
}

/// One process. `cpu` is the share of one core, so a process on four busy cores reads 400.
#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub user: String,
    pub cpu: f32,
    pub memory: u64,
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
    cpu_name: String,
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
            .unwrap_or_default();
        Ok(Self {
            system,
            users: Users::new_with_refreshed_list()?,
            cpu_name,
        })
    }

    pub fn cpu_name(&self) -> &str {
        &self.cpu_name
    }

    pub fn read(&mut self) -> Reading {
        let system = &mut self.system;
        system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        system.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram().with_swap());
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_user(UpdateKind::OnlyIfNotSet),
        );
        let processes = system
            .processes()
            .values()
            .map(|p| Process {
                pid: p.pid().as_u32(),
                parent: p.parent().map(|parent| parent.as_u32()),
                name: p.name().to_string_lossy().into_owned(),
                // A user created after start has no name in the list, so it shows its number.
                user: p.user_id().map_or_else(String::new, |id| {
                    self.users
                        .get_user_by_id(id)
                        .map_or_else(|| (**id).to_string(), |user| user.name().to_owned())
                }),
                cpu: p.cpu_usage(),
                memory: p.memory(),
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
