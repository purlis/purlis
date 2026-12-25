// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Where a wrapped chat's own temporary folder is made** (#10429): in the system's temporary
//! folder, but on a pool's runner on the volume its home is on.
//!
//! A Docker pool's runner has a small `tmpfs` at `/tmp`, mounted `noexec`. A chat's builds and
//! tests put programs in `$TMPDIR` and run them, which stopped there, as did the shims purlis
//! itself writes in that folder. What was written there was held in the runner's memory, which
//! its chats share. A cluster's runner has `/tmp` in its container's own layer, whose limit ends
//! the whole pod. So on either, a chat's folder is made in [`DIR`] in the runner's home.
//!
//! **The sandbox's rules are the same wherever it is**: the chat writes its own folder and no
//! other chat's, and what it runs there is wrapped as all it runs is.
//!
//! **Removed with the chat.** A runner's volume outlives a host that was killed, as `/tmp` did
//! not, so what one left is removed as the next host first holds a project ([`Place::sweep`]).

use std::path::{Path, PathBuf};

/// The folder in a runner's home its chats' temporary folders are made in. Short, since a chat's
/// programs make unix sockets below it, and a socket's path holds about 100 bytes.
pub const DIR: &str = ".purlis-tmp";

/// What a chat's temporary folder is named with.
const PREFIX: &str = "charter-chat-";

/// What decides where a chat's temporary folder is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The system's temporary folder.
    pub system: PathBuf,
    /// Whether a program in [`Self::system`] may be run.
    pub runs_programs: bool,
    /// This user's home.
    pub home: Option<PathBuf>,
    /// Whether this is a pool's runner.
    pub on_a_pool: bool,
}

impl Place {
    /// This machine's.
    pub fn this() -> Place {
        let system = std::env::temp_dir();
        Place {
            runs_programs: runs_programs(&system),
            system,
            home: super::Machine::this().home,
            on_a_pool: super::tools::pool_image().is_some(),
        }
    }

    /// The folder a chat's own is made in.
    pub fn base(&self) -> PathBuf {
        match &self.home {
            Some(home) if (self.on_a_pool || !self.runs_programs) && home.is_absolute() => {
                home.join(DIR)
            }
            _ => self.system.clone(),
        }
    }

    /// The folder chats' own are made in where that is not the system's: **chats write there as in
    /// `/tmp`**, so each list of the folders a chat may write holds it too.
    pub fn beyond_the_systems() -> Option<PathBuf> {
        let here = Place::this();
        let base = here.base();
        (base != here.system).then_some(base)
    }

    /// A new temporary folder of a chat's own, removed when dropped.
    /// In the system's folder where [`Self::base`] cannot be had, or is a link.
    pub fn make(&self) -> std::io::Result<tempfile::TempDir> {
        let new = || {
            let mut new = tempfile::Builder::new();
            new.prefix(PREFIX);
            new
        };
        let base = self.base();
        if base == self.system {
            return new().tempdir_in(base);
        }
        own_folder(&base)
            .and_then(|()| new().tempdir_in(&base))
            .or_else(|why| {
                tracing::warn!(
                    "purlis: a chat's temporary folder is in {}, not {} ({why})",
                    self.system.display(),
                    base.display()
                );
                new().tempdir_in(&self.system)
            })
    }

    /// Removes what a host that was killed left. Called as a pool's host first holds a project,
    /// having started no chat, and where no other host here runs one.
    pub fn sweep(&self) {
        let base = self.base();
        if !self.on_a_pool || base == self.system || own_folder(&base).is_err() {
            return;
        }
        for left in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let ours = left
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(PREFIX))
                && left.file_type().is_ok_and(|kind| kind.is_dir());
            if ours && let Err(why) = std::fs::remove_dir_all(left.path()) {
                tracing::warn!(
                    "purlis: {}, left by a chat, was not removed ({why})",
                    left.path().display()
                );
            }
        }
    }
}

/// Makes `folder` where it is not there, this user's alone. An error where a link, or anything
/// but a folder, is in its place.
fn own_folder(folder: &Path) -> std::io::Result<()> {
    purlis_same_user::private_directory(folder)
}

/// Whether the file system at `folder` lets a program in it be run. Where it cannot be read, yes.
#[cfg(target_os = "linux")]
fn runs_programs(folder: &Path) -> bool {
    !rustix::fs::statvfs(folder)
        .is_ok_and(|at| at.f_flag.contains(rustix::fs::StatVfsMountFlags::NOEXEC))
}

#[cfg(not(target_os = "linux"))]
fn runs_programs(_folder: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(home: &Path, system: &Path) -> Place {
        Place {
            system: system.to_path_buf(),
            runs_programs: true,
            home: Some(home.to_path_buf()),
            on_a_pool: false,
        }
    }

    #[test]
    fn a_chat_on_a_desktop_keeps_the_systems_temporary_folder() {
        let here = place(Path::new("/nonexistent-home"), Path::new("/tmp"));
        assert_eq!(here.base(), Path::new("/tmp"));
    }

    #[test]
    fn a_chat_on_a_pools_runner_has_its_temporary_folder_on_the_home_volume() {
        let here = Place {
            on_a_pool: true,
            ..place(Path::new("/home/purlis"), Path::new("/tmp"))
        };
        assert_eq!(here.base(), Path::new("/home/purlis/.purlis-tmp"));
    }

    #[test]
    fn a_chat_is_given_no_temporary_folder_its_programs_cannot_run_in() {
        let here = Place {
            runs_programs: false,
            ..place(Path::new("/nonexistent-home"), Path::new("/tmp"))
        };
        assert_eq!(here.base(), Path::new("/nonexistent-home/.purlis-tmp"));
    }

    #[test]
    fn each_chats_folder_is_its_own_and_goes_with_it() {
        let (home, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let here = Place {
            on_a_pool: true,
            ..place(home.path(), system.path())
        };
        let (one, other) = (here.make().unwrap(), here.make().unwrap());
        assert_ne!(one.path(), other.path());
        assert!(one.path().starts_with(home.path().join(DIR)));
        let was = one.path().to_path_buf();
        drop(one);
        assert!(!was.exists());
        assert!(other.path().is_dir());
    }

    #[test]
    fn a_home_that_cannot_be_written_leaves_the_chat_the_systems_folder() {
        let (dir, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let not_a_folder = dir.path().join("home");
        std::fs::write(&not_a_folder, "").unwrap();
        let here = Place {
            on_a_pool: true,
            ..place(&not_a_folder, system.path())
        };
        assert!(here.make().unwrap().path().starts_with(system.path()));
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_is_never_made_through_a_link() {
        let (home, system, elsewhere) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        std::os::unix::fs::symlink(elsewhere.path(), home.path().join(DIR)).unwrap();
        let here = Place {
            on_a_pool: true,
            ..place(home.path(), system.path())
        };
        let made = here.make().unwrap();
        assert!(made.path().starts_with(system.path()));
        assert_eq!(std::fs::read_dir(elsewhere.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_starting_runner_removes_only_the_chat_folders_a_killed_host_left() {
        let (home, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let here = Place {
            on_a_pool: true,
            ..place(home.path(), system.path())
        };
        let left = here.make().unwrap().keep();
        std::fs::write(left.join("built"), "x").unwrap();
        let not_ours = home.path().join(DIR).join("notes");
        std::fs::create_dir_all(&not_ours).unwrap();
        here.sweep();
        assert!(!left.exists());
        assert!(not_ours.is_dir());
    }

    #[test]
    fn a_desktops_start_removes_no_chat_folder() {
        let (home, system) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let here = place(home.path(), system.path());
        let another_chats = here.make().unwrap();
        here.sweep();
        assert!(another_chats.path().is_dir());
    }

    /// Run by the one below on a pool's runner.
    #[test]
    fn on_a_pool_every_list_of_what_chats_write_holds_their_folder() {
        if super::super::tools::pool_image().is_none() {
            return;
        }
        let base = Place::beyond_the_systems().expect("a pool's chats have their own");
        assert!(super::super::program::temp_roots(&[]).contains(&base));
        assert!(super::super::tools::temp_folders().contains(&base));
        assert!(
            crate::tlsroute::folders_chats_write(Path::new("/nonexistent-home")).contains(&base)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pools_chats_folder_is_in_every_list_of_what_chats_write() {
        let image = std::ffi::OsStr::new("ghcr.io/purlis/runner:1");
        crate::testrun::rerun(
            &[
                "sandbox::chattmp::tests::on_a_pool_every_list_of_what_chats_write_holds_their_folder",
            ],
            &[(super::super::tools::POOL_IMAGE_VAR, image)],
        );
    }
}
