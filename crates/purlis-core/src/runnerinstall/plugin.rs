// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **purlis's plugin put beside a purlis installed over SSH** (#10416; ADR 0078 §5 as amended
//! 2026-12-25): `<config>/server/<version>/plugin`, where its host looks for what it arms a chat
//! with ([`crate::plugin_install::bundle_beside`]). Without it a sandboxed Claude Code chat is
//! refused.
//!
//! **The plugin is code every chat runs, so it is held to what the binary is held to.** Its files
//! are compiled into the binary (`build.rs`), so the release's signature over the binary is over
//! them too, and so is the digest the binary is placed by ([`super::settle_command`]). Nothing
//! else is sent or downloaded: the placed binary writes its own files ([`place_here`], `purlis
//! bridge --place-plugin`), and a version is always beside the plugin it was built with.
//!
//! - **It is checked at every install**, as the binary there is hashed again: a folder that is not
//!   exactly these files, one more, one less or a link among them, is replaced whole.
//! - **It is never seen half-written**: it is made under a temporary name in the version's folder,
//!   read back, then renamed. An install whose turn it is does not touch one that is right already,
//!   since a host's chats read it.
//! - **It is the one its host uses**: a version is armed from its own folder and no other
//!   ([`super::is_one_of_several`]).
//! - **It goes with its version**: [`super::prune`] removes the version's whole folder.
//!
//! As with the binary, this guards the way there, not the machine from its own account.

use std::collections::BTreeSet;
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

mod files {
    include!(concat!(env!("OUT_DIR"), "/plugin_files.rs"));
}

/// The plugin's files, each by its path below the plugin's folder.
pub use files::FILES;

/// The plugin's folder in its version's.
pub const FOLDER: &str = "plugin";

/// The start of the temporary folder's name a plugin is made in, in its version's folder.
const MAKING: &str = ".plugin-";

/// **This binary's plugin put beside it**, where it is installed as a version under the machine
/// store this process resolves; refused, in words, where it is not.
pub fn place_here() -> Result<(), String> {
    let installed = crate::machine::config_root_unheld().and_then(|config| {
        let version = super::version_of_binary(&config, &std::env::current_exe().ok()?)?;
        let server = crate::machine::dir(&config).join(super::SERVER_DIR);
        Some(server.join(version))
    });
    let folder = installed.ok_or(
        "this purlis isn't installed as a version on this runner, so it puts no plugin beside it",
    )?;
    place_in(&folder).map_err(|why| format!("its plugin could not be put beside it: {why}"))
}

/// How long an install waits for another that is putting the same plugin there: less than its
/// desktop waits for it ([`crate::sshroute::SIGN_IN_WITHIN`]).
const TURN: std::time::Duration = std::time::Duration::from_secs(20);

/// **This binary's plugin put in `version_folder`**, where it is not there exactly already. One
/// install at a time: a second waits, then finds the first's.
///
/// They take turns by a lock on a file beside the plugin, `plugin.lock`, and not on the version's
/// folder: a folder can't be opened for writing, which an exclusive lock can need on a network
/// drive (#10496).
pub fn place_in(version_folder: &Path) -> io::Result<()> {
    // Taking the lock would make the folder of a version that is not there.
    std::fs::metadata(version_folder)?;
    let plugin = version_folder.join(FOLDER);
    let turn = crate::filelock::beside(&plugin, TURN, "this version's plugin");
    place_with(version_folder, turn)
}

/// [`place_in`], with the `turn` it was given. **Where the filesystem has no locks it goes on
/// without one**: each install makes a copy of its own and renames it into place, and one that is
/// beaten to it finds the other's ([`put`]).
fn place_with(version_folder: &Path, turn: io::Result<crate::filelock::Held>) -> io::Result<()> {
    let _turn = match turn {
        Ok(held) => Some(held),
        Err(why) if crate::filelock::cannot_flock(&why) => None,
        Err(why) => return Err(why),
    };
    let plugin = version_folder.join(FOLDER);
    if is_whole(&plugin) {
        return Ok(());
    }
    // This user's alone, and removed however this ends, with what was there before.
    let making = tempfile::Builder::new()
        .prefix(MAKING)
        .tempdir_in(version_folder)?;
    let made = making.path().join("made");
    write_into(&made)?;
    if !is_whole(&made) {
        return Err(io::Error::other(
            "what was written is not what was read back",
        ));
    }
    put(&made, &plugin, &making.path().join("before"))
}

/// `made` put at `plugin`, what is there moved to `before`, and back where that fails. It is no
/// failure where a whole one is there then, as where another install put its own there meanwhile.
fn put(made: &Path, plugin: &Path, before: &Path) -> io::Result<()> {
    match std::fs::rename(plugin, before) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
    }
    std::fs::rename(made, plugin).or_else(|why| {
        // Moves nothing where there was none, or where another's is there now.
        let _ = std::fs::rename(before, plugin);
        if is_whole(plugin) { Ok(()) } else { Err(why) }
    })
}

/// The folders [`FILES`] are in, below the plugin's own, each after the one it is in.
fn folders() -> BTreeSet<PathBuf> {
    FILES
        .iter()
        .flat_map(|(path, _)| Path::new(path).ancestors().skip(1))
        .filter(|folder| !folder.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect()
}

/// [`FILES`] written into `plugin`, which is made for them, each this user's alone.
fn write_into(plugin: &Path) -> io::Result<()> {
    let mut private = std::fs::DirBuilder::new();
    private.mode(0o700);
    private.create(plugin)?;
    for folder in folders() {
        private.create(plugin.join(folder))?;
    }
    for (path, text) in FILES {
        std::fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(plugin.join(path))?
            .write_all(text.as_bytes())?;
    }
    Ok(())
}

/// **Whether `plugin` holds exactly [`FILES`]**: each a file of its own with its text, in folders
/// of its own, nothing beside them, no link anywhere and nothing another user may write, whose own
/// it is included.
fn is_whole(plugin: &Path) -> bool {
    fn this_users_alone(there: &std::fs::Metadata) -> bool {
        there.uid() == rustix::process::geteuid().as_raw() && there.mode() & 0o022 == 0
    }
    /// What is below `at`, by its path below `plugin`, or `None` where something can't be read or
    /// is none of the plugin's.
    fn holds(plugin: &Path, at: &Path, found: &mut BTreeSet<PathBuf>) -> Option<()> {
        for entry in std::fs::read_dir(plugin.join(at)).ok()? {
            let below = at.join(entry.ok()?.file_name());
            let there = std::fs::symlink_metadata(plugin.join(&below)).ok()?;
            if !this_users_alone(&there) {
                return None;
            }
            if there.is_dir() {
                holds(plugin, &below, found)?;
            } else {
                let (_, text) = FILES.iter().find(|(path, _)| Path::new(path) == below)?;
                // Its length first, so a file is read only where it could be the one.
                let same = there.is_file()
                    && there.len() == text.len() as u64
                    && std::fs::read(plugin.join(&below)).ok()? == text.as_bytes();
                if !same {
                    return None;
                }
            }
            found.insert(below);
        }
        Some(())
    }
    let mut found = BTreeSet::new();
    let of_its_own = std::fs::symlink_metadata(plugin)
        .is_ok_and(|there| there.is_dir() && this_users_alone(&there));
    let mut expected = folders();
    expected.extend(FILES.iter().map(|(path, _)| PathBuf::from(path)));
    of_its_own && holds(plugin, Path::new(""), &mut found).is_some() && found == expected
}

#[cfg(test)]
mod tests;
