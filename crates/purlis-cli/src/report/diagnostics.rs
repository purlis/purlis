// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`purlis report diagnostics`** (#7865 part 4): writes [`purlis_core::diagnostics`]'s file
//! here, or where `--out` says, and sends it nowhere. A chat may run it: the pools come from the
//! app that started it, over its hook socket, and the step lines from the app's log, each kept
//! only as words of the contract's sets. It never writes over a file already there.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use purlis_core::diagnostics::{self, Diagnostics};

/// Writes the file, and says where.
pub fn run(out: Option<&Path>) -> ExitCode {
    match write(out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(said) => {
            eprintln!("purlis report diagnostics: {said}");
            ExitCode::FAILURE
        }
    }
}

fn write(out: Option<&Path>) -> Result<(), String> {
    let now = jiff::Timestamp::now();
    let path = where_to(out, &diagnostics::file_name(now))?;
    let in_a_chat = crate::gradelink::in_a_chat(&purlis_core::envvar::var);
    // The log's lines are worth keeping when the pools cannot be read: the file says none, and
    // the terminal why.
    let pools = crate::pool::every_standing(in_a_chat).unwrap_or_else(|why| {
        crate::voice::info(format!("No pool is in the file: {why}."));
        Vec::new()
    });
    let said = Diagnostics::gather(diagnostics::log_dir().as_deref(), pools, now);
    let text = serde_json::to_string_pretty(&said).map_err(|why| why.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|why| match why.kind() {
            std::io::ErrorKind::AlreadyExists => format!(
                "{} is already there, so nothing was written. Name another file with --out.",
                path.display()
            ),
            _ => format!("{} could not be written: {why}", path.display()),
        })?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .map_err(|why| format!("{} could not be written: {why}", path.display()))?;
    crate::voice::ok(format!(
        "Wrote {}: {} remote start steps from the last {} days, {} pools' standing, the link's \
         tries and the versions. purlis sent it nowhere: read it, then attach it where you \
         choose.",
        path.display(),
        said.steps.len(),
        diagnostics::DAYS,
        said.pools.len(),
    ));
    Ok(())
}

/// The file to write: `out` itself, a new file named `name` in it where it is a folder, or one in
/// the folder this runs in.
fn where_to(out: Option<&Path>, name: &str) -> Result<PathBuf, String> {
    match out {
        Some(folder) if folder.is_dir() => Ok(folder.join(name)),
        Some(file) => Ok(file.to_path_buf()),
        None => std::env::current_dir()
            .map(|here| here.join(name))
            .map_err(|why| format!("this folder could not be read: {why}. Name one with --out.")),
    }
}
