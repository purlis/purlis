// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter gl-refresh` — asking each clone's own forge what it says about the branch that
//! clone is on, and writing the answer into the cache [`crate::cistate`] reads.
//!
//! A port of `charter/glstate.py`'s refresh half and of `charter/commands.py:cmd_gl_refresh`.
//!
//! # The two halves of one feature, and the line between them is a credential
//!
//! [`crate::cistate`] reads `.charter/cache/glstate.json` and can never fetch. This module
//! fetches and never draws. That split is not an accident of layering — it is the whole
//! security property, and `cistate`'s own module docs state the other side of it:
//!
//! **the process that holds the forge token must not be the process that draws.** A render
//! runs on every turn, unattended, and composes values off the network into a line a terminal
//! interprets; a refresh runs rarely, in the background, and writes a file. Putting a token in
//! the first of those is what charter #326 was, one layer up. Python keeps them apart
//! (`glstate.read_for` versus `glstate.refresh`) and so does this: nothing in this module
//! renders anything, and nothing in `cistate` runs a forge CLI.
//!
//! The token itself is never charter's either. It lives in `gh` or `glab`, and
//! [`crate::forge`] only ever runs that CLI — the value is not read here, never put on a
//! command line, and never part of a message.
//!
//! # Why this exists at all, and what it closes
//!
//! Until it did, the app's CI column depended on a **Python** process running behind it:
//! `charter gl-refresh` was the only thing that wrote the cache the panels read, and spec
//! decision 14 forbids Python in any shipped path. `cistate`'s docs say so in as many words
//! ("`charter gl-refresh` — the detached Python process that fills this cache — is not
//! something a shipped path may run"). This is the answer to that paragraph.
//!
//! # The key is a path string, and both sides have to spell it the same way
//!
//! The cache is keyed by `str(<clone directory>)`. The writer walks the plane and the reader
//! walks the plane, and two programs reach the same checkout under two spellings all the time
//! — `/tmp` is a link to `/private/tmp`, `$CHARTER_ROOT` may be set to either. So the writer
//! here builds its keys out of [`crate::repos::clones`], which is the **same function the
//! panel uses to find the row it then asks the cache about**, and `cistate` falls back to
//! `contain::resolved` when the two spellings still differ.
//!
//! Pinned by `tests/it/the_refresher_writes_the_key_the_panel_reads.rs`, on the direct spelling
//! and through a link, because a fixture that writes the key the reader is about to build
//! cannot catch this by construction.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

// `contain` is no longer named here: the two private writers this file had are
// [`crate::plane::private_dir`] and [`crate::plane::write_private`] now, and they carry the
// containment walk with them.
use crate::forge::{self, Caller, Raised};
use crate::worktree::git;

mod commit;
pub use commit::{Commits, Unread, last_commit_of};

/// The cache this writes — the same path the reader uses, so the two can never drift apart.
pub use crate::cistate::cache;

/// The spawn lock, beside the cache. `charter/glstate.py:_lock_file`.
///
/// Its CONTENT is the pid of an in-flight refresh (empty when none) and its MTIME is when
/// that last changed. A refresh that has finished says so, which is what moves the cooldown
/// from the spawn to the completion.
///
/// Written here at the end of a refresh and, with a pid, by [`crate::glstate::maybe_spawn`];
/// read by [`crate::glstate::in_flight`]. It is the same file the Python status line on the
/// same plane reads and writes, and it means the same thing on both sides — a plane the two
/// implementations leave in different states is a plane whose next render behaves differently
/// depending on which charter last ran.
pub fn lock(plane: &Path) -> std::path::PathBuf {
    crate::names::state(plane).join(LOCK)
}

/// [`lock`], relative to the plane's state folder.
pub const LOCK: &str = "cache/glstate.refreshing";

/// What one clone's branch got: the entry written under its path.
///
/// The field order is the order `charter/glstate.py:refresh` builds the dict in
/// (`{"branch": …, "ts": …, **state}`), and the order is load-bearing: `json.dumps` writes a
/// dict in insertion order, so a writer that sorted would produce a different file for the
/// same facts.
fn entry(branch: &str, now: f64, state: &State) -> Value {
    let mut row = Map::new();
    row.insert("branch".into(), Value::String(branch.to_string()));
    row.insert("ts".into(), number(now));
    row.insert(
        "change".into(),
        match state.change {
            Some(n) => Value::Number(n.into()),
            None => Value::Null,
        },
    );
    row.insert(
        "ci".into(),
        match &state.ci {
            Some(word) => Value::String(word.clone()),
            None => Value::Null,
        },
    );
    row.insert("sigil".into(), Value::String(state.sigil.clone()));
    if let Some(sha) = &state.sha {
        row.insert("sha".into(), Value::String(sha.clone()));
    }
    Value::Object(row)
}

/// A float as `json.dumps` would write it back. `serde_json` keeps the literal under
/// `arbitrary_precision`, and `pyjson` turns it into CPython's `repr`.
fn number(value: f64) -> Value {
    serde_json::Number::from_f64(value)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

/// `{"change": …, "ci": …, "sigil": …, "sha"?: …}` for one clone's branch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub change: Option<u64>,
    pub ci: Option<String>,
    pub sigil: String,
    /// The commit `ci` is about, as the forge named it (#8855): written only where it is one,
    /// so an entry the forge named none for is the entry Python wrote, field for field.
    pub sha: Option<String>,
}

/// `glstate._EMPTY`: no change, no CI word, and no sigil either.
///
/// The sigil goes with them, which is not obvious and is deliberate: an entry that names a
/// change number the refresh could not read has nothing to put a `#` or a `!` in front of.
///
/// Equivalent to its own mutation `Default::default()`, which is exactly what it returns, and
/// excluded from the mutation run for that reason (`.cargo/mutants.toml`). Kept as a name
/// because every early return below reads as "Python's `_EMPTY`" with it.
fn empty() -> State {
    State::default()
}

/// A change identifier as the forge answered it, **coerced** —
/// `charter/glstate.py:_change_or_none`.
///
/// `change` was the one forge field that reached the rendered status line unchecked (charter
/// #326): it was whatever the JSON `number` (GitHub) or `iid` (GitLab) field happened to
/// hold, stored verbatim, cached verbatim, and interpolated into a line a terminal
/// interprets. A self-hosted or compromised instance, an altered response, or an edit to the
/// cache file — which nothing signs — could put an escape sequence there.
///
/// **Coerced rather than type-checked**, because a forge that serialises its id as `"42"` is
/// answering the question and only its JSON type is off; dropping that would blank a real
/// change number over a detail. Anything Python's `int()` refuses, and anything that is not a
/// positive identifier on any forge charter speaks to, becomes `None` — which is the same
/// thing "no open change" already looks like.
///
/// `true` is refused ahead of the number branch for the reason Python needs a
/// `isinstance(v, bool)` guard: `int(True)` is 1, and a boolean is not an identifier.
pub fn change_or_none(value: Option<&Value>) -> Option<u64> {
    let found = value?;
    let n: i128 = match found {
        Value::Null | Value::Bool(_) => return None,
        Value::Number(number) => {
            if let Some(whole) = number.as_i64() {
                i128::from(whole)
            } else {
                // `int(12.9)` is 12 and `int(-0.5)` is 0: Python truncates toward zero.
                let f = number.as_f64()?;
                if !f.is_finite() {
                    return None;
                }
                f.trunc() as i128
            }
        }
        Value::String(text) => python_int(text)?,
        // `int([])` and `int({})` are a TypeError, which `_change_or_none` catches.
        Value::Array(_) | Value::Object(_) => return None,
    };
    (n > 0).then_some(n as u64)
}

/// `int(text)` as CPython parses a base-10 string: surrounding whitespace, an optional sign,
/// and digits that may be separated by single underscores.
pub(crate) fn python_int(text: &str) -> Option<i128> {
    let body = text.trim_matches(|c: char| c.is_whitespace());
    let (sign, digits) = match body.strip_prefix('-') {
        Some(rest) => (-1i128, rest),
        None => (1i128, body.strip_prefix('+').unwrap_or(body)),
    };
    if digits.is_empty() || digits.starts_with('_') || digits.ends_with('_') {
        return None;
    }
    let mut value: i128 = 0;
    let mut previous_was_underscore = false;
    for c in digits.chars() {
        if c == '_' {
            // `1__0` is a ValueError; `1_0` is ten.
            if previous_was_underscore {
                return None;
            }
            previous_was_underscore = true;
            continue;
        }
        previous_was_underscore = false;
        let digit = c.to_digit(10)?;
        // A change id past this is not one any forge issues, and `checked_mul` is what stops
        // a hostile file turning the parse into a wrap.
        value = value.checked_mul(10)?.checked_add(i128::from(digit))?;
    }
    Some(sign * value)
}

/// The trees `gl-refresh` fetches for: the workspace's clones, and each clone's worktrees.
///
/// **The same list the panel draws**, which is the point Python's `workspace.repo_trees`
/// docstring makes: "a repo can never be drawn without its forge state having been fetched,
/// or fetched without being drawn. Splitting that decision in two is what left a tree with a
/// permanently empty CI column." Here that means [`crate::repos::clones`] and nothing else,
/// because that is what `app/src-tauri/src/panels.rs` asks.
///
/// Worktrees carry their own branch, so they carry their own pipeline and their own open
/// change, and Python refreshes them for that reason.
pub fn trees(plane: &Path, ws: &str) -> Result<Targets, String> {
    let found = crate::repos::clones(plane, ws).map_err(|why| why.to_string())?;
    // Every clone first, then every clone's worktrees — the order Python builds the list in
    // (`dirs = clones(ws)`, then `dirs += [w for d in dirs for w in dirs_for(…)]`), which is
    // also the order the entries are written to the cache in and therefore the file's own.
    let mut trees: Vec<PathBuf> = found.repos.iter().map(|repo| repo.path.clone()).collect();
    let mut refused = found.refused;
    for repo in &found.repos {
        for piece in worktrees_of(plane, ws, &repo.name) {
            // **The path git is about to be pointed at, gated as ITSELF.** A worktree
            // directory is one `read_dir` away from the plane and nothing above it says where
            // it lands: a committed `workspaces/<ws>/.worktrees/<repo>/<piece> -> elsewhere`
            // travels to every machine that clones the plane, and `git -C` through it would
            // read another repository's `origin` and then ask THAT forge about this branch.
            // `within_workspace` returns the path it checked, and that is the one kept, so
            // the string checked and the string used cannot be two different strings.
            match crate::worktree::confine::within_workspace(plane, ws, &piece) {
                Ok(checked) => trees.push(checked),
                // Named rather than dropped, for the reason `repos::clones` names its own: a
                // worktree that quietly disappears is a row whose CI cell stays empty with
                // nothing anywhere to say why. Python has no such refusal — `dirs_for` lists
                // whatever is there — so this is the Rust charter refreshing LESS, out loud.
                Err(why) => refused.push((
                    piece
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    why.to_string(),
                )),
            }
        }
    }
    Ok(Targets { trees, refused })
}

/// What a workspace offered a refresh, and what it would not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    pub trees: Vec<PathBuf>,
    /// Directories charter refused, with the reason — a name it will not take for a repo, a
    /// `.git` that is a symlink, or a worktree that leaves the workspace.
    ///
    /// **Carried so the command can say them.** A repo that quietly disappears reads as "this
    /// workspace has one fewer repo", and the operator is the only one who can tell whether
    /// the link is theirs. Python has no such refusals (its `clones` admits any directory with
    /// a `.git`), so this is a place where the Rust charter refreshes LESS — which is only
    /// honest if it says so.
    pub refused: Vec<(String, String)>,
}

/// A clone's worktree directories, most recently touched first —
/// `charter/worktree.py:dirs_for`.
///
/// Filesystem-only, **no subprocess**: this is on the refresh path beside one `git remote` per
/// tree already, and `git worktree list` per clone would be paid for something one `read_dir`
/// answers. It is not a second registry — `git worktree add` creates these directories and
/// `git worktree remove` deletes them, so listing them IS reading git's own output.
fn worktrees_of(plane: &Path, ws: &str, repo: &str) -> Vec<PathBuf> {
    let base = crate::worktree::root_of(plane, ws).join(repo);
    let Ok(reader) = std::fs::read_dir(&base) else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = reader
        .filter_map(Result::ok)
        .map(|item| item.path())
        .filter(|path| path.is_dir())
        .map(|path| {
            let when = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            (when, path)
        })
        .collect();
    // Newest first, and the path breaks a tie so two directories written in the same tick do
    // not come out in `read_dir` order — which is the filesystem's, not an order at all.
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, path)| path).collect()
}

/// A tree's branch, read straight from `HEAD` — `charter/util.py:branch_of`.
///
/// `?` when unreadable, a short sha when detached, and the full ref name otherwise (branch
/// names legitimately contain slashes, so only `refs/heads/` is stripped).
///
/// **Filesystem-only on purpose**, and it must stay that way for a second reason beyond cost:
/// this value is written into the cache entry, and `cistate::about` compares its own reading
/// of the branch against it. Python shares one implementation between the two sides for
/// exactly that reason — "two implementations of 'what branch is this' is exactly the kind of
/// drift that shows up as a CI column that silently never renders".
pub fn branch_of(tree: &Path) -> String {
    let Some(gitdir) = git_dir(tree) else {
        return "?".into();
    };
    let Ok(text) = std::fs::read_to_string(gitdir.join("HEAD")) else {
        return "?".into();
    };
    let text = text.trim();
    if text.starts_with("ref:") {
        // Python's `txt.split("/", 2)[-1]`, spelled the same way rather than tidied: it splits
        // the WHOLE line — `ref:` and all — at the first two slashes and takes what is left,
        // so `ref: refs/heads/release/1.2` keeps its slash and a HEAD holding something that
        // is not a ref path at all (`ref: main`) comes back as it was written rather than as
        // `?`. The two are different answers, and the cache entry carries whichever it is.
        let name = text.splitn(3, '/').last().unwrap_or_default();
        return if name.is_empty() {
            "?".into()
        } else {
            name.to_string()
        };
    }
    if text.is_empty() {
        return "?".into();
    }
    // A detached HEAD: the short sha, by characters as Python slices a string.
    text.chars().take(7).collect()
}

/// **The branch `tree` is on**, read from git's files alone as [`branch_of`] reads them;
/// `None` where HEAD is detached, names no branch or cannot be read. Where [`branch_of`] gives a
/// detached HEAD's short sha, for the cache entry Python writes, this never names a commit as
/// a branch.
pub fn branch_on(tree: &Path) -> Option<String> {
    let head = std::fs::read_to_string(git_dir(tree)?.join("HEAD")).ok()?;
    let name = head
        .trim()
        .strip_prefix("ref:")?
        .trim()
        .strip_prefix("refs/heads/")?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// **The commit `branch` is at in the clone at `clone`**, read from git's files alone and as git
/// reads a branch (#8855): see [`Refs`], which reads several branches of one clone.
pub fn tip_of(clone: &Path, branch: &str) -> Option<String> {
    Refs::of(clone).tip(branch)
}

/// **A clone's branches, read from git's files alone and as git reads them** (#8855, #9071):
/// `refs/heads/<branch>` as a loose file in the clone's own `.git` directory, and, only where
/// that file is not there or is a directory, its `packed-refs`. The clone is the one the
/// folder's listing came from, so the row's branch and its tip come from one repository: a
/// folder's own `.git` file and `commondir` are not read, nor is `HEAD`. The repository's
/// `config` and `packed-refs` are each read once, at the first branch that needs them, so a
/// `Refs` is for one pass: it does not see a later change to them.
///
/// A branch has no tip, and so its checks are unknown, wherever git's answer is not read for
/// certain:
///
/// - a file that is there but declined: larger than a ref, not text, a symlink, or not a plain
///   file, such as a FIFO, which a plain read would block on;
/// - a branch name `git check-ref-format` refuses;
/// - a loose ref with whitespace before its id;
/// - a commit id whose length is not the repository's object format's (`extensions.objectFormat`:
///   SHA-1 where it is not set), or a `config` that is declined or does not parse;
/// - a `packed-refs` whose last line has no `\n`, which git refuses whole; or one with a line
///   that is neither its header, a ref nor a peeled line, which this refuses whole, though git
///   may still read a branch on a line it reaches first (lines end at `\n` alone, so a `\r` is
///   part of a name);
/// - a branch `packed-refs` names twice, or a ref that holds no whole commit id;
/// - a clone whose `.git` is not a directory, and a reftable repository's refs, which only git
///   reads.
///
/// Never git itself: the Repos view asks it on every sweep, and a read model starts no process
/// (R-279).
pub struct Refs {
    git: PathBuf,
    /// How many hex digits a commit id has here: `None` where that is not known for certain.
    digits: std::cell::OnceCell<Option<usize>>,
    /// Each packed branch's commit: `None` where `packed-refs` is declined or refused whole.
    packed: std::cell::OnceCell<Option<std::collections::BTreeMap<String, Option<String>>>>,
}

impl Refs {
    /// The branches of the clone at `clone`.
    pub fn of(clone: &Path) -> Self {
        Refs {
            git: clone.join(".git"),
            digits: std::cell::OnceCell::new(),
            packed: std::cell::OnceCell::new(),
        }
    }

    /// The commit `branch` is at, as [`Refs`] reads it.
    pub fn tip(&self, branch: &str) -> Option<String> {
        // A branch is a name `git check-ref-format` takes under `refs/heads/`: one git refuses
        // (a part that climbs out, a `.lock`, a space, a control character, a backslash, which
        // is also a separator on Windows) names no branch, whatever file has that name.
        let name = format!("refs/heads/{branch}");
        if gix::validate::reference::name(name.as_str().into()).is_err() {
            return None;
        }
        if !std::fs::symlink_metadata(&self.git).is_ok_and(|meta| meta.is_dir()) {
            return None;
        }
        let digits = self.digits()?;
        crate::forklock::counting::note_a_git_file_read();
        match plain(&self.git.join(&name), MOST_REF_BYTES) {
            // Git trims what follows the id, never what comes before it.
            Plain::Text(text) => return commit_id(text.trim_end(), digits),
            Plain::Declined => return None,
            Plain::Absent | Plain::Folder => {}
        }
        self.packed
            .get_or_init(|| self.read_packed(digits))
            .as_ref()?
            .get(&name)?
            .clone()
    }

    /// How many hex digits a commit id has in this repository, from its `config`.
    fn digits(&self) -> Option<usize> {
        *self.digits.get_or_init(|| {
            crate::forklock::counting::note_a_git_file_read();
            let text = match plain(&self.git.join("config"), MOST_CONFIG_BYTES) {
                Plain::Text(text) => text,
                // No config: git's own default.
                Plain::Absent => return Some(SHA1_DIGITS),
                Plain::Folder | Plain::Declined => return None,
            };
            let config: gix::config::File = text.parse().ok()?;
            match config.string("extensions.objectFormat") {
                None => Some(SHA1_DIGITS),
                Some(format) if format.eq_ignore_ascii_case(b"sha1") => Some(SHA1_DIGITS),
                Some(format) if format.eq_ignore_ascii_case(b"sha256") => Some(SHA256_DIGITS),
                Some(_) => None,
            }
        })
    }

    /// **`packed-refs`, read as git reads it or not at all**: each branch it names and its
    /// commit, `None` for one named twice. `None` for the whole file where it is declined, where
    /// its last line has no `\n` (git refuses that file), or where a line is neither the header
    /// (first), a ref (`<id> <name>`) nor a peeled line after a ref (`^<id>`): this refuses such
    /// a file whole, stricter than git, which refuses only a line it reaches.
    fn read_packed(
        &self,
        digits: usize,
    ) -> Option<std::collections::BTreeMap<String, Option<String>>> {
        crate::forklock::counting::note_a_git_file_read();
        let text = match plain(&self.git.join("packed-refs"), MOST_PACKED_REFS_BYTES) {
            Plain::Text(text) => text,
            Plain::Absent | Plain::Folder | Plain::Declined => return None,
        };
        let mut named = std::collections::BTreeMap::new();
        if text.is_empty() {
            return Some(named);
        }
        // Lines end at `\n` alone: a `\r` before it is part of the ref's name.
        let body = text.strip_suffix('\n')?;
        let mut after_a_ref = false;
        for (at, line) in body.split('\n').enumerate() {
            if at == 0 && line.starts_with("# pack-refs with:") {
                continue;
            }
            if let Some(peeled) = line.strip_prefix('^') {
                commit_id(peeled, digits).filter(|_| after_a_ref)?;
                after_a_ref = false;
                continue;
            }
            let (id, name) = line.split_once(' ')?;
            let id = commit_id(id, digits)?;
            if name.is_empty() {
                return None;
            }
            // Named twice is not a list git wrote: which one git takes is not read here.
            named
                .entry(name.to_owned())
                .and_modify(|seen: &mut Option<String>| *seen = None)
                .or_insert(Some(id));
            after_a_ref = true;
        }
        Some(named)
    }
}

/// `said` as a whole commit id of `digits` hex digits, lowercase.
fn commit_id(said: &str, digits: usize) -> Option<String> {
    crate::forge::pr::whole_commit(said).filter(|id| id.len() == digits)
}

/// A SHA-1 commit id's hex digits.
const SHA1_DIGITS: usize = 40;
/// A SHA-256 commit id's hex digits.
const SHA256_DIGITS: usize = 64;
/// The most a repository's `config` is read for: past it, the object format is not known.
const MOST_CONFIG_BYTES: u64 = 64 * 1024;

/// The most a loose ref or a `.git` file is read for: each is one line.
const MOST_REF_BYTES: u64 = 4 * 1024;
/// The most `packed-refs` is read for: past it, the tip is not known rather than read slowly.
const MOST_PACKED_REFS_BYTES: u64 = 32 * 1024 * 1024;

/// **What a file of git's holds, as [`plain`] read it**: its text, or, as [`plain_bytes`]
/// read it, its bytes.
enum Plain<T = String> {
    /// What it holds: a plain file, at most the bytes asked, and for its text all of it UTF-8.
    Text(T),
    /// Nothing is there.
    Absent,
    /// A directory is there.
    Folder,
    /// Something is there that is not read: a symlink, a FIFO or another file that is not plain,
    /// one larger than asked, one that is not text, or one that could not be opened.
    Declined,
}

/// **The text of the file at `path`, up to `most` bytes**, as [`plain_bytes`] reads it: a file
/// that is not all UTF-8 is declined.
fn plain(path: &Path, most: u64) -> Plain {
    match plain_bytes(path, most) {
        Plain::Text(bytes) => String::from_utf8(bytes).map_or(Plain::Declined, Plain::Text),
        Plain::Absent => Plain::Absent,
        Plain::Folder => Plain::Folder,
        Plain::Declined => Plain::Declined,
    }
}

/// **The file at `path`, up to `most` bytes**, told apart from one that is not there and one
/// that is declined ([`Plain`]). Opened without following a final symlink, without waiting (a
/// FIFO would hold a plain open for ever) and without becoming a terminal's.
fn plain_bytes(path: &Path, most: u64) -> Plain<Vec<u8>> {
    use std::io::Read as _;
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC);
    }
    #[cfg(not(unix))]
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Plain::Declined;
    }
    let opened = match open.open(path) {
        Ok(opened) => opened,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Plain::Absent,
        Err(_) => return Plain::Declined,
    };
    let Ok(meta) = opened.metadata() else {
        return Plain::Declined;
    };
    if meta.is_dir() {
        return Plain::Folder;
    }
    if !meta.is_file() || meta.len() > most {
        return Plain::Declined;
    }
    let mut bytes = Vec::new();
    match opened.take(most).read_to_end(&mut bytes) {
        Ok(_) => Plain::Text(bytes),
        Err(_) => Plain::Declined,
    }
}

/// The git directory backing `tree`, or `None` when `tree` is not a working tree.
///
/// Both shapes, because both are normal and a reader that handled only the first reported
/// every linked worktree's branch as `?`: a **clone**'s `.git` is a directory holding `HEAD`,
/// and a linked **worktree**'s `.git` is a FILE reading `gitdir: <path>`.
fn git_dir(tree: &Path) -> Option<PathBuf> {
    let dot = tree.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let Plain::Text(text) = plain(&dot, MOST_REF_BYTES) else {
        return None;
    };
    let rest = text.trim().strip_prefix("gitdir:")?;
    let named = PathBuf::from(rest.trim());
    // `git worktree add` writes an absolute path, but the format permits a relative one (and
    // `git worktree repair` produces it), resolved against the tree.
    Some(if named.is_absolute() {
        named
    } else {
        tree.join(named)
    })
}

/// A clone's raw `origin` URL, for inferring which forge hosts it.
///
/// Through the hardened runner, never a bare `Command::new("git")`: with `GIT_DIR` exported
/// this answered the EXPORTED repository's origin, and the refresh then asked that forge
/// about this clone's branch (charter #964). `git::run` clears the environment, so the
/// variable cannot reach the child at all.
fn remote_url(tree: &Path, timeout: std::time::Duration) -> Option<String> {
    let run = git::run(tree, &["remote", "get-url", "origin"], timeout).ok()?;
    let url = run.out.trim().to_string();
    (!url.is_empty()).then_some(url)
}

/// What the forge says about one clone's branch — `glstate.state_for_repo`.
///
/// Takes the clone DIRECTORY, not a namespace string: the forge is inferred from that clone's
/// own `origin`, which is what makes a mixed-forge workspace work — two clones side by side
/// can be hosted on different forges, and each is asked over its own CLI.
///
/// **Best-effort by contract.** No remote, an unknown host, a missing CLI or an API failure
/// all degrade to the empty state. So does a JSON shape the call did not expect
/// ([`Raised`]), and it blanks all three fields together because Python's single `try`
/// around the whole dict does.
pub fn state_for_repo(plane: &Path, tree: &Path, branch: &str) -> State {
    state_for_repo_as(plane, tree, branch, &Caller::command().background())
}

/// [`state_for_repo`], asking the forge as `caller`: the window asks as the person in it, so a
/// forge they signed in to through purlis answers over that sign-in (#1816).
pub fn state_for_repo_as(plane: &Path, tree: &Path, branch: &str, caller: &Caller) -> State {
    // Two calls with two budgets, and BOTH are made before either is judged — which is what
    // Python does (`url = _remote_url(d); path = _remote_path(d); if not url or not path`).
    // `_remote_url` gets 10 seconds and `_remote_path` 3; kept as two rather than folded into
    // one, because the deadline is the observable difference and a port that quietly halved a
    // budget would be a port that blanks a column on a slow disk.
    let url = remote_url(tree, std::time::Duration::from_secs(10));
    let path = remote_url(tree, std::time::Duration::from_secs(3));
    let (Some(url), Some(path)) = (url, path.as_deref().and_then(forge::namespace_of)) else {
        return empty();
    };
    // Recognises a self-hosted forge this plane's own `charter.toml` declares, not just each
    // kind's default host. A host neither declared nor default is UNMANAGED, and charter
    // asks nothing about it rather than guessing which backend it might speak.
    let Some(found) = forge::resolve_host(&url, plane) else {
        return empty();
    };
    let backend = found.backend();
    let change = match backend.open_on_branch(caller, &path, branch) {
        Ok(value) => change_or_none(value.as_ref()),
        Err(Raised) => return empty(),
    };
    let ci = match backend.ci_at(caller, &path, branch) {
        Ok(ci) => ci,
        Err(Raised) => return empty(),
    };
    State {
        change,
        ci: ci.word,
        sigil: found.kind.change_sigil().to_string(),
        sha: ci.at,
    }
}

/// The cache as it is on disk, or an empty document for every way there is none.
/// `charter/glstate.py:load`, which catches everything for the same reason.
pub fn load(plane: &Path) -> Map<String, Value> {
    std::fs::read_to_string(cache(plane))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|doc| doc.as_object().cloned())
        .unwrap_or_default()
}

/// Refresh every tree in `trees` and rewrite the cache. `charter/glstate.py:refresh`.
///
/// `now` is one instant for the whole run, not one per tree: Python takes `time.time()` once
/// before the loop, so every entry a refresh writes ages together.
///
/// Returns the cache as written, which is what the command's own report reads back.
pub fn refresh(plane: &Path, trees: &[PathBuf], now: f64) -> Map<String, Value> {
    refresh_as(plane, trees, now, &Caller::command().background())
}

/// [`refresh`], asking each forge as `caller` ([`state_for_repo_as`]).
pub fn refresh_as(
    plane: &Path,
    trees: &[PathBuf],
    now: f64,
    caller: &Caller,
) -> Map<String, Value> {
    let mut cache = load(plane);
    for tree in trees {
        let branch = branch_of(tree);
        // Python asks `branch and branch != "?"`; [`branch_of`] answers `?` for every way
        // there is no branch to name and never the empty string, so `?` is the whole test.
        // (Asking for emptiness as well gave the mutation run a condition no tree can reach.)
        let state = if branch == "?" {
            empty()
        } else {
            state_for_repo_as(plane, tree, &branch, caller)
        };
        cache.insert(key_for(tree), entry(&branch, now, &state));
    }
    let _ = save(plane, &cache);
    // The work is over — stop claiming to be in flight. LAST, so a refresh that dies partway
    // leaves its pid behind and is recognised as crashed rather than as finished.
    mark_done(plane);
    cache
}

/// The cache key for a tree: `str(d)` — the path as this walk spelled it.
///
/// A function rather than an inline `display()` so there is one place to point at when the
/// reader and the writer are compared, and so nothing here can start canonicalising: the
/// reader's fallback (`contain::resolved`) is what bridges two spellings, and a writer that
/// resolved would change the key on every plane reached through a link.
pub fn key_for(tree: &Path) -> String {
    tree.display().to_string()
}

/// Write the cache, private to the operator. Best-effort, as `glstate._save` is.
fn save(plane: &Path, cache: &Map<String, Value>) -> io::Result<()> {
    let path = self::cache(plane);
    private_dir(plane, path.parent().unwrap_or(plane))?;
    write_private(
        plane,
        &path,
        crate::pyjson::dumps(&Value::Object(cache.clone()), None, ", ", ": ").as_bytes(),
    )
}

/// Record an in-flight refresh (`pid`), or that none is (`None`) — `glstate._write_lock`.
///
/// Bumps the mtime either way, which is the fact the cooldown is measured from: spawned, or
/// finished. **Never raises**, as Python's does not — every caller is on a path that must not
/// fail, and a lock that could not be written degrades to one more refresh, not to a refusal.
///
/// One writer for both halves, because the two are one file and the reader
/// ([`crate::glstate::in_flight`]) reads them together. Only the "none" half had a caller
/// until charter-app#69: a refresh that has finished says so, which is what moves the
/// cooldown from the spawn to the completion.
pub fn write_lock(plane: &Path, pid: Option<u32>) {
    let path = lock(plane);
    if private_dir(plane, path.parent().unwrap_or(plane)).is_ok() {
        let content = pid.map(|pid| pid.to_string()).unwrap_or_default();
        let _ = write_private(plane, &path, content.as_bytes());
    }
}

/// Record that no refresh is in flight. `glstate._mark_done` → `_write_lock(None)`.
fn mark_done(plane: &Path) {
    write_lock(plane, None);
}

/// Create `dir` and every level of it charter has to create, at 0700 —
/// `charter/config.py:private_mkdir`.
///
/// **The umask must not decide the mode of the plane's state directory.** A plain
/// `create_dir_all` makes each level at `0o777 & ~umask`, which on the default `umask 022` is
/// 0755 — and `.charter/` is the directory the vault registry lives in. Rust's `DirBuilder`
/// applies its mode to every level it creates, which is the part CPython's `pathlib` does not.
///
/// A directory that already exists is left exactly as it is, which is Python's rule too:
/// charter tightens what it creates and reports what it did not, because `$CHARTER_HOME` can
/// point the state directory at a home or a shared team directory.
fn private_dir(plane: &Path, dir: &Path) -> io::Result<()> {
    crate::plane::private_dir(plane, dir)
}

/// Write charter's own state at 0600, replaced whole — [`crate::plane::write_private`].
fn write_private(plane: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    crate::plane::write_private(plane, path, bytes)
}

#[cfg(test)]
mod tests;
