// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One `du` walk per folder** (R-244, D5.1, D5.3, D10.2, C28), on macOS and Linux. Windows'
//! walk is phase 4's G1.
//!
//! - **One walk**: `du -kxP -d <depth> -- <folder>`, `<depth>` the deepest path asked for, so the
//!   folder's line and each build output's line come from the same run. Only the folder is an
//!   argument: a build output named again would be walked again, and its inodes, already seen,
//!   would count for nothing.
//! - **No link is followed** (`-P`) **and no other filesystem is walked** (`-x`): a mount inside
//!   the folder is not its size, and a link out of it is not either.
//! - **Read as a stream, whatever the exit code**. `du` exits 1 when a file vanishes mid-walk or
//!   a folder cannot be read, and still prints every other line. Only the lines asked for are
//!   kept; nothing else is held, however many folders the walk passes. A line that never came is
//!   unmeasured (`None`), never 0.
//! - **Counted once per inode**: `du` counts a hard link once per run, so a link inside one
//!   folder counts once (R-247).

use std::ffi::OsString;
use std::io::BufRead;
use std::path::{Path, PathBuf};

use crate::background::Background;

/// The program.
pub const DU: &str = "du";

/// `du`'s arguments for one walk of `folder` deep enough to print a line for each of `inside`:
/// `-kxP -d <depth> -- <folder>`.
pub fn args(folder: &Path, inside: &[PathBuf]) -> Vec<OsString> {
    let depth = inside
        .iter()
        .filter_map(|path| path.strip_prefix(folder).ok())
        .map(|below| below.components().count())
        .max()
        .unwrap_or(0);
    vec![
        "-kxP".into(),
        "-d".into(),
        depth.to_string().into(),
        "--".into(),
        folder.as_os_str().to_owned(),
    ]
}

/// **Each of `wanted`'s figure in KiB, read from `du`'s output** `out`, line by line, keeping
/// only the lines asked for. `None` for a path with no line.
pub fn read(mut out: impl BufRead, wanted: &[PathBuf]) -> Vec<Option<u64>> {
    let mut figures = vec![None; wanted.len()];
    let mut line = Vec::new();
    loop {
        line.clear();
        match out.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = line.strip_suffix(b"\n").unwrap_or(&line);
        let Some(tab) = line.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let (kb, path) = (&line[..tab], &line[tab + 1..]);
        let Some(at) = wanted
            .iter()
            .position(|one| one.as_os_str().as_encoded_bytes() == path)
        else {
            continue;
        };
        if let Some(kb) = std::str::from_utf8(kb).ok().and_then(|kb| kb.parse().ok()) {
            figures[at] = Some(kb);
        }
    }
    figures
}

/// **The real walk**: `paths[0]` is the folder and the rest are inside it. One `du`, started
/// through `background`; each path's figure, `None` for one it did not print, and every one
/// `None` where `du` could not be started.
pub fn walk(background: &Background<'_>, paths: &[PathBuf]) -> Vec<Option<u64>> {
    let Some((folder, inside)) = paths.split_first() else {
        return Vec::new();
    };
    let mut figures = vec![None; paths.len()];
    let ran = background.run(DU.as_ref(), &args(folder, inside), &mut |out| {
        figures = read(out, paths);
    });
    if let Err(why) = ran {
        tracing::warn!(folder = %folder.display(), %why, "du could not be started: unmeasured");
        return vec![None; paths.len()];
    }
    figures
}
