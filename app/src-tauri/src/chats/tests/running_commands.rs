// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's background command is still running while a process below its program holds the
//! command's output file open, and not once it has ended (#9570): the line
//! [`Own::commands_still_running`] hands the quiet look is the command's own, as its harness
//! recorded it.

use purlis_core::ownwork::pieces::{Kind, Piece};
use purlis_core::silence::Running;

use super::Own;

#[test]
fn a_background_command_holding_its_output_file_is_named_by_its_line_until_it_ends() {
    let root = tempfile::tempdir().expect("a folder");
    let conversation = "0b7c1e2a-9d3f-4c5b-8e6a-1f2d3c4b5a69";
    let tasks = root
        .path()
        .join("-Users-me-proj")
        .join(conversation)
        .join("tasks");
    std::fs::create_dir_all(&tasks).expect("made");
    let file = tasks.join("b1.output");
    std::fs::write(&file, "").expect("written");
    let own = Own {
        work: None,
        pieces: vec![Piece {
            output: Some(file.to_str().expect("utf-8").to_owned()),
            ..Piece::new(Kind::Shell, "b1", "cargo build -p x").expect("a piece")
        }],
        mid_turn: false,
    };
    let out = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .expect("opened");
    // `exec`: one process on every shell, so the child alone holds the file. This process
    // stands in for the chat's program.
    let mut command = std::process::Command::new("/bin/sh");
    command
        .args(["-c", "exec sleep 30"])
        .stdout(out)
        .stderr(std::process::Stdio::null());
    let mut child = purlis_core::forklock::spawn(&mut command).expect("a command starts");
    let running = own.commands_still_running(std::process::id(), conversation);
    let elsewhere = own.commands_still_running(std::process::id(), "another-conversation");
    let _ = child.kill();
    let _ = child.wait();
    let ended = own.commands_still_running(std::process::id(), conversation);
    assert_eq!(running, Running::Command("cargo build -p x".to_owned()));
    assert_eq!(
        elsewhere,
        Running::Nothing,
        "a file of another conversation's"
    );
    assert_eq!(ended, Running::Nothing, "it has ended");
}
