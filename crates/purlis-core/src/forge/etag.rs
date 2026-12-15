// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The native transport's ETag store (ADR 0070 §3): what makes a repeated `GET` a conditional
//! request, so an unchanged answer is a `304` with no body: not counted against a GitHub
//! account's limit, and one request on GitLab, which counts every request ([`super::budget`]).
//!
//! **Per account, and the native transport's alone.** A store holds what one account's token
//! fetched, keyed by the request's path and query. Only [`super::http::Http`] reads or writes
//! one, and only a human in the window resolves to it, so an answer fetched with the human's
//! token is never handed to a chat's call or to a CLI call, which may be logged in as someone
//! else. It is **separate from FW-7's item cache**, which sits above the traits and holds
//! neutral items, not raw answers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use super::backend::Account;

/// One stored answer: its ETag, the body, and the `Link` header that paginates it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Stored {
    pub etag: String,
    pub link: Option<String>,
    pub body: String,
    /// Whether `body` is the whole answer. `false` for a tag kept alone: a read that tells a
    /// `304` by its status ([`super::transport::Conditional::keep_body`]). A `304` for a read that
    /// wants the body is then asked again, unconditionally.
    #[serde(default = "whole")]
    pub whole: bool,
}

fn whole() -> bool {
    true
}

/// **The most of an answer's body kept beside its ETag** (design §4.5): a larger answer a read
/// wants whole is not kept at all, so no stored answer is ever megabytes. A changed page of a
/// busy repo's closed list measured 2.2 MB untrimmed (C1's review).
pub const MOST_KEPT: usize = 256 * 1024;

/// An ETag store for one account.
pub trait EtagStore: Send + Sync {
    fn get(&self, key: &str) -> Option<Stored>;
    fn put(&self, key: &str, stored: Stored);
}

/// An [`EtagStore`] that lives as long as the process.
#[derive(Default)]
pub struct MemoryEtags(Mutex<HashMap<String, Stored>>);

impl EtagStore for MemoryEtags {
    fn get(&self, key: &str) -> Option<Stored> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn put(&self, key: &str, stored: Stored) {
        if let Ok(mut map) = self.0.lock() {
            map.insert(key.to_string(), stored);
        }
    }
}

/// An [`EtagStore`] in the machine tier: `<config>/forge-etags/v3/native-<account>/`, one file
/// per request, named by the SHA-256 of its path and query. Machine, device-bound and
/// rebuildable (`docs/plane-format.md`). A file that cannot be read or written is a miss, never
/// an error.
pub struct EtagDir {
    dir: PathBuf,
}

/// Where every account's store lives under the machine store `config_root`. A chat's sandbox
/// denies it to read and to write (`sandbox::Denied`, the human-powers class): what is in it was
/// fetched with the human's sign-in token.
pub fn root(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(DIR)
}

/// The store's folder inside charter's directory in the config home.
pub const DIR: &str = "forge-etags";

/// **The store's layout, a folder of [`root`]** (#9674): the only entry of `root` this build
/// reads or keeps. Builds before #9674 kept their stores straight under `root`, and some kept a
/// GitLab project record holding its runners registration token there; builds before #9685
/// kept theirs in `v2`, where a GitLab group's own record, which may hold the group's token,
/// was kept. A new layout is never read in an earlier one's place, and
/// [`sweep_earlier_layouts`] removes those.
pub const LAYOUT: &str = "v3";

/// **Remove every store an earlier layout left under the machine store `config_root`**
/// (#9674): every entry of [`root`] but [`LAYOUT`]. The store is rebuildable, so what goes
/// costs one full answer per request. Nothing that cannot be removed is an error: the next
/// sweep tries again.
pub fn sweep_earlier_layouts(config_root: &Path) {
    let root = root(config_root);
    for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        if entry.file_name() == LAYOUT {
            continue;
        }
        let path = entry.path();
        let _ = match entry.file_type() {
            Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(&path),
            _ => std::fs::remove_file(&path),
        };
    }
}

impl EtagDir {
    /// The store for what the native transport fetched as `account`, under the machine store
    /// `config_root`. The directory names the transport as well as the account, so nothing a
    /// different identity fetched can share it.
    pub fn for_native(config_root: &Path, account: &Account) -> EtagDir {
        EtagDir {
            dir: root(config_root)
                .join(LAYOUT)
                .join(format!("native-{}", account.key())),
        }
    }

    fn file(&self, key: &str) -> PathBuf {
        let digest = Sha256::digest(key.as_bytes());
        let name: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        self.dir.join(format!("{name}.json"))
    }
}

impl EtagStore for EtagDir {
    fn get(&self, key: &str) -> Option<Stored> {
        let text = std::fs::read_to_string(self.file(key)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn put(&self, key: &str, stored: Stored) {
        let Ok(text) = serde_json::to_string(&stored) else {
            return;
        };
        let _ = write_private(&self.dir, &self.file(key), text.as_bytes());
    }
}

/// Write `bytes` to `file` in `dir` whole, the directory `0700` and the file `0600` on unix:
/// written beside it, then renamed over it.
pub(super) fn write_private(dir: &Path, file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    std::io::Write::write_all(&mut temp, bytes)?;
    temp.persist(file).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::Kind;

    #[test]
    fn an_account_key_is_one_safe_path_segment() {
        let account = Account {
            kind: Kind::GitHub,
            host: "ghe.example.com:8443".into(),
            login: "../me".into(),
        };
        assert_eq!(account.key(), "github-ghe.example.com_8443-.._me");
        let dir = EtagDir::for_native(Path::new("/c"), &account);
        assert_eq!(
            dir.dir,
            Path::new("/c/charter/forge-etags/v3/native-github-ghe.example.com_8443-.._me")
        );
    }

    #[test]
    fn a_stored_answer_survives_the_store_being_opened_again() {
        let root = tempfile::tempdir().unwrap();
        let account = Account {
            kind: Kind::GitHub,
            host: "github.com".into(),
            login: "octocat".into(),
        };
        let stored = Stored {
            etag: "\"v1\"".into(),
            link: None,
            body: "[]".into(),
            whole: true,
        };
        EtagDir::for_native(root.path(), &account).put("repos/o/r/pulls/1", stored.clone());
        assert_eq!(
            EtagDir::for_native(root.path(), &account).get("repos/o/r/pulls/1"),
            Some(stored)
        );
    }
}
