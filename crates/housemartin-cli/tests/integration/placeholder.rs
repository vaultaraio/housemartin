//! The placeholder release tells the user it is not released and exits with failure.

use std::process::Command;

#[test]
fn placeholder_prints_its_notice_and_exits_with_failure() {
    let output = Command::new(env!("CARGO_BIN_EXE_housemartin"))
        .output()
        .expect("the housemartin binary should start");

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "housemartin is not released yet. This version is a placeholder.\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
}
