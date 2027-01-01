// SPDX-License-Identifier: GPL-3.0-or-later
use std::process::Command;

#[test]
fn cli_help_version_and_missing_widget_behave_deterministically() {
    // Arrange
    let bin = env!("CARGO_BIN_EXE_dialog");

    // Act
    let help = Command::new(bin).arg("--help").output().expect("help");
    let ver = Command::new(bin)
        .arg("--version")
        .output()
        .expect("version");
    let empty = Command::new(bin).output().expect("empty");
    let bad = Command::new(bin)
        .arg("--nonexistent-widget")
        .output()
        .expect("unknown");

    // Assert
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("usage: dialog"));
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("dialog"));
    assert_eq!(empty.status.code(), Some(2));
    assert_eq!(bad.status.code(), Some(2));
}
