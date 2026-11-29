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
            crate::voice::err(said);
            ExitCode::FAILURE
        }
    }
}

fn write(out: Option<&Path>) -> Result<(), String> {
    let now = jiff::Timestamp::now();
    let name = diagnostics::file_name(now);
    let path = where_to(out, &name)?;
    // Where it was written, as the person can find it: the name alone in the folder this runs in,
    // else the place they named.
    let shown = match out {
        None => name.clone(),
        Some(_) => path.display().to_string(),
    };
    let in_a_chat = crate::gradelink::in_a_chat(&purlis_core::envvar::var);
    // The log's lines are worth keeping when the pools cannot be read: the file says none, and
    // the terminal why.
    let pools = crate::pool::every_standing(in_a_chat).unwrap_or_else(|why| {
        crate::voice::info(format!("No pool is in the file: {why}."));
        Vec::new()
    });
    let said = Diagnostics::gather(purlis_core::applog::dir().as_deref(), pools, now);
    let text = serde_json::to_string_pretty(&said).map_err(|why| why.to_string())?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // Its owner's alone, as any file purlis writes of the person's is.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(|why| match why.kind() {
        std::io::ErrorKind::AlreadyExists => format!(
            "{shown} is already there, so nothing was written. Name another file with --out."
        ),
        _ => format!("{shown} could not be written: {why}"),
    })?;
    file.write_all(text.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .map_err(|why| format!("{shown} could not be written: {why}"))?;
    let counted = purlis_core::counts::counted;
    // Left in a project's folder, the next `purlis save` would commit it with the rest.
    // Both as the disk resolves them: a folder has more than one spelling (`/tmp` on macOS).
    let resolved = |folder: &Path| std::fs::canonicalize(folder).ok();
    let here = std::env::current_dir()
        .ok()
        .and_then(|here| resolved(&here));
    let in_this_folder = here.is_some() && path.parent().and_then(resolved) == here;
    let saved = if in_this_folder {
        " It is in this folder: in a workspace, `purlis save` could commit it, so move it out or \
         delete it once it is attached."
    } else {
        ""
    };
    crate::voice::ok(format!(
        "Wrote {}: {} from the last {} days, the standing of {}, the link's tries and the \
         versions. purlis sent it nowhere: read it, then attach it where you choose.{saved}",
        shown,
        counted(said.steps.len(), "remote start step", "remote start steps"),
        diagnostics::DAYS,
        counted(said.pools.len(), "pool", "pools"),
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
