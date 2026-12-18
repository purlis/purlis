// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn the_holders_are_the_numbers_on_lsof_s_process_lines() {
    let listed = "p4242\nf1\np4243\nf1\nf2\npnot-a-number\nn/some/file\n";
    assert_eq!(holders_in(listed), vec![4242, 4243]);
    assert!(holders_in("").is_empty());
}

/// A tree: 100 is the chat's program, 200 its shell, 300 the shell's command; 900 is a process
/// of no chat.
fn parent(pid: u32) -> Option<u32> {
    match pid {
        300 => Some(200),
        200 => Some(100),
        100 | 900 => Some(1),
        1 => Some(0),
        _ => None,
    }
}

#[test]
fn a_holder_below_the_chat_s_program_counts_and_no_other_does() {
    assert!(any_below(&[300], 100, parent), "its command holds it");
    assert!(any_below(&[900, 200], 100, parent), "its shell holds it");
    assert!(
        !any_below(&[100], 100, parent),
        "the program itself may keep a file of a command that ended"
    );
    assert!(
        !any_below(&[900], 100, parent),
        "another process says nothing"
    );
    assert!(!any_below(&[300], 1, parent), "everything runs below init");
    assert!(!any_below(&[300], 0, parent));
    assert!(!any_below(&[], 100, parent));
}

/// A conversation folder laid out as Claude Code lays it out, and a shell piece of it whose
/// output goes to `<conversation>/tasks/<id>.output`.
fn a_shell_piece(root: &Path) -> (String, Piece, std::path::PathBuf) {
    let conversation = "0b7c1e2a-9d3f-4c5b-8e6a-1f2d3c4b5a69".to_owned();
    let tasks = root
        .join("-Users-me-proj")
        .join(&conversation)
        .join("tasks");
    std::fs::create_dir_all(&tasks).expect("made");
    let file = tasks.join("b1.output");
    std::fs::write(&file, "").expect("written");
    let piece = Piece {
        output: Some(file.to_str().expect("utf-8").to_owned()),
        ..Piece::new(Kind::Shell, "b1", "cargo build").expect("a piece")
    };
    (conversation, piece, file)
}

/// **A real command below this process, its output going to its piece's file**, is still
/// running while it runs, and not once it has ended. This process stands in for the chat's
/// program.
#[cfg(unix)]
#[test]
fn a_background_command_holding_its_output_file_is_still_running_until_it_ends() {
    let root = tempfile::tempdir().expect("a folder");
    let (conversation, piece, file) = a_shell_piece(root.path());
    let out = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .expect("opened");
    // `exec`: one process on every shell, so the child alone holds the file. Linux's `sh`
    // forks `sleep` below itself, which would hold it below the child too.
    let mut command = std::process::Command::new("/bin/sh");
    command
        .args(["-c", "exec sleep 30"])
        .stdout(out)
        .stderr(std::process::Stdio::null());
    let mut child = crate::forklock::spawn(&mut command).expect("a command starts");
    let pieces = [piece];
    let running = still_running(std::process::id(), &pieces, &conversation);
    let elsewhere = still_running(child.id(), &pieces, &conversation);
    let _ = child.kill();
    let _ = child.wait();
    let ended = still_running(std::process::id(), &pieces, &conversation);
    assert_eq!(
        running,
        Found::Running(vec![&pieces[0]]),
        "its command holds its output file open"
    );
    assert_eq!(
        elsewhere,
        Found::Nothing,
        "a holder that is the program itself, not below it, does not count"
    );
    assert_eq!(ended, Found::Nothing, "it has ended");
}

#[test]
fn a_piece_that_is_no_shell_or_whose_file_is_not_its_own_is_not_running() {
    let root = tempfile::tempdir().expect("a folder");
    let (conversation, piece, _file) = a_shell_piece(root.path());
    let monitor = Piece {
        kind: Kind::Monitor,
        ..piece.clone()
    };
    let elsewhere = Piece {
        output: Some("/etc/hosts".to_owned()),
        ..piece.clone()
    };
    let none = Piece {
        output: None,
        ..piece
    };
    assert_eq!(
        still_running(
            std::process::id(),
            &[monitor, elsewhere, none],
            &conversation
        ),
        Found::Nothing
    );
}

/// **An `lsof` that ends 0 or 1 tells; any other end tells nothing** (#9648): a holder below
/// the program is one running, none listed is none running, and a failure, a signal or a
/// deadline passed is no evidence either way.
#[test]
fn lsof_tells_only_where_it_ends_with_its_own_answer_9648() {
    let listed = |status: Option<i32>, out: &str| Some((status, out.to_owned()));
    assert_eq!(
        holding_in(listed(Some(0), "p300\n"), 100, parent),
        Holding::Below
    );
    assert_eq!(
        holding_in(listed(Some(0), "p900\n"), 100, parent),
        Holding::NotBelow
    );
    assert_eq!(
        holding_in(listed(Some(1), ""), 100, parent),
        Holding::NotBelow
    );
    assert_eq!(
        holding_in(listed(Some(2), ""), 100, parent),
        Holding::CouldNotTell
    );
    assert_eq!(
        holding_in(listed(None, "p300\n"), 100, parent),
        Holding::CouldNotTell
    );
    assert_eq!(holding_in(None, 100, parent), Holding::CouldNotTell);
}

/// **No `lsof` on the machine is "cannot look here"**, never "nothing holds it" (#9648), nor a
/// passing "could not tell" to wait out (#9690 review): no look on this machine will tell.
#[test]
fn a_missing_lsof_cannot_look_here_9690() {
    let root = tempfile::tempdir().expect("a folder");
    let (conversation, piece, file) = a_shell_piece(root.path());
    assert_eq!(
        held_below(&["/nonexistent/lsof"], &file, std::process::id()),
        Holding::CannotLook
    );
    let pieces = [piece];
    let no_lsof = |file: &Path, program: u32| held_below(&["/nonexistent/lsof"], file, program);
    assert_eq!(
        still_running_by(std::process::id(), &pieces, &conversation, &no_lsof),
        Found::CannotLook
    );
}

/// **A look is "could not tell" only where none runs and one could not be told** (#9648): one
/// found running is running, whatever another's look said.
#[test]
fn a_look_could_not_tell_only_where_none_was_found_running_9648() {
    let root = tempfile::tempdir().expect("a folder");
    let (conversation, piece, _) = a_shell_piece(root.path());
    let pieces = [piece];
    let says =
        |holding: Holding| still_running_by(1000, &pieces, &conversation, &move |_, _| holding);
    assert_eq!(says(Holding::Below), Found::Running(vec![&pieces[0]]));
    assert_eq!(says(Holding::NotBelow), Found::Nothing);
    assert_eq!(says(Holding::CouldNotTell), Found::CouldNotTell);
    assert_eq!(says(Holding::CannotLook), Found::CannotLook);
}
