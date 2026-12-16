//! Reads the GPU of an Apple silicon Mac from the I/O registry, which needs no root.
//!
//! The figures come from the `PerformanceStatistics` of the accelerator entry that `ioreg`
//! prints. Apple does not document those keys, so a parse that finds none answers `None` and
//! the gpu panel says the figures are unavailable.

use std::collections::HashMap;
use std::process::Command;
use std::time::Duration;

/// One reading of the GPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gpu {
    /// The share of time the GPU was busy, 0 to 100.
    pub busy: f32,
    /// The system memory that the GPU holds now.
    pub memory: u64,
}

/// Runs `ioreg` and reads its accelerator entry.
pub fn read() -> Option<Gpu> {
    parse(&registry("IOAccelerator")?)
}

/// The model of the GPU, such as `Apple M4 Pro`.
pub fn model() -> Option<String> {
    parse_model(&registry("IOAccelerator")?)
}

/// The entries of `class` in the I/O registry, one level deep. It takes about 10 ms.
fn registry(class: &str) -> Option<String> {
    let output = Command::new("/usr/sbin/ioreg")
        .args(["-r", "-d", "1", "-w", "0", "-c", class])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse(text: &str) -> Option<Gpu> {
    Some(Gpu {
        busy: number_after(text, r#""Device Utilization %"="#)? as f32,
        memory: number_after(text, r#""In use system memory"="#)?,
    })
}

fn parse_model(text: &str) -> Option<String> {
    const KEY: &str = r#""model" = ""#;
    let start = text.find(KEY)? + KEY.len();
    let end = text[start..].find('"')?;
    Some(
        text[start..start + end]
            .chars()
            .filter(|c| !c.is_control())
            .collect(),
    )
}

/// The GPU time that each process used since it opened the GPU, in nanoseconds, by pid. A Mac
/// with no Apple GPU lists no clients, so it answers `None`.
pub fn times() -> Option<HashMap<u32, u64>> {
    Some(parse_times(&registry("AGXDeviceUserClient")?)).filter(|times| !times.is_empty())
}

/// Each client entry names the process that opened it and holds the time of each of its queues.
/// A process can open several clients.
fn parse_times(text: &str) -> HashMap<u32, u64> {
    const CREATOR: &str = r#""IOUserClientCreator" = "pid "#;
    const TIME: &str = r#""accumulatedGPUTime"="#;
    let mut times = HashMap::new();
    for entry in text.split("+-o ") {
        let Some(pid) = number_after(entry, CREATOR).and_then(|pid| u32::try_from(pid).ok()) else {
            continue;
        };
        let used: u64 = entry
            .match_indices(TIME)
            .filter_map(|(at, _)| number_after(&entry[at..], TIME))
            .sum();
        *times.entry(pid).or_insert(0) += used;
    }
    times
}

/// The share of the GPU that each process in `now` used over `elapsed`, in percent. A process
/// that closed a client since `before` loses that client's time from its sum, so its share
/// floors at 0. A process that overlaps work on several queues can pass 100.
pub fn shares(
    now: &HashMap<u32, u64>,
    before: &HashMap<u32, u64>,
    elapsed: Duration,
) -> HashMap<u32, f32> {
    let nanos = elapsed.as_nanos() as f64;
    now.iter()
        .map(|(&pid, &time)| {
            let used = time.saturating_sub(before.get(&pid).copied().unwrap_or(0));
            let share = if nanos > 0.0 {
                (used as f64 / nanos * 100.0) as f32
            } else {
                0.0
            };
            (pid, share)
        })
        .collect()
}

/// The whole number that follows the first `key` in `text`.
fn number_after(text: &str, key: &str) -> Option<u64> {
    let start = text.find(key)? + key.len();
    let digits: String = text[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use super::*;

    /// Two lines of `ioreg -r -d 1 -c IOAccelerator` on an M4 Pro, 2026-12-15.
    const SAMPLE: &str = r#"      "model" = "Apple M4 Pro"
      "PerformanceStatistics" = {"In use system memory (driver)"=0,"Alloc system memory"=6579519488,"Tiler Utilization %"=9,"recoveryCount"=0,"lastRecoveryTime"=0,"Renderer Utilization %"=44,"TiledSceneBytes"=3801088,"Device Utilization %"=48,"SplitSceneCount"=0,"Allocated PB Size"=184680448,"In use system memory"=2596601856}
"#;

    #[test]
    fn parse_reads_the_busy_share_and_the_memory_in_use() {
        assert_eq!(
            parse(SAMPLE),
            Some(Gpu {
                busy: 48.0,
                memory: 2_596_601_856
            })
        );
    }

    #[test]
    fn parse_answers_none_when_the_keys_are_missing() {
        assert_eq!(
            parse(r#""PerformanceStatistics" = {"recoveryCount"=0}"#),
            None
        );
        assert_eq!(parse(""), None);
    }

    #[test]
    fn parse_model_reads_the_quoted_name() {
        assert_eq!(parse_model(SAMPLE).as_deref(), Some("Apple M4 Pro"));
        assert_eq!(parse_model("nothing"), None);
    }

    /// Three clients of `ioreg -r -d 1 -c AGXDeviceUserClient` on an M4 Pro, 2026-12-16. Pid 416
    /// holds two clients, one of them with no queue yet.
    const CLIENTS: &str = r#"+-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x100001180, !registered, !matched, active, busy 0, retain 5>
    {
      "AppUsage" = ({"API"="Metal","lastSubmittedTime"=229035552161958,"accumulatedGPUTime"=22037981802208},{"API"="Metal","lastSubmittedTime"=115022210666,"accumulatedGPUTime"=5329208})
      "IOUserClientCreator" = "pid 416, WindowServer"
      "CommandQueueCount" = 2
    }

+-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x10000117e, !registered, !matched, active, busy 0, retain 5>
    {
      "AppUsage" = ()
      "IOUserClientCreator" = "pid 416, WindowServer"
    }

+-o AGXDeviceUserClient  <class AGXDeviceUserClient, id 0x10000132f, !registered, !matched, active, busy 0, retain 5>
    {
      "AppUsage" = ({"API"="Metal","lastSubmittedTime"=194760753647166,"accumulatedGPUTime"=945639371500})
      "IOUserClientCreator" = "pid 670, ghostty"
      "CommandQueueCount" = 1
    }
"#;

    #[test]
    fn parse_times_sums_the_queues_of_every_client_of_a_process() {
        let times = parse_times(CLIENTS);
        assert_eq!(times.get(&416), Some(&(22_037_981_802_208 + 5_329_208)));
        assert_eq!(times.get(&670), Some(&945_639_371_500));
        assert_eq!(times.len(), 2);
    }

    #[test]
    fn parse_times_finds_nothing_in_other_text() {
        assert!(parse_times("").is_empty());
        assert!(parse_times(SAMPLE).is_empty());
    }

    #[test]
    fn a_share_is_the_gpu_time_over_the_interval() {
        let before = HashMap::from([(1, 1_000_000_000), (2, 500)]);
        let now = HashMap::from([(1, 1_250_000_000), (2, 100), (3, 50_000_000)]);
        let shares = shares(&now, &before, Duration::from_millis(500));
        assert_eq!(shares.get(&1), Some(&50.0));
        assert_eq!(shares.get(&2), Some(&0.0), "a closed client lowers the sum");
        assert_eq!(shares.get(&3), Some(&10.0), "a new client counts from zero");
        assert!(
            super::shares(&now, &before, Duration::ZERO)
                .values()
                .all(|s| *s == 0.0)
        );
    }

    /// Whether this Mac is a virtual machine, such as a CI runner, which has no Apple GPU to read.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    pub(crate) fn skips_a_virtual_mac() -> bool {
        let output = Command::new("/usr/sbin/sysctl")
            .args(["-n", "kern.hv_vmm_present"])
            .output()
            .expect("run sysctl");
        let skips = output.stdout.trim_ascii() == b"1";
        if skips {
            eprintln!("skipped: a virtual Mac has no Apple GPU");
        }
        skips
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn times_finds_the_clients_of_this_mac() {
        if skips_a_virtual_mac() {
            return;
        }
        assert!(!times().expect("GPU clients").is_empty());
    }

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn read_finds_the_gpu_of_this_mac() {
        if skips_a_virtual_mac() {
            return;
        }
        let gpu = read().expect("an Apple silicon GPU");
        assert!((0.0..=100.0).contains(&gpu.busy));
        assert!(model().is_some());
    }
}
