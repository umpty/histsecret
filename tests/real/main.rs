//! Lets the real shells write their histories, removes the secrets, and asks
//! the same shells what they read afterwards.
//!
//! Runs in a container or on a worker, see `tests/real/run.sh`. A program that
//! is not installed is named and left out, and one of `REQUIRED` that is not
//! there is a failure.
#![forbid(unsafe_code)]

#[path = "../cli/common.rs"]
mod common;
mod guard;
mod owner;
mod programs;
mod race;
mod shells;
mod terminal;

use std::process::Command;

/// Whether to go on with a test of this program. Some programs look up the home
/// directory of the user and not `HOME`, so they only run where nobody lives.
fn has(program: &str) -> bool {
    assert!(
        std::env::var_os("THROWN_AWAY").is_some(),
        "this test runs in a container or on a worker, see tests/real/run.sh"
    );
    let is_there = Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    let required = std::env::var("REQUIRED").unwrap_or_default();
    assert!(
        is_there || !required.split(' ').any(|name| name == program),
        "{program} has to be there"
    );
    if !is_there {
        println!("left out: {program}");
    }
    is_there
}

/// What a program prints, without the end of the line.
fn output(command: &mut Command) -> String {
    let output = command.output().expect("the program starts");
    assert!(output.status.success(), "{command:?}: {output:?}");
    String::from_utf8(output.stdout).expect("the output is UTF-8")
}
