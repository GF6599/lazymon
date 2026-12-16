//! Ends a process. The system `kill` command sends the signal, which keeps the crate free of
//! unsafe code.

use std::process::Command;

/// Sends SIGTERM to `pid`. The error is what `kill` printed, such as a missing permission.
pub fn terminate(pid: u32) -> Result<(), String> {
    // An absolute path, so a `kill` earlier on PATH cannot stand in for it.
    let output = Command::new("/bin/kill")
        .args(["-TERM", &pid.to_string()])
        .output()
        .map_err(|e| format!("cannot run kill: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if said.is_empty() {
            format!("kill exited with {}", output.status)
        } else {
            said
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used)]

    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn terminate_ends_a_child_with_sigterm() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        terminate(child.id()).unwrap();
        let status = child.wait().unwrap();
        assert_eq!(status.signal(), Some(15));
    }

    #[test]
    fn terminate_reports_a_pid_that_does_not_exist() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        let error = terminate(pid).unwrap_err();
        assert!(!error.is_empty());
    }
}
