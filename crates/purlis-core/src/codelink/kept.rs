// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The bundles a desktop keeps of sends that did not land** (#9356, ADR 0078 as amended
//! 2026-12-16): one folder in the app's data folder, [`DIR`], holding, for each runner, project
//! and repository, the last bundle sent and what it was cut against, so a later send of the same
//! work goes under the same send id and resumes. A bundle goes once its send is taken, the
//! person cancels, what it carries or leaves out changes, [`KEPT_FOR`] after it was kept, or its
//! project is closed, and the oldest goes first past [`MOST_BYTES`].
//!
//! **No chat reaches the folder** ([`crate::sandbox`], held before it is made): a chat that wrote
//! a bundle would choose what a runner's clone holds.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::poollimits::Measurement;

/// The folder under the app's data folder.
pub const DIR: &str = "code-kept";

/// How long a bundle is kept: as long as the runner keeps a partial.
pub const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// The most bytes the kept bundles take on this machine.
pub const MOST_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Why [`KEPT_FOR`], [`MOST_BYTES`] and a runner's two partials a repository are what they are.
pub const MEASURED: [(&str, Measurement); 3] = [
    (
        "kept time",
        Measurement {
            on: "not measured",
            found: "none yet: set from B3's measure (#9341)",
            chosen_because: "stated, not measured: a send given up on in the evening is resumed \
                             the next morning",
        },
    ),
    (
        "the desktop's disk bound",
        Measurement {
            on: "not measured",
            found: "none yet: set from B3's measure (#9341)",
            chosen_because: "stated, not measured: one of the largest bundles a send carries by \
                             default, or two of half that",
        },
    ),
    (
        "partials of a repository on a runner",
        Measurement {
            on: "not measured",
            found: "none yet: set from B3's measure (#9341)",
            chosen_because: "stated, not measured: a send ahead and a start, or two windows",
        },
    ),
];

/// **Where the kept bundles are on this machine**, in the app's data folder; `None` where it has
/// no data folder.
pub fn root_here() -> Option<PathBuf> {
    dirs::data_dir().map(|data| data.join(crate::names::BUNDLE_ID.write).join(DIR))
}

/// [`root_here`], on `machine`: what its chats' sandbox holds.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::app_data_bases(machine)
        .first()
        .map(|data| data.join(crate::names::BUNDLE_ID.write).join(DIR))
}

/// Whose send a bundle is: the runner as reached, the project here and the repository in it.
#[derive(Debug, Clone, Copy)]
pub struct For<'a> {
    pub runner: &'a str,
    pub project: &'a Path,
    pub repo: &'a str,
}

impl For<'_> {
    fn name(&self) -> String {
        let mut hash = Sha256::new();
        for part in [self.runner, &self.project.to_string_lossy(), self.repo] {
            hash.update(part.as_bytes());
            hash.update([0]);
        }
        hash.finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Record {
    send_id: String,
    runner: String,
    project: PathBuf,
    /// What the send names and what it was cut against.
    carries: Vec<String>,
    /// Seconds since 1970.
    kept_at: u64,
}

/// What is kept of one runner's repository.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// A bundle of the same work: its send id and its file.
    Same(String, PathBuf),
    /// One of other work, or past its time, now gone: its send id, which the runner may hold.
    Stale(String),
    Nothing,
}

/// The kept bundles in one folder.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    /// The most bytes they take together.
    most: u64,
}

fn seconds(now: SystemTime) -> u64 {
    now.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The folder at `path`, made if it is not, for this user alone.
fn private(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

impl Store {
    pub fn at(root: PathBuf) -> Store {
        Store {
            root,
            most: MOST_BYTES,
        }
    }

    /// This store, keeping at most `most` bytes: a test's own bound.
    #[cfg(any(test, feature = "test-support"))]
    pub fn at_most(self, most: u64) -> Store {
        Store { most, ..self }
    }

    fn bundle(&self, name: &str) -> PathBuf {
        self.root.join(format!("{name}.bundle"))
    }

    fn record(&self, name: &str) -> Option<Record> {
        let text = std::fs::read(self.root.join(format!("{name}.json"))).ok()?;
        serde_json::from_slice(&text).ok()
    }

    fn remove(&self, name: &str) {
        let _ = std::fs::remove_file(self.root.join(format!("{name}.json")));
        let _ = std::fs::remove_file(self.bundle(name));
    }

    /// Every record kept, by its name.
    fn records(&self) -> Vec<(String, Record)> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let file = entry.ok()?.file_name();
                let name = file.to_str()?.strip_suffix(".json")?.to_owned();
                let record = self.record(&name)?;
                Some((name, record))
            })
            .collect()
    }

    /// What is kept of `whose` for a send that carries `carries` now.
    pub fn find(&self, whose: For<'_>, carries: &[String], now: SystemTime) -> Found {
        let name = whose.name();
        let Some(record) = self.record(&name) else {
            return Found::Nothing;
        };
        let in_time = seconds(now).saturating_sub(record.kept_at) < KEPT_FOR.as_secs();
        if in_time && record.carries == carries && self.bundle(&name).is_file() {
            return Found::Same(record.send_id, self.bundle(&name));
        }
        self.remove(&name);
        Found::Stale(record.send_id)
    }

    /// Whether a bundle of `whose` is kept now.
    pub fn keeps(&self, whose: For<'_>) -> bool {
        let name = whose.name();
        self.record(&name).is_some() && self.bundle(&name).is_file()
    }

    /// **Keeps `bundle` as `whose`'s**, under `send_id`, the oldest others going until all are
    /// within the most bytes this store keeps ([`MOST_BYTES`]). One larger than that is not kept.
    pub fn keep(
        &self,
        whose: For<'_>,
        send_id: &str,
        carries: &[String],
        bundle: &Path,
        now: SystemTime,
    ) -> std::io::Result<()> {
        let name = whose.name();
        self.remove(&name);
        let bytes = std::fs::metadata(bundle)?.len();
        if bytes > self.most {
            return Ok(());
        }
        private(&self.root)?;
        self.make_room(self.most - bytes);
        std::fs::copy(bundle, self.bundle(&name))?;
        let record = Record {
            send_id: send_id.to_owned(),
            runner: whose.runner.to_owned(),
            project: whose.project.to_path_buf(),
            carries: carries.to_vec(),
            kept_at: seconds(now),
        };
        let text = serde_json::to_vec(&record).map_err(std::io::Error::other)?;
        std::fs::write(self.root.join(format!("{name}.json")), text)
    }

    /// Removes the oldest bundles until those left take at most `most` bytes.
    fn make_room(&self, most: u64) {
        let mut kept: Vec<(u64, u64, String)> = self
            .records()
            .into_iter()
            .map(|(name, record)| {
                let bytes = std::fs::metadata(self.bundle(&name)).map_or(0, |file| file.len());
                (record.kept_at, bytes, name)
            })
            .collect();
        kept.sort();
        let mut total: u64 = kept.iter().map(|one| one.1).sum();
        for (_, bytes, name) in kept {
            if total <= most {
                return;
            }
            self.remove(&name);
            total -= bytes;
        }
    }

    /// Lets go of `whose`'s.
    pub fn forget(&self, whose: For<'_>) {
        self.remove(&whose.name());
    }

    /// Lets go of every bundle of the project at `project`: it was closed.
    pub fn forget_project(&self, project: &Path) {
        for (name, record) in self.records() {
            if record.project == project {
                self.remove(&name);
            }
        }
    }

    /// **What the app does as it starts**: every bundle past its time goes, and every file no
    /// record names.
    pub fn sweep(&self, now: SystemTime) {
        for (name, record) in self.records() {
            if seconds(now).saturating_sub(record.kept_at) >= KEPT_FOR.as_secs() {
                self.remove(&name);
            }
        }
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let named = path
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(|name| self.record(name).is_some());
            if !named && path.extension().is_none_or(|end| end != "drop") {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// **Notes that `runner` is to be told to let go of `send_id`** before anything else is
    /// asked of it: its link was down at the Cancel.
    pub fn drop_later(&self, runner: &str, send_id: &str) -> std::io::Result<()> {
        private(&self.root)?;
        std::fs::write(self.root.join(format!("{send_id}.drop")), runner)
    }

    /// The send ids `runner` is still to be told to let go of.
    pub fn to_drop(&self, runner: &str) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let id = path
                    .file_name()?
                    .to_str()?
                    .strip_suffix(".drop")?
                    .to_owned();
                (std::fs::read_to_string(&path).ok()? == runner).then_some(id)
            })
            .collect()
    }

    /// The runner was told to let go of `send_id`.
    pub fn dropped(&self, send_id: &str) {
        let _ = std::fs::remove_file(self.root.join(format!("{send_id}.drop")));
    }
}

#[cfg(test)]
#[path = "kept/tests.rs"]
mod tests;
