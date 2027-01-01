// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The requests of a project that wait in a merge queue or train** (#9463, #9491), kept on
//! this machine: a press put each there, or the app's watch found it there. No ask waits on such
//! a request any more, but what it lands into is still its base, so the forge route refuses a
//! chat's retarget of it until the forge says it landed or left. Kept in a file, so closing the
//! project or the app does not let one go that is queued still.
//!
//! `<data>/merge-queued/<project key>.json` (the key is the digest the Inbox's updates are named
//! by), one JSON object, written whole, 0600, and gone once nothing is queued. **Each request
//! keeps the lasting ids of the chats told how it ends** (#9957), never their numbers, which a
//! restart gives again to other chats. **No chat reads or
//! writes it** (`crate::sandbox`): one that wrote it could take its own request off the list.
//! **A file this build cannot read is answered as [`Unread`]** (#10670), never as nothing queued: a
//! push to a branch with an open request waits for the person to repair it.

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use crate::forge::pr::Repo as OnForge;
use crate::forge::{Forge, Kind};
use crate::mergehold::MergeKey;

/// The folder under purlis's data home.
pub const DIR: &str = "merge-queued";

/// The version of the file.
const V: u32 = 1;

/// The most bytes a project's file is read to: thousands of requests.
const MOST_BYTES: u64 = 4 * 1024 * 1024;

/// **Where the queued requests are kept on `machine`**: [`DIR`] in purlis's data home.
pub fn root(machine: &crate::sandbox::Machine) -> Option<PathBuf> {
    crate::sandbox::Homes::charter_data(machine).map(|data| data.join(DIR))
}

/// **One request in a merge queue or train**: where it stood when it was found there, and the
/// forge and repo it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub key: MergeKey,
    pub on: OnForge,
}

/// **One request in a merge queue or train, and the chats told how it ends there** (#9957): each
/// by its lasting id (ADR 0066).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub queued: Queued,
    pub chats: Vec<String>,
    /// The chat whose merge, carried without the person, queued it, and the chat that pushed its
    /// head (#10670), each by its lasting id. Empty for one no chat's merge queued.
    pub carried: Vec<String>,
}

/// **The file of a project's queued requests did not read**, or not whole (#10670).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// What did read of it.
    pub known: Vec<Kept>,
    pub why: String,
}

/// One request, as written.
#[derive(serde::Serialize, serde::Deserialize)]
struct Line {
    forge: String,
    host: String,
    repo: String,
    number: u64,
    head: String,
    base: String,
    /// The lasting ids of the chats told how it ends (#9957): none in a file an older build
    /// wrote.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chats: Vec<String>,
    /// The lasting ids of the chats of the merge that queued it (#10670).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    carried: Vec<String>,
}

/// The file, as written.
#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    v: u32,
    queued: Vec<Line>,
}

impl Line {
    fn of(
        Kept {
            queued: one,
            chats,
            carried,
        }: &Kept,
    ) -> Line {
        Line {
            forge: one.on.forge.kind.word().to_owned(),
            host: one.on.forge.host.clone(),
            repo: one.on.path.clone(),
            number: one.key.number,
            head: one.key.head.as_str().to_owned(),
            base: one.key.base.as_str().to_owned(),
            chats: chats.clone(),
            carried: carried.clone(),
        }
    }

    /// The request, each part checked as it is made; `None` for a line that names none. A chat
    /// id that is no ULID is left out.
    fn kept(self) -> Option<Kept> {
        let kind = [Kind::GitHub, Kind::GitLab]
            .into_iter()
            .find(|kind| kind.word() == self.forge)?;
        let queued = Queued {
            key: MergeKey {
                repo: self.repo.as_str().try_into().ok()?,
                number: self.number,
                head: self.head.as_str().try_into().ok()?,
                base: self.base.as_str().try_into().ok()?,
            },
            on: OnForge {
                forge: Forge {
                    kind,
                    host: self.host,
                },
                path: self.repo,
            },
        };
        let ids = |of: &[String]| {
            of.iter()
                .filter_map(|id| crate::reopen::a_ulid(id))
                .collect()
        };
        Some(Kept {
            queued,
            chats: ids(&self.chats),
            carried: ids(&self.carried),
        })
    }
}

/// **The queued requests in a folder**, a file per project: nothing is made on disk until a
/// request is queued.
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

    /// The file the project at `root` keeps its queued requests in.
    pub fn file(&self, root: &Path) -> PathBuf {
        self.dir
            .join(format!("{}.json", crate::sandbox::Homes::project_key(root)))
    }

    /// **The project at `root`'s queued requests**, each with the chats told how it ends (#9957). None
    /// where nothing was queued, and [`Unread`] where the file, or a line of it, cannot be read as
    /// one this build writes.
    pub fn read(&self, root: &Path) -> Result<Vec<Kept>, Unread> {
        let lines = self.lines(root).map_err(|why| Unread {
            known: Vec::new(),
            why: why.to_string(),
        })?;
        let all = lines.len();
        let known: Vec<Kept> = lines.into_iter().filter_map(Line::kept).collect();
        if known.len() == all {
            return Ok(known);
        }
        Err(Unread {
            why: format!("{} of its {all} lines name no request", all - known.len()),
            known,
        })
    }

    fn lines(&self, root: &Path) -> io::Result<Vec<Line>> {
        let file = match std::fs::File::open(self.file(root)) {
            Ok(file) => file,
            Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(why) => return Err(why),
        };
        let mut text = Vec::new();
        file.take(MOST_BYTES + 1).read_to_end(&mut text)?;
        if text.len() as u64 > MOST_BYTES {
            return Err(io::Error::other("the file is too large"));
        }
        let file: File = serde_json::from_slice(&text)?;
        if file.v != V {
            return Err(io::Error::other(format!("it is of version {}", file.v)));
        }
        Ok(file.queued)
    }

    /// Keeps `queued` as every request of the project at `root` that is queued; the file goes
    /// where there is none.
    pub fn write(&self, root: &Path, queued: &[Kept]) -> io::Result<()> {
        let file = self.file(root);
        if queued.is_empty() {
            return match std::fs::remove_file(&file) {
                Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
                _ => Ok(()),
            };
        }
        crate::rewrite::create_dir_all(&self.dir)?;
        let _held = crate::rewrite::Lock::bounded(&self.dir)?;
        let text = serde_json::to_string(&File {
            v: V,
            queued: queued.iter().map(Line::of).collect(),
        })
        .map_err(io::Error::other)?;
        crate::rewrite::replace(
            &self.dir,
            &file,
            text.as_bytes(),
            crate::rewrite::Mode::Private,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queued(number: u64) -> Kept {
        Kept {
            queued: a_request(number),
            chats: Vec::new(),
            carried: Vec::new(),
        }
    }

    fn a_request(number: u64) -> Queued {
        Queued {
            key: MergeKey {
                repo: "g/sub/p".try_into().expect("a repo"),
                number,
                head: "0123456789abcdef0123456789abcdef01234567"
                    .try_into()
                    .expect("a head"),
                base: "main".try_into().expect("a base"),
            },
            on: OnForge {
                forge: Forge {
                    kind: Kind::GitLab,
                    host: "gitlab.example.com:8443".to_owned(),
                },
                path: "g/sub/p".to_owned(),
            },
        }
    }

    #[test]
    fn what_is_queued_is_read_back_by_a_later_run_for_its_own_project_only() {
        let dir = tempfile::tempdir().expect("a folder");
        let (one, other) = (dir.path().join("one"), dir.path().join("other"));
        let store = Store::at(dir.path().join(DIR));
        store.write(&one, &[queued(12), queued(13)]).expect("kept");

        let later = Store::at(dir.path().join(DIR));
        assert_eq!(later.read(&one), Ok(vec![queued(12), queued(13)]));
        assert_eq!(later.read(&other), Ok(vec![]));

        later.write(&one, &[]).expect("gone");
        assert!(
            !later.file(&one).exists(),
            "no file where nothing is queued"
        );
        assert_eq!(later.read(&one), Ok(vec![]));
        later.write(&one, &[]).expect("nothing to take away");
    }

    /// #9957, R-054: each request keeps the lasting ids of the chats told how it ends, and of those
    /// whose merge queued it, and a file an older build wrote, which names none, still reads.
    #[test]
    fn the_chats_a_request_tells_are_read_back_and_an_older_file_still_reads() {
        let dir = tempfile::tempdir().expect("a folder");
        let store = Store::at(dir.path().join(DIR));
        let kept = Kept {
            chats: vec!["01JFB7AAAAAAAAAAAAAAAAAAAA".to_owned()],
            carried: vec!["01JFB8BBBBBBBBBBBBBBBBBBBB".to_owned()],
            ..queued(12)
        };
        store
            .write(dir.path(), std::slice::from_ref(&kept))
            .expect("kept");
        assert_eq!(store.read(dir.path()), Ok(vec![kept]));

        let older = r#"{"v":1,"queued":[{"forge":"gitlab","host":"gitlab.example.com:8443",
            "repo":"g/sub/p","number":12,"head":"0123456789abcdef0123456789abcdef01234567",
            "base":"main"}]}"#;
        std::fs::write(store.file(dir.path()), older).expect("written");
        assert_eq!(store.read(dir.path()), Ok(vec![queued(12)]));

        let unlike = older.replace(r#""base":"main""#, r#""base":"main","chats":["7","x/y"]"#);
        std::fs::write(store.file(dir.path()), unlike).expect("written");
        assert_eq!(
            store.read(dir.path()),
            Ok(vec![queued(12)]),
            "a chat id that is no ULID is left out"
        );
    }

    /// R-055: never read as nothing queued. A line that names no request leaves the others known.
    #[test]
    fn a_file_this_build_cannot_read_is_said_to_be_unread() {
        let dir = tempfile::tempdir().expect("a folder");
        let store = Store::at(dir.path());
        for text in ["", "[]", r#"{"v":2,"queued":[]}"#] {
            std::fs::write(store.file(dir.path()), text).expect("written");
            let unread = store.read(dir.path()).expect_err(text);
            assert_eq!(unread.known, [], "{text}");
            assert!(!unread.why.is_empty(), "{text}");
        }

        store
            .write(dir.path(), &[queued(12), queued(13)])
            .expect("kept");
        let file = store.file(dir.path());
        let text = std::fs::read_to_string(&file).expect("the file");
        std::fs::write(&file, text.replacen("0123456789abcdef", "x", 1)).expect("written");
        let unread = store.read(dir.path()).expect_err("a line names no commit");
        assert_eq!(unread.known, [queued(13)]);
        assert_eq!(unread.why, "1 of its 2 lines name no request");
    }
}
