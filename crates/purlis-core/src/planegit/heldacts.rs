// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person may do about a file a save does not take** (ADR 0141): say that a value in
//! it is *Not a secret*, and take that back.
//!
//! **Each is the person's alone.** The window's own actions call these; no command, no tool of a
//! chat's and nothing the app does for a chat may.
//!
//! **The allowlist's commit is built from the committed file and one entry**, off to the side, as
//! a merge's is ([`super::bringin`]): the working copy is never read for it. A chat can write that
//! file, so an entry it wrote is never carried by a press on another one. A working copy that
//! differs stays as it is, unsaved, and is named.

use std::path::Path;

use super::{Claim, Request, Sink, Staging, Trigger, blockedby, bringin, gitstate, line_of};
use super::{literally, paths_unsaved, save_staging};
use crate::repocmd::Say;
use crate::rewrite::{self, Mode};
use crate::scanallow::{self, Allowlist, Seen};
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
    let spec = [literally(path)];
    let spec: Vec<&str> = spec.iter().map(String::as_str).collect();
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
        Staging::Named(&spec),
        say,
    )
}

/// **Not a secret**: adds an entry to the project's allowlist for one value in the file at `path`,
/// in that one file and by its fingerprint, commits the entry as the person's act, and saves the
/// file. `mark` is [`blockedby::mark_of`] as the window was given it, so a value that changed
/// since is never the one let through. Another value in the file is judged on its own.
pub fn not_a_secret(root: &Path, path: &str, mark: &str, say: Sink) -> u8 {
    let Some(claim) = Claim::of(root) else {
        return refuse(super::ALREADY_SAVING, say);
    };
    let named = shown::readable(path, shown::DISPLAY_LIMIT);
    let found = super::secrets_on_disk(root, path);
    let committed = crate::diffscan::allowlist_at_head(root);
    let judged = super::not_allowed(&committed, path, &found);
    let Some(one) = judged
        .into_iter()
        .find(|one| blockedby::mark_of(path, one) == mark)
    else {
        return refuse(format!("{named} {LOOK_AGAIN}"), say);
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
        return refuse(why, say);
    }
    let message = format!("Save {}", blockedby::short_path(path));
    save_one(root, path, &message, &claim, say)
}

/// **Remove the entry**: takes back [`not_a_secret`] for the value of `fingerprint` in the file at
/// `path`, commits that as the person's act, and pushes it. What was saved while the entry stood
/// stays saved: a value that was real has to be revoked where it was issued.
pub fn remove_entry(root: &Path, path: &str, fingerprint: &str, say: Sink) -> u8 {
    let Some(claim) = Claim::of(root) else {
        return refuse(super::ALREADY_SAVING, say);
    };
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
    let head = line_of(root, &["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .ok_or("this project has no commit yet. Save it first.")?;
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
    let sign = crate::planesave::Settings::read(root).plane.sign.value;
    let tree = bringin::tree_with(root, &head, name, &after)?;
    let commit = bringin::commit_tree(root, &tree, &[&head], message, sign)?;
    let moved = git::run(
        root,
        &["update-ref", "-m", message, "HEAD", &commit, &head],
        super::WRITE,
    )
    .map_err(|gone| gone.to_string())?;
    if !moved.ok() {
        return Err(super::tail(&moved));
    }
    // The index follows `HEAD` for this one file, or a later commit would take the entry back.
    let unstaged = git::run(root, &["reset", "-q", "--", &literally(name)], super::WRITE);
    if !unstaged.as_ref().is_ok_and(git::Run::ok) {
        return Err(format!(
            "The change to {name} was committed, and git could not read it back into its index. \
             Save again."
        ));
    }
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
