// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sign-ins to a pool's profiles running in terminals of this machine** (#10428): each is
//! a `purlis profile sign-in --pool` of its own, typed by the person or by *Open in terminal*, and
//! runs on the pool's runner as no chat does, so the runner's list of what runs there does not name
//! it. While one runs, no draining runner of its pool is removed.
//!
//! - **Its process holds the lock on a file of its own** ([`FOLDER`], in the session host's folder,
//!   which chats are denied), so it counts for as long as the process lives and no longer: a tab
//!   left open after its sign-in ended, was stopped or was killed keeps nothing.
//! - **One left at its prompt counts no longer than the pool's *Longest sign-in***
//!   ([`crate::runners::longest_login_of`]), as one the window drives is ended then.
//! - **It is noted before the pool's runner is looked up** ([`begin`]). A runner is kept draining
//!   before any look asks [`running_on`], so a sign-in that look misses begins after it, and is
//!   given the pool's new runner.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::filelock::Held;

/// The folder of the files, in the session host's own ([`crate::machine::charterd`]).
pub const FOLDER: &str = "pool-sign-ins";

/// What parts a pool's name, which never holds it, from the rest of a file's name.
const PART: char = '@';

/// **A sign-in running in a terminal**, for as long as this is held.
#[derive(Debug)]
pub struct Running {
    file: PathBuf,
    _held: Held,
}

impl Drop for Running {
    fn drop(&mut self) {
        // One left behind by a process that was killed is unlocked, so it counts for nothing.
        let _ = std::fs::remove_file(&self.file);
    }
}

fn folder(config_root: &Path) -> PathBuf {
    crate::machine::charterd(config_root).join(FOLDER)
}

/// Whether `pool` can name a pool: lower-case letters, digits and dashes.
fn a_pool(pool: &str) -> bool {
    !pool.is_empty()
        && pool
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// **Notes that a sign-in on pool `pool` runs in this process's terminal**, until what it answers
/// is dropped or the process ends. Called before the pool's runner is looked up.
pub fn begin(config_root: &Path, pool: &str) -> io::Result<Running> {
    if !a_pool(pool) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("\"{}\" is no pool's name", crate::shown::short(pool)),
        ));
    }
    let folder = folder(config_root);
    purlis_same_user::PrivateDirectory::open(&folder)?;
    // A look that came between a file's making and its lock took it for one left behind.
    for _ in 0..TRIES {
        let running = begun_in(&folder, pool)?;
        if running.file.exists() {
            return Ok(running);
        }
    }
    Err(io::Error::other("its file was taken away each time"))
}

/// How often [`begin`] makes its file again.
const TRIES: u32 = 5;

/// How long a new file's lock is waited for: a look holds it for as long as it takes to remove it.
const LOCK_WAIT: Duration = Duration::from_secs(1);

fn begun_in(folder: &Path, pool: &str) -> io::Result<Running> {
    let mut drawn = [0u8; 8];
    getrandom::fill(&mut drawn).map_err(|why| io::Error::other(why.to_string()))?;
    let drawn: String = drawn.iter().map(|byte| format!("{byte:02x}")).collect();
    let file = folder.join(format!("{pool}{PART}{drawn}"));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let made = crate::contain::nofollow(&mut options).open(&file)?;
    let held = crate::filelock::lock_within(made, LOCK_WAIT, "a sign-in's own file")?;
    Ok(Running { file, _held: held })
}

/// **Whether a sign-in on pool `pool` runs in a terminal of this machine now**, begun no longer
/// ago than the pool's *Longest sign-in*. One whose process ended counts for nothing, and its file
/// is taken away.
pub fn running_on(config_root: &Path, pool: &str) -> bool {
    let longest = crate::runners::longest_login_of(config_root, pool);
    let Ok(files) = std::fs::read_dir(folder(config_root)) else {
        return false;
    };
    // Every file is looked at, so what killed ones left goes.
    files.flatten().fold(false, |running, file| {
        let its_own = file
            .file_name()
            .to_str()
            .and_then(|name| name.split_once(PART))
            .is_some_and(|(of, _)| of == pool);
        running | (its_own && runs(&file.path(), longest))
    })
}

/// Whether the process that made `file` still holds it, no longer than `longest` after.
fn runs(file: &Path, longest: Duration) -> bool {
    let mut options = OpenOptions::new();
    options.write(true);
    let Ok(opened) = crate::contain::nofollow(&mut options).open(file) else {
        return false;
    };
    match opened.try_lock() {
        Ok(()) => {
            // Its process ended, or has only just made it: then it makes another ([`begin`]).
            let _free = Held::locked(opened);
            let _ = std::fs::remove_file(file);
            false
        }
        Err(std::fs::TryLockError::WouldBlock) => began_within(&opened, longest),
        Err(std::fs::TryLockError::Error(why)) => {
            tracing::warn!("purlis: a sign-in in a terminal could not be looked at: {why}");
            false
        }
    }
}

/// Whether `file` was made no longer than `longest` ago; so it is where the clock says it is yet to
/// be made.
fn began_within(file: &File, longest: Duration) -> bool {
    file.metadata()
        .and_then(|found| found.modified())
        .is_ok_and(|made| made.elapsed().map_or(true, |since| since <= longest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(config: &Path) -> usize {
        std::fs::read_dir(folder(config)).map_or(0, Iterator::count)
    }

    #[test]
    fn a_sign_in_in_a_terminal_counts_on_its_own_pool_until_it_ends() {
        let config = tempfile::tempdir().unwrap();
        assert!(!running_on(config.path(), "builds"));

        let first = begin(config.path(), "builds").unwrap();
        let second = begin(config.path(), "builds").unwrap();
        assert!(running_on(config.path(), "builds"));
        assert!(!running_on(config.path(), "build"));
        assert!(!running_on(config.path(), "builds-2"));

        drop(first);
        assert!(running_on(config.path(), "builds"), "the other one runs");
        drop(second);
        assert!(!running_on(config.path(), "builds"));
        assert_eq!(files(config.path()), 0);
    }

    /// A killed process lets go of its lock and leaves its file.
    #[test]
    fn what_a_killed_sign_in_left_counts_for_nothing_and_goes() {
        let config = tempfile::tempdir().unwrap();
        let running = begin(config.path(), "builds").unwrap();
        running._held.unlock().unwrap();

        assert!(!running_on(config.path(), "builds"));
        assert_eq!(files(config.path()), 0);
    }

    #[test]
    fn a_sign_in_left_at_its_prompt_counts_no_longer_than_the_pools_longest() {
        let config = tempfile::tempdir().unwrap();
        let running = begin(config.path(), "builds").unwrap();
        let longest = crate::runners::longest_login_of(config.path(), "builds");
        let began = |ago: Duration| {
            running
                ._held
                .set_modified(std::time::SystemTime::now() - ago)
                .unwrap();
        };

        began(longest - Duration::from_secs(60));
        assert!(running_on(config.path(), "builds"));
        began(longest + Duration::from_secs(60));
        assert!(!running_on(config.path(), "builds"));
    }

    #[test]
    fn a_name_no_pool_has_is_refused() {
        let config = tempfile::tempdir().unwrap();
        for name in ["", "../up", "a@b", "Builds"] {
            assert!(begin(config.path(), name).is_err(), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn its_folder_and_file_are_this_users_alone() {
        use std::os::unix::fs::PermissionsExt;
        let config = tempfile::tempdir().unwrap();
        let running = begin(config.path(), "builds").unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder(config.path())), 0o700);
        assert_eq!(mode(&running.file), 0o600);
    }
}
