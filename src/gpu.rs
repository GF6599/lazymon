//! Reads the GPU of an Apple silicon Mac from the I/O registry, which needs no root.
//!
//! The figures come from the `PerformanceStatistics` of the accelerator entry that `ioreg`
//! prints. Apple does not document those keys, so a parse that finds none answers `None` and
//! the gpu panel says the figures are unavailable.

use std::process::Command;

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
    parse(&registry()?)
}

/// The model of the GPU, such as `Apple M4 Pro`.
pub fn model() -> Option<String> {
    parse_model(&registry()?)
}

/// The accelerator entries of the I/O registry, one level deep. It takes about 10 ms.
fn registry() -> Option<String> {
    let output = Command::new("/usr/sbin/ioreg")
        .args(["-r", "-d", "1", "-c", "IOAccelerator"])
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
mod tests {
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

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn read_finds_the_gpu_of_this_mac() {
        let gpu = read().expect("an Apple silicon GPU");
        assert!((0.0..=100.0).contains(&gpu.busy));
        assert!(model().is_some());
    }
}
