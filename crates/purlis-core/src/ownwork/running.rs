// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a background command of a chat's own is still running** (#9570): what a quiet
//! note on a task waiting on one says (`crate::silence::Note::StillRunning`).
//!
//! The harness names no hook for a background command's end, so purlis asks the operating
//! system instead: a running command holds the file its output goes to open
//! (`<conversation>/tasks/<id>.output`, [`super::last::own_file`]). `lsof` lists the processes
//! that hold it, and only one **below the chat's program** counts, the program itself not
//! counted: a harness may keep the file open for a command that has ended, and a process outside
//! the chat says nothing about it. Each holder's parents are read in this process
//! (`purlis_same_user::Parents`), never from what the chat printed.
//!
//! **Only positive evidence says "still running", and only positive evidence says "ended"**: a
//! file that is gone or not the chat's own, and a command whose process left the chat's tree,
//! answer that nothing runs. An `lsof` that fails or takes longer than
//! [`crate::restartends::DEADLINE`] answers that purlis could not tell this time
//! ([`Found::CouldNotTell`], #9648), on which the quiet look notes nothing: a task is never said
//! to have ended on it (#9690). A machine with no `lsof` answers that purlis cannot look here
//! ([`Found::CannotLook`]), on which the quiet look says so at once (#9690 review).

use std::path::Path;

use super::pieces::{Kind, Piece};

/// The processes `lsof -F p` listed: the number on each `p<pid>` line.
pub fn holders_in(listed: &str) -> Vec<u32> {
    listed
        .lines()
        .filter_map(|line| line.strip_prefix('p')?.parse().ok())
        .collect()
}

/// Whether any of `holders` runs below `program`, as `parent` reads each process's parent: the
/// program itself, and a program of 0 or 1, which every process runs below, never count.
pub fn any_below(holders: &[u32], program: u32, parent: impl Fn(u32) -> Option<u32>) -> bool {
    if program <= 1 {
        return false;
    }
    holders
        .iter()
        .any(|&holder| holder != program && purlis_same_user::walk(holder, program, &parent))
}

/// **What `lsof` said of one output file**, for the chat's program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding {
    /// A process below the chat's program holds it open.
    Below,
    /// None does: `lsof` listed no such process.
    NotBelow,
    /// `lsof` failed or took too long: no evidence either way, this time.
    CouldNotTell,
    /// There is no `lsof` on the machine: no look will ever tell (#9690 review).
    CannotLook,
}

/// **`lsof`'s answer for one file, read**: `answered` as [`crate::restartends::within`] gives
/// it, none where it did not end in time or could not start. Its status 0 lists holders, and 1
/// says nothing holds it (`-w` keeps a file it cannot read from it); any other end, or none, is
/// a failure that tells nothing.
pub fn holding_in(
    answered: Option<(Option<i32>, String)>,
    program: u32,
    parent: impl Fn(u32) -> Option<u32>,
) -> Holding {
    match answered {
        Some((Some(0 | 1), listed)) => {
            if any_below(&holders_in(&listed), program, parent) {
                Holding::Below
            } else {
                Holding::NotBelow
            }
        }
        _ => Holding::CouldNotTell,
    }
}

/// **What a look at a chat's background shells found.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found<'a> {
    /// These still run below the chat's program.
    Running(Vec<&'a Piece>),
    /// None does.
    Nothing,
    /// None was found running, and of at least one purlis could not tell this time.
    CouldNotTell,
    /// None was found running, and purlis cannot look here: the machine has no `lsof`.
    CannotLook,
}

/// **The background shells of `pieces` still running below the chat's program `program`**,
/// each by the file its output goes to, where that file is conversation `conversation`'s own.
pub fn still_running<'a>(program: u32, pieces: &'a [Piece], conversation: &str) -> Found<'a> {
    still_running_by(program, pieces, conversation, &|file, program| {
        held_below(LSOF, file, program)
    })
}

/// [`still_running`], with `held` saying what `lsof` says of each file.
pub fn still_running_by<'a>(
    program: u32,
    pieces: &'a [Piece],
    conversation: &str,
    held: &dyn Fn(&Path, u32) -> Holding,
) -> Found<'a> {
    let mut running = Vec::new();
    let mut could_not_tell = false;
    let mut cannot_look = false;
    for piece in pieces.iter().filter(|piece| piece.kind == Kind::Shell) {
        let Some(real) = piece
            .output
            .as_deref()
            .and_then(|output| super::last::own_file(Path::new(output), conversation, &piece.id))
        else {
            continue;
        };
        match held(&real, program) {
            Holding::Below => running.push(piece),
            Holding::NotBelow => {}
            Holding::CouldNotTell => could_not_tell = true,
            Holding::CannotLook => cannot_look = true,
        }
    }
    if !running.is_empty() {
        Found::Running(running)
    } else if cannot_look {
        Found::CannotLook
    } else if could_not_tell {
        Found::CouldNotTell
    } else {
        Found::Nothing
    }
}

/// Where `lsof` may be, in the order looked at.
const LSOF: &[&str] = &["/usr/sbin/lsof", "/usr/bin/lsof"];

/// What `lsof`, the first of `lsof` that exists, says of a process below `program` holding
/// `file` open.
fn held_below(lsof: &[&str], file: &Path, program: u32) -> Holding {
    let Some(lsof) = lsof.iter().find(|path| Path::new(path).exists()) else {
        return Holding::CannotLook;
    };
    // `-w`: no warnings; `-F p`: one `p<pid>` line for each process holding it.
    let mut command = std::process::Command::new(lsof);
    command.args(["-w", "-nP", "-F", "p", "--"]).arg(file);
    holding_in(
        crate::restartends::within(&mut command, crate::restartends::DEADLINE),
        program,
        purlis_same_user::Parents::of,
    )
}

#[cfg(test)]
#[path = "running_tests.rs"]
mod tests;
