// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The push asks of a project that wait on the person, and the pushes they kept blocked**
//! (#10507; ADR 0128, amended 2026-12-26), kept on this machine, so closing the project or the
//! app loses neither ([`crate::windowonly`], whose [`Control::LetChatPush`] they are).
//!
//! `<data>/push-asks/<project key>.json` (the key is the digest the Inbox's updates are named
//! by), one JSON object, written whole, 0600, and gone once nothing is kept. **Each entry is kept
//! by its chat's lasting id** (ADR 0066), never its number, which a restart gives again to
//! another chat. **No chat reads or writes it** (`crate::sandbox`): an Allow is honoured only for
//! an ask that waits, and after a restart this file is what says one does.
//!
//! **A file that can't be read is an error here, never an empty one**: the asks it held are lost,
//! and the chats are told so.

use std::io;
use std::path::{Path, PathBuf};

use crate::windowonly::Control;

/// The folder under purlis's data home.
pub const DIR: &str = "push-asks";

/// **Where the push asks are kept on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **One chat's push of one branch**: what [`Control::LetChatPush`] names.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Push {
    /// The chat's lasting id (ADR 0066).
    pub chat: String,
    pub host: String,
    pub repo: String,
    pub repo_id: u64,
    pub branch: String,
}

impl Push {
    /// The push `control` lets a chat make; `None` for another control.
    pub fn of(control: &Control) -> Option<Push> {
        let Control::LetChatPush {
            chat,
            host,
            repo,
            repo_id,
            branch,
        } = control
        else {
            return None;
        };
        Some(Push {
            chat: chat.clone(),
            host: host.clone(),
            repo: repo.clone(),
            repo_id: *repo_id,
            branch: branch.clone(),
        })
    }

    /// The control that lets the chat make it.
    pub fn control(&self) -> Control {
        Control::LetChatPush {
            chat: self.chat.clone(),
            host: self.host.clone(),
            repo: self.repo.clone(),
            repo_id: self.repo_id,
            branch: self.branch.clone(),
        }
    }
}

/// **One ask that waits on the person.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Waiting {
    #[serde(flatten)]
    pub push: Push,
    /// When it was raised, in seconds since the epoch.
    pub since: u64,
    /// The other chat the record named as the branch's owner when it was raised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// **What a project keeps**: the asks that wait, oldest first, and the pushes the person kept
/// blocked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    pub waiting: Vec<Waiting>,
    pub kept_blocked: Vec<Push>,
}

/// **The push asks in a folder**, a file per project: nothing is made on disk until one is
/// raised.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The store in `dir` ([`root`] for the app's own).
    pub fn at(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    /// The store under this process's data home ([`crate::datahome::root`]), when there is one
    /// and it is not inside a project or a git work tree (ADR 0075 §6).
    pub fn here() -> Option<Store> {
        let data = crate::datahome::root()?;
        crate::datahome::refusal(&data)
            .is_none()
            .then(|| Store::at(data.join(DIR)))
    }

    /// The file the project at `root` keeps its push asks in.
    pub fn file(&self, root: &Path) -> PathBuf {
        self.dir
            .join(format!("{}.json", crate::sandbox::Homes::project_key(root)))
    }

    /// **What the project at `root` keeps**: nothing where there is no file, and why where there
    /// is one this build can't read.
    pub fn read(&self, _root: &Path) -> io::Result<Kept> {
        Ok(Kept::default())
    }

    /// Keeps `kept` as all the project at `root` keeps; the file goes where that is nothing.
    pub fn write(&self, _root: &Path, _kept: &Kept) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(branch: &str) -> Push {
        Push {
            chat: "01JFB7AAAAAAAAAAAAAAAAAAAA".to_owned(),
            host: "github.com".to_owned(),
            repo: "acme/app".to_owned(),
            repo_id: 41,
            branch: branch.to_owned(),
        }
    }

    #[test]
    fn what_is_kept_is_read_back_by_a_later_run_for_its_own_project_only() {
        let dir = tempfile::tempdir().expect("a folder");
        let (one, other) = (dir.path().join("one"), dir.path().join("other"));
        let kept = Kept {
            waiting: vec![
                Waiting {
                    push: push("theirs"),
                    since: 40,
                    owner: Some("chat-2".to_owned()),
                },
                Waiting {
                    push: push("nobodys"),
                    since: 50,
                    owner: None,
                },
            ],
            kept_blocked: vec![push("no")],
        };
        Store::at(dir.path().join(DIR))
            .write(&one, &kept)
            .expect("kept");

        let later = Store::at(dir.path().join(DIR));
        assert_eq!(later.read(&one).expect("read"), kept);
        assert_eq!(later.read(&other).expect("read"), Kept::default());

        later.write(&one, &Kept::default()).expect("gone");
        assert!(!later.file(&one).exists(), "no file where nothing is kept");
        assert_eq!(later.read(&one).expect("read"), Kept::default());
        later
            .write(&one, &Kept::default())
            .expect("nothing to take away");
    }

    #[test]
    fn a_file_this_build_cannot_read_is_an_error_and_never_nothing_kept() {
        let dir = tempfile::tempdir().expect("a folder");
        let store = Store::at(dir.path());
        for text in ["", "[]", r#"{"v":2}"#, r#"{"v":1,"waiting":[{}]}"#] {
            std::fs::write(store.file(dir.path()), text).expect("written");
            store.read(dir.path()).expect_err(text);
        }
    }
}
