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
//! **Only positive evidence says "still running"**: an `lsof` that is missing, fails or takes
//! longer than [`crate::restartends::DEADLINE`], a file that is gone or not the chat's own, and
//! a command whose process left the chat's tree all answer no, and the note says what it said
//! before, that the command may have ended.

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

/// **The background shells of `pieces` still running below the chat's program `program`**,
/// each by the file its output goes to, where that file is conversation `conversation`'s own.
pub fn still_running<'a>(program: u32, pieces: &'a [Piece], conversation: &str) -> Vec<&'a Piece> {
    pieces
        .iter()
        .filter(|piece| piece.kind == Kind::Shell)
        .filter(|piece| {
            piece
                .output
                .as_deref()
                .and_then(|output| {
                    super::last::own_file(Path::new(output), conversation, &piece.id)
                })
                .is_some_and(|real| held_below(&real, program))
        })
        .collect()
}

/// Whether a process below `program` holds `file` open, as `lsof` lists it.
fn held_below(file: &Path, program: u32) -> bool {
    let Some(lsof) = ["/usr/sbin/lsof", "/usr/bin/lsof"]
        .into_iter()
        .find(|path| Path::new(path).exists())
    else {
        return false;
    };
    // `-w`: no warnings; `-F p`: one `p<pid>` line for each process holding it. Its status is
    // not read: 1 says nothing holds it, and anything it failed to list is no evidence.
    let mut command = std::process::Command::new(lsof);
    command.args(["-w", "-nP", "-F", "p", "--"]).arg(file);
    crate::restartends::within(&mut command, crate::restartends::DEADLINE).is_some_and(
        |(_, listed)| any_below(&holders_in(&listed), program, purlis_same_user::Parents::of),
    )
}

#[cfg(test)]
#[path = "running_tests.rs"]
mod tests;
