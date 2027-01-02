// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person may do about a file a save does not take** (ADR 0141): say that a value in
//! it is *Not a secret*, and take that back; and for a new file too large to read, include it as
//! it is or ignore it for good.
//!
//! **Each is the person's alone.** The window's own actions call these; no command, no tool of a
//! chat's and nothing the app does for a chat may.
//!
//! **The allowlist's commit is built from the committed file and one entry**, off to the side, as
//! a merge's is ([`super::bringin`]): the working copy is never read for it. A chat can write that
//! file, so an entry it wrote is never carried by a press on another one. A working copy that
//! differs stays as it is, unsaved, and is named.

use std::path::Path;

use super::{Claim, HeldFor, Request, Sink, Staging, Trigger, blockedby, bringin, gitstate};
use super::{line_of, literally, ondisk, paths_unsaved, save_staging};
use crate::forge;
use crate::planesave::Mode as PlaneMode;
use crate::repocmd::Say;
use crate::rewrite::{self, Mode};
use crate::scanallow::{self, Allowlist, Seen};
use crate::secretshape::Certainty;
use crate::shown;
use crate::worktree::git;

/// What an action says of a file that is not as the window drew it.
const LOOK_AGAIN: &str = "is not held back as it was shown any more. Look again, then choose.";

/// Says why an action did nothing. Always 1.
fn refuse(why: impl Into<String>, say: Sink) -> u8 {
    let why: String = why.into();
    say(Say::Fail(why.into()));
    1
}

/// Saves the file at `path` and no other, as the person's press, and pushes what the project has
/// not pushed: with nothing to save in it, that alone.
fn save_one(root: &Path, path: &str, message: &str, claim: &Claim, say: Sink) -> u8 {
    let spec = literally(path);
    save_as_pressed(root, message, claim, Staging::Named(&[spec.as_str()]), say)
}

/// A save of `staging`, as the person's press.
fn save_as_pressed(root: &Path, message: &str, claim: &Claim, staging: Staging, say: Sink) -> u8 {
    save_staging(
        &Request {
            root,
            message: Some(message),
            sign: false,
            no_push: false,
            cwd: root,
            provenance: None,
            for_a_chat: false,
        },
        Trigger::Manual,
        claim,
        staging,
        say,
    )
}

/// **Not a secret**: adds an entry to the project's allowlist for one value in the file at `path`,
/// in that one file and by its fingerprint, commits the entry as the person's act, and saves the
/// file. `mark` is [`blockedby::mark_of`] as the window was given it, so a value that changed
/// since is never the one let through. Another value in the file is judged on its own.
///
/// Answers `None` where no entry was added, and what was said is why. `Some` is the code of the
/// save after it.
pub fn not_a_secret(root: &Path, path: &str, mark: &str, say: Sink) -> Option<u8> {
    let Some(claim) = Claim::of(root) else {
        refuse(super::ALREADY_SAVING, say);
        return None;
    };
    if let Some(why) = saving_off(root) {
        refuse(why, say);
        return None;
    }
    let named = shown::readable(path, shown::DISPLAY_LIMIT);
    let found = super::secrets_on_disk(root, path);
    let committed = crate::diffscan::allowlist_at_head(root);
    let judged = super::not_allowed(&committed, path, &found);
    let Some(one) = judged
        .into_iter()
        .find(|one| blockedby::mark_of(path, one) == mark)
    else {
        refuse(format!("{named} {LOOK_AGAIN}"), say);
        return None;
    };
    let message = format!("Not a secret: a value in {}", blockedby::short_path(path));
    let added = committed_as(root, &message, say, |before| {
        let after = scanallow::with_entry(before, path, &one.fingerprint);
        let seen = Seen {
            rule: one.rule,
            path,
            fingerprint: &one.fingerprint,
        };
        // A file that is not TOML, or that spells its entries another way, would not hold it.
        Allowlist::parse(&after)
            .allowing(seen)
            .is_some()
            .then_some(after)
            .ok_or(
                "the project's allowlist can't be read as it is committed. Mend it, commit it, \
                    then choose again.",
            )
    });
    if let Err(why) = added {
        refuse(why, say);
        return None;
    }
    remember(root, path, &one.fingerprint);
    let message = format!("Save {}", blockedby::short_path(path));
    let code = save_one(root, path, &message, &claim, say);
    // Noted while the commit that may hold the value is the newest: a later edit takes it out of
    // the file and not out of the history.
    let (_, newly) = looked(root);
    note_saved(root, &newly);
    Some(code)
}

/// **Remove the entry**: takes back [`not_a_secret`] for the value of `fingerprint` in the file at
/// `path`, commits that as the person's act, and pushes it. What was saved while the entry stood
/// stays saved: a value that was real has to be revoked where it was issued.
pub fn remove_entry(root: &Path, path: &str, fingerprint: &str, say: Sink) -> u8 {
    let Some(claim) = Claim::of(root) else {
        return refuse(super::ALREADY_SAVING, say);
    };
    if let Some(why) = saving_off(root) {
        return refuse(why, say);
    }
    let short = blockedby::short_path(path);
    let message = format!("Remove an allowlist entry: a value in {short}");
    let removed = committed_as(root, &message, say, |before| {
        before
            .and_then(|text| scanallow::without_entry(text, path, fingerprint))
            .ok_or("the project's allowlist has no such entry any more.")
    });
    if let Err(why) = removed {
        return refuse(why, say);
    }
    save_one(root, path, &format!("Save {short}"), &claim, say)
}

/// A value marked *Not a secret* from this clone, for the window to say so and offer the way back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MarkedHere {
    /// The file it is in, from the top of the project.
    pub path: String,
    /// What names it to [`take_back`]: a hash of the file and the value's fingerprint, the same
    /// after a restart.
    pub id: String,
    /// When, in seconds since the epoch.
    pub at: u64,
    /// Whether a commit has been seen to hold the value in that file. Until one has, the entry is
    /// saved and the file is not, and nobody else can read the value from it.
    #[serde(default)]
    pub saved: bool,
    /// Whether no commit has been seen to hold the value and the file no longer holds it either.
    /// Read each time, never stored.
    #[serde(skip)]
    pub gone: bool,
}

/// The most presses remembered; the oldest goes first.
const REMEMBERED: usize = 100;

/// Where this clone's presses are remembered, beside the save journal.
fn marked_path(root: &Path) -> std::path::PathBuf {
    crate::plane::state_dir(root).join("not-a-secret.json")
}

/// What names the value of `fingerprint` in the file at `path` to the window.
fn id_of(path: &str, fingerprint: &str) -> String {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    hash.update(path.as_bytes());
    hash.update([0]);
    hash.update(fingerprint.as_bytes());
    hash.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every press this clone remembers, whether or not its entry still stands.
fn remembered(root: &Path) -> Vec<MarkedHere> {
    std::fs::read_to_string(marked_path(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Remembers the press. Best effort: the entry is committed, and that is what counts.
fn remember(root: &Path, path: &str, fingerprint: &str) {
    let id = id_of(path, fingerprint);
    let mut all = remembered(root);
    all.retain(|one| one.id != id);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at = super::now() as u64;
    all.push(MarkedHere {
        path: path.to_owned(),
        id,
        at,
        saved: false,
        gone: false,
    });
    all.drain(..all.len().saturating_sub(REMEMBERED));
    keep(root, &all);
}

/// Forgets the press [`marked_here`] names `id`: its entry stays, and nothing here offers to
/// remove it any more.
pub fn forget(root: &Path, id: &str) {
    let mut all = remembered(root);
    let before = all.len();
    all.retain(|one| one.id != id);
    if all.len() != before {
        keep(root, &all);
    }
}

fn keep(root: &Path, all: &[MarkedHere]) {
    let file = marked_path(root);
    if let (Some(dir), Ok(text)) = (file.parent(), serde_json::to_string(all))
        && crate::profiletrust::private_dir(dir).is_ok()
    {
        let _ = rewrite::replace(dir, &file, text.as_bytes(), Mode::Private);
    }
}

/// **The values marked *Not a secret* from this clone whose entries still stand**, oldest first:
/// a teammate's press is theirs, and one taken back anywhere is gone from here too.
pub fn marked_here(root: &Path) -> Vec<MarkedHere> {
    let (all, newly) = looked(root);
    // Written only under the project's claim: while something else holds it, the next look does.
    if !newly.is_empty()
        && let Some(_claim) = Claim::of(root)
    {
        note_saved(root, &newly);
    }
    all
}

/// [`marked_here`], with the ids of the presses seen saved for the first time. It writes nothing.
fn looked(root: &Path) -> (Vec<MarkedHere>, Vec<String>) {
    let mut all = remembered(root);
    if all.is_empty() {
        return (all, Vec::new());
    }
    let standing: std::collections::HashMap<String, String> = scanallow::marked(root)
        .into_iter()
        .map(|one| (id_of(&one.path, &one.fingerprint), one.fingerprint))
        .collect();
    let mut newly = Vec::new();
    all.retain_mut(|one| {
        let Some(fingerprint) = standing.get(&one.id) else {
            return false;
        };
        if !one.saved && head_holds(root, &one.path, fingerprint) {
            one.saved = true;
            newly.push(one.id.clone());
        }
        one.gone = !one.saved && !disk_may_hold(root, &one.path, fingerprint);
        true
    });
    (all, newly)
}

/// Remembers that a commit holds each of the presses `newly` names. The caller holds the claim.
fn note_saved(root: &Path, newly: &[String]) {
    if newly.is_empty() {
        return;
    }
    // Read again, so that a press no longer shown here is not forgotten by this write.
    let mut kept = remembered(root);
    for one in &mut kept {
        one.saved |= newly.contains(&one.id);
    }
    keep(root, &kept);
}

/// Whether the file at `path`, as it is on disk, holds the value of `fingerprint` or could not be
/// read to say.
fn disk_may_hold(root: &Path, path: &str, fingerprint: &str) -> bool {
    let read = super::read_on_disk(root, path);
    read.unread || read.found.iter().any(|one| one.fingerprint == fingerprint)
}

/// Whether the file at `path`, as `HEAD` has it, holds the value of `fingerprint`.
fn head_holds(root: &Path, path: &str, fingerprint: &str) -> bool {
    super::at_head(root, path)
        .and_then(|bytes| super::found_in(path, &bytes).ok())
        .is_some_and(|found| found.iter().any(|one| one.fingerprint == fingerprint))
}

/// **Remove the entry** ([`remove_entry`]) for the value [`marked_here`] names `id`.
pub fn take_back(root: &Path, id: &str, say: Sink) -> u8 {
    let Some(one) = scanallow::marked(root)
        .into_iter()
        .find(|one| id_of(&one.path, &one.fingerprint) == id)
    else {
        return refuse("the project's allowlist has no such entry any more.", say);
    };
    remove_entry(root, &one.path, &one.fingerprint, say)
}

/// The largest file GitHub takes in a push. It refuses the whole push for a larger one, so a
/// commit of one could never leave this machine.
const GITHUB_TAKES: u64 = 100 << 20;

/// The size the file at `path` is held back for now, or `None` where it is not held back for
/// that: read from the project, never taken from the window.
fn held_for_size(root: &Path, path: &str) -> Option<u64> {
    super::standing(root)
        .held
        .iter()
        .find(|one| one.path == path)
        .and_then(|one| match one.reason {
            HeldFor::Large(size) => Some(size),
            _ => None,
        })
}

/// **Why [`include`] refuses a file of `size` bytes** in the project at `root`, as a sentence for
/// the person: its forge would refuse the push. `None` where the size is no reason. The window asks
/// it before it offers the act.
pub fn include_refused(root: &Path, size: u64) -> Option<String> {
    (size > GITHUB_TAKES && on_github(root)).then(|| {
        format!(
            "This file is {}, and GitHub takes no file over 100 MB. Ignore it, or keep it outside \
             the project.",
            crate::browserfiles::bytes_said(size)
        )
    })
}

/// Why nothing is committed in the project at `root` while its saving is off.
fn saving_off(root: &Path) -> Option<String> {
    (crate::planesave::Settings::read(root).plane.mode.value == Some(PlaneMode::Off))
        .then(|| "Not saved: this project's saving is off.".to_owned())
}

/// Why the file at `path` cannot be committed now with nothing else in the commit, or `None` where
/// it can.
fn not_alone(root: &Path, path: &str) -> Option<String> {
    if let Some(why) = crate::compat::read_only(root) {
        return Some(format!("nothing was written: {why}"));
    }
    if let Some(why) = saving_off(root) {
        return Some(why);
    }
    if let Some(stopped) = gitstate::stopped(root) {
        return Some(format!("Not saved: {}.", stopped.why()));
    }
    super::others_staged(root, &[path.to_owned()])
}

/// **Include**: saves the new file at `path`, held back because it is too large to read, as the
/// person's act. It is committed at once and alone, unread, so nothing has to be remembered of the
/// choice: from then on it is a file the project has. Refused where the project's forge would
/// refuse the push ([`include_refused`]), and where it could not be committed alone.
pub fn include(root: &Path, path: &str, say: Sink) -> u8 {
    let named = shown::readable(path, shown::DISPLAY_LIMIT);
    let Some(size) = held_for_size(root, path) else {
        return refuse(format!("{named} {LOOK_AGAIN}"), say);
    };
    if let Some(why) = include_refused(root, size) {
        return refuse(format!("{named} was not included. {why}"), say);
    }
    let Some(claim) = Claim::of(root) else {
        return refuse(super::ALREADY_SAVING, say);
    };
    if let Some(why) = not_alone(root, path) {
        return refuse(why, say);
    }
    let message = format!("Include {}", blockedby::short_path(path));
    let spec = literally(path);
    save_as_pressed(
        root,
        &message,
        &claim,
        Staging::Including(&[spec.as_str()], path),
        say,
    )
}

/// Whether the project's `origin` is on GitHub.
fn on_github(root: &Path) -> bool {
    line_of(root, &["remote", "get-url", "origin"])
        .and_then(|url| forge::resolve_host(&url, root))
        .is_some_and(|on| on.kind == forge::Kind::GitHub)
}

/// The project's own list of what git leaves alone.
const IGNORED: &str = ".gitignore";

/// What [`ignore`] came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoreAnswer {
    /// The file is not ignored and `.gitignore` is as it was, and what was said is why.
    Refused,
    /// The line is in `.gitignore`, and that is saved.
    Saved,
    /// The line is in `.gitignore`, and that waits for the next save.
    Unsaved,
}

/// **Ignore**: leaves the new file at `path`, held back because it is too large to read, out of
/// every save, by a line for that one file in the project's `.gitignore`. The file stays on disk.
///
/// The line is committed at once and alone. **The commit is the committed `.gitignore` and that
/// line**, made off to the side as the allowlist's is ([`not_a_secret`]), so an edit somebody makes
/// to the file meanwhile is in no commit of this press. Where `.gitignore` has other changes nobody
/// saved, or a commit of it alone cannot be made, the line is written and left for the next save.
///
/// Everything that refuses is asked before anything is written: [`IgnoreAnswer::Refused`] means
/// that `.gitignore` is as it was. The line and the commit's message both hold the file's name, so
/// each is read as a save reads what it takes, and a name that looks like a secret refuses. So does
/// a file that a commit already fetched, and not brought in, changes too.
///
/// **An edit made to the file on disk between its being read here and the line being written is
/// written over**, and is in no commit: the two are one after the other, and that is accepted.
pub fn ignore(root: &Path, path: &str, say: Sink) -> IgnoreAnswer {
    match ignored(root, path, say) {
        Ok(answer) => answer,
        Err(why) => {
            refuse(why, say);
            IgnoreAnswer::Refused
        }
    }
}

/// [`ignore`], or why the file is not ignored.
fn ignored(root: &Path, path: &str, say: Sink) -> Result<IgnoreAnswer, String> {
    let named = shown::readable(path, shown::DISPLAY_LIMIT);
    if held_for_size(root, path).is_none() {
        return Err(format!("{named} {LOOK_AGAIN}"));
    }
    let message = format!("Ignore {}", blockedby::short_path(path));
    if let Some(found) = super::secrets_in("", &message)
        .iter()
        .find(|one| one.certainty == Certainty::Definite)
    {
        return Err(named_a_secret(found.kind));
    }
    let line = ignoring(path).ok_or_else(|| {
        format!("{IGNORED} can't name {named}. Rename the file, then choose again.")
    })?;
    let found = super::secrets_in(IGNORED, &line);
    if !found.is_empty() {
        let allowlist = crate::diffscan::allowlist_at_head(root);
        if let Some(found) = super::not_allowed(&allowlist, IGNORED, &found).first() {
            return Err(named_a_secret(found.kind));
        }
    }
    // Under the claim, so no save stages the list half-way.
    let claim = Claim::of(root).ok_or(super::ALREADY_SAVING)?;
    if let Some(why) = crate::compat::read_only(root) {
        return Err(format!("nothing was written: {why}"));
    }
    // git writes no commit over an ignored file, so ignoring one an incoming commit changes would
    // leave that commit, and every push, waiting with nothing in the window to settle. Asked of
    // the commits already fetched.
    let branch = super::standing(root).branch;
    if super::changed_there(root, &branch)
        .iter()
        .any(|one| one == path)
    {
        return Err(format!(
            "{named} was not ignored: an incoming commit changes it too, and could not come in over \
             an ignored file. Move or rename the file, then save again."
        ));
    }
    if let Some(list) = taken_back_by(root, path)? {
        return Err(format!(
            "{} takes {named} back from every other list. Take its line out, then choose again.",
            shown::readable(&list, shown::DISPLAY_LIMIT)
        ));
    }
    let staged = super::staged_names(root)
        .map_err(|why| format!("git could not say what is staged: {why}"))?;
    // git ignores no file that is staged, so one somebody staged by hand leaves the index.
    if staged.iter().any(|one| one == path) {
        ondisk::hold_back(root, &[path])
            .map_err(|why| format!("git could not unstage {named}: {why}"))?;
    }
    let waits = if is_saved(root, IGNORED) {
        not_alone(root, IGNORED)
    } else {
        Some(format!(
            "Not saved: {IGNORED} has other changes that are not saved."
        ))
    };
    #[cfg(test)]
    super::tests::before_the_add(root);
    let file = root.join(IGNORED);
    let text = match std::fs::read(&file) {
        Ok(text) => text,
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(why) => return Err(format!("{IGNORED} can't be read: {why}")),
    };
    rewrite::replace(root, &file, &with_line(text, &line), Mode::Kept)
        .map_err(|why| format!("{IGNORED} can't be written: {why}"))?;
    let waits = if waits.is_none() {
        line_committed(root, &line, &message, say).err()
    } else {
        waits
    };
    let (answer, and) = if waits.is_some() {
        (IgnoreAnswer::Unsaved, "")
    // Pushed as a save's commit is, with nothing of the tree staged for it. One that did not go
    // through has said why.
    } else if save_as_pressed(root, &message, &claim, Staging::Nothing, say) == 0 {
        (IgnoreAnswer::Saved, ", and saved that")
    } else {
        (IgnoreAnswer::Saved, "")
    };
    say(Say::Done(
        format!(
            "Added {named} to the project's {IGNORED}{and}. The file stays on disk, and no save \
             takes it."
        )
        .into(),
    ));
    if let Some(why) = waits {
        say(Say::Info(why.into()));
    }
    Ok(answer)
}

/// Why a file whose name holds what looks like a secret is not ignored. The name is not repeated.
fn named_a_secret(kind: &str) -> String {
    format!(
        "Nothing was written: the file's name holds what looks like a secret ({kind}), and \
         ignoring it would save the name. Rename the file, then choose again."
    )
}

/// `text` with `line` as its last one.
fn with_line(mut text: Vec<u8>, line: &str) -> Vec<u8> {
    if !text.is_empty() && !text.ends_with(b"\n") {
        text.push(b'\n');
    }
    text.extend_from_slice(line.as_bytes());
    text.push(b'\n');
    text
}

/// Commits the project's `.gitignore` as the last commit has it and `line`, or says why the line
/// is on disk alone.
fn line_committed(root: &Path, line: &str, message: &str, say: Sink) -> Result<(), String> {
    super::git_files_refused(root).map_err(|why| format!("Not saved: {why}."))?;
    let head = head_of(root).map_err(|why| format!("Not saved: {why}"))?;
    let before = committed(root, &head, IGNORED).map_err(|why| format!("Not saved: {why}"))?;
    let after = String::from_utf8(with_line(before, line))
        .map_err(|_| format!("Not saved: {IGNORED} is not plain text as it is committed."))?;
    commit_file(root, &head, IGNORED, &after, message)
        .map_err(|why| format!("Not saved: {why}"))?;
    if let Err(why) = index_follows(root, IGNORED) {
        say(Say::Warn(why.into()));
    }
    Ok(())
}

/// The file `name` at the top of the project as the commit `head` has it, or nothing where it has
/// none. `Err` where git cannot say, so that nobody takes it for an empty one.
fn committed(root: &Path, head: &str, name: &str) -> Result<Vec<u8>, String> {
    let here = ["ls-tree", "-z", "--name-only", head, "--", name];
    if ondisk::listed(root, &here)?.is_empty() {
        return Ok(Vec::new());
    }
    super::raw(root, &["cat-file", "blob", &format!("{head}:{name}")])
        .ok_or_else(|| format!("git could not read {name} as it is committed."))
}

/// The list in a folder of the project that takes the file at `path` back from the one at the top,
/// where one does: the last list to name a file decides, and a folder's own is read after the top's.
fn taken_back_by(root: &Path, path: &str) -> Result<Option<String>, String> {
    // `<list>`, `<line>`, `<pattern>` and `<path>`, for the pattern that decides, and nothing
    // where none does, which git exits with 1 for.
    let args = ["check-ignore", "-v", "-z", "--no-index", "--stdin"];
    let input = [path.as_bytes(), b"\0"].concat();
    let run = git::run_with_input(root, &args, input, git::READ)
        .map_err(|gone| format!("git could not say what is ignored: {gone}"))?;
    if !matches!(run.code, Some(0 | 1)) {
        return Err(format!(
            "git could not say what is ignored: {}",
            String::from_utf8_lossy(&run.err).trim()
        ));
    }
    let said = String::from_utf8_lossy(&run.out);
    let mut fields = said.split('\0');
    let (Some(list), Some(_), Some(pattern)) = (fields.next(), fields.next(), fields.next()) else {
        return Ok(None);
    };
    Ok((pattern.starts_with('!') && list.ends_with("/.gitignore")).then(|| list.to_owned()))
}

/// Whether the file at `path` is as the last commit has it, on disk and staged, or in neither.
/// False where git cannot say.
fn is_saved(root: &Path, path: &str) -> bool {
    let args = [
        "--no-optional-locks",
        "status",
        "--porcelain=v1",
        "--",
        &literally(path),
    ];
    git::run(root, &args, git::READ).is_ok_and(|run| run.ok() && run.out.is_empty())
}

/// The line of a `.gitignore` at the top of the project that names the file at `path` and no
/// other: from the top, with each mark git reads as a pattern escaped. `None` for a name no line
/// can hold.
fn ignoring(path: &str) -> Option<String> {
    if path.contains(['\n', '\r', '\0']) {
        return None;
    }
    let mut line = String::from("/");
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[') {
            line.push('\\');
        }
        line.push(c);
    }
    // git drops blanks at the end of a line unless the last is escaped.
    if line.ends_with(' ') {
        line.pop();
        line.push_str("\\ ");
    }
    Some(line)
}

/// **Commits the allowlist as `change` makes it from the committed text**, and nothing else, under
/// the caller's claim. The commit is made off to the side and `HEAD` moved onto it only from the
/// commit that was read, so nothing staged and nothing in the working tree is in it.
///
/// The working copy follows where it was as committed. Where it was not it is left alone, and that
/// is said: it is still a change nobody has saved.
fn committed_as(
    root: &Path,
    message: &str,
    say: Sink,
    change: impl FnOnce(Option<&str>) -> Result<String, &'static str>,
) -> Result<(), String> {
    super::git_files_refused(root)?;
    if let Some(stopped) = gitstate::stopped(root) {
        return Err(format!("Not saved: {}.", stopped.why()));
    }
    let head = head_of(root)?;
    let (name, before) = crate::diffscan::allowlist_file_at(root, &head)
        .map_or((scanallow::NEW_FILE, None), |(name, text)| {
            (name, Some(text))
        });
    if let Some(why) = paths_unsaved(root, &[name.to_owned()]) {
        return Err(why);
    }
    let after = change(before.as_deref())?;
    let file = root.join(name);
    let as_committed = match (std::fs::read(&file), &before) {
        (Ok(bytes), Some(text)) => bytes == text.as_bytes(),
        (Err(gone), None) => gone.kind() == std::io::ErrorKind::NotFound,
        _ => false,
    };
    commit_file(root, &head, name, &after, message)?;
    index_follows(root, name)?;
    if !as_committed {
        say(Say::Warn(
            format!(
                "{name} on disk has changes of its own. They are not in this commit, and are still \
                 not saved."
            )
            .into(),
        ));
    } else if let Err(why) = rewrite::replace(root, &file, after.as_bytes(), Mode::Kept) {
        say(Say::Warn(
            format!("{name} on disk could not be brought up to date: {why}").into(),
        ));
    }
    Ok(())
}

/// The commit the project is on, or what is said where it has none.
fn head_of(root: &Path) -> Result<String, &'static str> {
    line_of(root, &["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .ok_or("this project has no commit yet. Save it first.")
}

/// Commits `head` with `text` as the file `name` and nothing else changed, made off to the side,
/// and moves `HEAD` onto it only from `head`. `Err` where nothing was moved.
fn commit_file(
    root: &Path,
    head: &str,
    name: &str,
    text: &str,
    message: &str,
) -> Result<(), String> {
    let sign = crate::planesave::Settings::read(root).plane.sign.value;
    let tree = bringin::tree_with(root, head, name, text)?;
    let commit = bringin::commit_tree(root, &tree, &[head], message, sign)?;
    let moved = git::run(
        root,
        &["update-ref", "-m", message, "HEAD", &commit, head],
        super::WRITE,
    )
    .map_err(|gone| gone.to_string())?;
    if moved.ok() {
        Ok(())
    } else {
        Err(super::tail(&moved))
    }
}

/// The index follows `HEAD` for the one file `name`, or a later commit would take back what
/// [`commit_file`] committed. `Err` with what the person is told where it could not.
fn index_follows(root: &Path, name: &str) -> Result<(), String> {
    let unstaged = git::run(root, &["reset", "-q", "--", &literally(name)], super::WRITE);
    if unstaged.as_ref().is_ok_and(git::Run::ok) {
        return Ok(());
    }
    Err(format!(
        "The change to {name} was committed, and git could not read it back into its index. \
         Save again."
    ))
}
