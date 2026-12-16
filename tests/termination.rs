#![allow(clippy::expect_used)]

use std::process::Command;

#[test]
fn sigterm_restores_the_private_terminal() {
    let result = Command::new("ruby")
        .arg("tests/support/termination.rb")
        .arg(env!("CARGO_BIN_EXE_lazytop"))
        .output()
        .expect("run the private terminal");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
