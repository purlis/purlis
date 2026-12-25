// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch follows its own held push, once the person approved it** (#10487), where the branch
//! is: on a pool's runner as on this machine.
//!
//! An approved CI-file push is published by the forge's API as one commit with the held tip's
//! files, whose id is never the tip's. The app moves a branch of its own machine's clone to it as
//! the person presses ([`crate::heldact::follow_published`]); a runner's folder is out of its
//! reach. So the push notes each commit the route held ([`note_held`]; [`note_held_by_the_window`] where
//! the person's machine made the push for the runner), and the folder's next push or update puts the
//! branch on the published commit itself, as last fetched ([`followed`]):
//!
//! - **only from a push held from this very folder**, by the note, which is in the project's own
//!   state, where no sandboxed chat writes. Equal files alone are not enough: a chat could write another branch's files and
//!   land on that branch's commit, passing for its holder (#8356);
//! - **only onto that push**, by the rule the app's own follow has: the commit's tree is the held
//!   tip's, and each of its parents is in the held tip's history;
//! - **with what was committed since on top**, each commit made on the held tip written again on
//!   its new parents with the files, author and message it had. No file is merged, so nothing can conflict, a merge
//!   stays a merge, and the index and the working tree stay as they are.
//!
//! Until the person approves it, an update for a chat merges its base in rather than rebasing
//! ([`waiting`]), as for a branch already pushed: a rebase would leave the held tip behind, and
//! nothing could follow it. A push by `git push` is not noted, as purlis does not run it.

use std::collections::HashMap;
use std::path::Path;

use super::{Here, Piece, commit_of, first_line, full_id, is_ancestor, ran, remote_of, short};
use crate::repocmd::Say;
use crate::worktree::{git, name};

/// The file that names the commits whose push the forge route held, oldest first, a line each:
/// the branch, the remote and the commit.
const HELD: &str = "purlis-held-pushes";

/// The most held pushes noted for one folder: the oldest goes first.
const AT_MOST: usize = 16;

/// What the person's machine says of the commit whose push it made for a runner and the route
/// held, before the whole id: what [`note_held_by_the_window`] reads.
const HELD_AT: &str = "The push that waits on the person is of commit ";

/// Says to the runner which commit this machine's push for it was held at, where `said`, what git
/// printed of the refusal, says it was: this machine sends the branch as it last fetched it, which
/// need not be what the runner has now.
pub(super) fn say_held(sent: &str, said: &str, say: &mut dyn FnMut(Say)) {
    if crate::heldact::said::is_a_held_push(said) {
        say(Say::Info(format!("{HELD_AT}{sent}").into()));
    }
}

/// **A push the person's machine made for this runner's `piece`, held** (#10175): `lines`, what
/// that machine answered, name the commit, which is noted as [`note_held`] notes one. Nothing is
/// noted where they name none, or one the folder's branch does not have. The lines to add.
pub(super) fn note_held_by_the_window(piece: &Piece, lines: &[Say]) -> Vec<Say> {
    let mut said = Vec::new();
    let named = lines.iter().find_map(|line| match line {
        Say::Info(text) => text.as_str().strip_prefix(HELD_AT).map(str::to_owned),
        _ => None,
    });
    let Some(sent) = named.filter(|id| full_id(id)) else {
        return said;
    };
    let noted = Here::of(piece, true).and_then(|here| {
        let has = commit_of(&here.folder, "HEAD")
            .map(|ours| is_ancestor(&here.folder, &sent, &ours))
            .transpose()?;
        if has == Some(true)
            && let Some(remote) = remote_of(&here.clone, &here.branch)
        {
            write(&here, &remote, &sent, &mut |line| said.push(line));
        }
        Ok(())
    });
    if let Err(why) = noted {
        said.push(Say::Warn(
            format!("purlis could not note the push that waits on the person: {why}").into(),
        ));
    }
    said
}

/// Notes that the push of `sent` to `remote` waits on the person, where `said`, what git printed
/// of the refusal, says so. Any other refusal notes nothing.
pub(super) fn note_held(
    here: &Here,
    remote: &str,
    sent: &str,
    said: &str,
    say: &mut dyn FnMut(Say),
) {
    if crate::heldact::said::is_a_held_push(said) {
        write(here, remote, sent, say);
    }
}

fn write(here: &Here, remote: &str, sent: &str, say: &mut dyn FnMut(Say)) {
    let line = format!("{} {remote} {sent}", here.branch);
    let mut lines = lines_of(here);
    lines.retain(|held| *held != line);
    lines.push(line);
    let kept = &lines[lines.len().saturating_sub(AT_MOST)..];
    let text = format!("{}\n", kept.join("\n"));
    if let Err(why) = super::note(&here.root, &here.notes, HELD, &text) {
        say(Say::Warn(
            format!(
                "purlis could not note the push it holds ({why}), so once the person approves it, \
                 {} will not follow the commit the forge makes of it",
                here.label
            )
            .into(),
        ));
    }
}

fn lines_of(here: &Here) -> Vec<String> {
    std::fs::read_to_string(here.notes.join(HELD))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The commits of `here`'s branch whose push to `remote` was held, the newest first.
fn held(here: &Here, remote: &str) -> Vec<String> {
    let of_this = format!("{} {remote} ", here.branch);
    lines_of(here)
        .iter()
        .rev()
        .filter_map(|line| line.strip_prefix(&of_this))
        .filter(|id| full_id(id))
        .map(str::to_owned)
        .collect()
}

/// Whether `here`'s branch has a commit whose push was held and that `onto` does not have: one a
/// rebase onto `onto` would leave behind.
pub(super) fn waiting(here: &Here, onto: &str) -> Result<bool, String> {
    let (Some(remote), Some(ours), Some(onto)) = (
        remote_of(&here.clone, &here.branch),
        commit_of(&here.folder, "HEAD"),
        commit_of(&here.folder, onto),
    ) else {
        return Ok(false);
    };
    for tip in held(here, &remote) {
        if is_ancestor(&here.folder, &tip, &ours)? && !is_ancestor(&here.folder, &tip, &onto)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// **`here`'s branch put on the forge's own commit of a push held from this folder**, where
/// `remote`'s copy of the branch, as last fetched, is one. Nothing moves where it is not, or where
/// the folder has it already.
pub(super) fn followed(here: &Here, remote: &str, say: &mut dyn FnMut(Say)) -> Result<(), String> {
    let held = held(here, remote);
    let copy = format!("refs/remotes/{remote}/{}", here.branch);
    let (false, Some(theirs), Some(ours)) = (
        held.is_empty(),
        commit_of(&here.clone, &copy),
        commit_of(&here.folder, "HEAD"),
    ) else {
        return Ok(());
    };
    let theirs = theirs.as_str();
    // Red first (#10487): nothing is followed yet, so the tests of it fail.
    if is_ancestor(&here.folder, theirs, &ours)? || held.len() < usize::MAX {
        return Ok(());
    }
    let Some(tip) = made_of(&here.folder, &held, theirs, &ours)? else {
        return Ok(());
    };
    let new = on_top(&here.folder, &tip, theirs, &ours, say)?;
    // The branch's reflog is written by name: never through a link left there.
    crate::worktree::ref_records_refused(&here.git_dir)?;
    let moved = git::run(
        &here.folder,
        &[
            "update-ref",
            "-m",
            "purlis: follows the CI-file push the person approved",
            &name::as_ref(&here.branch),
            &new,
            &ours,
        ],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !moved.ok() {
        return Err(format!(
            "git did not move {} to the commit {remote} made of its approved push: {}",
            here.branch,
            first_line(&moved.err)
        ));
    }
    say(Say::Info(
        format!(
            "the person approved the push purlis held at {}, and {remote} has it as {}, with the \
             same files. {} is on that commit now, with anything committed since on top",
            short(&tip),
            short(theirs),
            here.label
        )
        .into(),
    ));
    Ok(())
}

/// The commit of `held`, still in `ours`, that `theirs` was made of: it has that commit's files,
/// and each parent of `theirs` is in its history, as [`crate::heldact::published_as_approved`] asks
/// of the same commit on the person's machine. The parents are read from the commit itself,
/// so a clone cut to its tips reads them too.
fn made_of(
    dir: &Path,
    held: &[String],
    theirs: &str,
    ours: &str,
) -> Result<Option<String>, String> {
    let Some((tree, parents)) = tree_and_parents(dir, theirs)? else {
        return Ok(None);
    };
    if parents.is_empty() {
        return Ok(None);
    }
    'tips: for tip in held {
        if !is_ancestor(dir, tip, ours)?
            || tree_and_parents(dir, tip)?.is_none_or(|(its, _)| its != tree)
        {
            continue;
        }
        for parent in &parents {
            if !is_ancestor(dir, parent, tip)? {
                continue 'tips;
            }
        }
        return Ok(Some(tip.clone()));
    }
    Ok(None)
}

/// The tree and the parents commit `id` names, as its object has them; `None` where `dir` has no
/// such commit.
fn tree_and_parents(dir: &Path, id: &str) -> Result<Option<(String, Vec<String>)>, String> {
    let read = git::run_with_input(dir, &["cat-file", "commit", id], Vec::new(), git::READ)
        .map_err(|e| e.to_string())?;
    if read.code != Some(0) {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&read.out);
    let headers = || text.lines().take_while(|line| !line.is_empty());
    let named = |header: &str| {
        headers()
            .filter_map(|line| line.strip_prefix(header).map(str::to_owned))
            .collect::<Vec<_>>()
    };
    Ok(named("tree ")
        .into_iter()
        .next()
        .map(|tree| (tree, named("parent "))))
}

/// What `ours` is with `theirs` in the place of `tip`: each commit between `tip` and `ours`
/// written again on its new parents, signed where the app holds a key for a chat, and said where
/// one could not be.
fn on_top(
    dir: &Path,
    tip: &str,
    theirs: &str,
    ours: &str,
    say: &mut dyn FnMut(Say),
) -> Result<String, String> {
    let range = format!("{tip}..{ours}");
    let since = git::run(
        dir,
        &[
            "rev-list",
            "--reverse",
            "--topo-order",
            "--ancestry-path",
            &range,
        ],
        git::READ,
    )
    .map_err(|e| e.to_string())?;
    if !since.ok() {
        return Err(format!(
            "git could not list what was committed since the push purlis held: {}",
            first_line(&since.err)
        ));
    }
    let isolation = git::isolation();
    let signer = isolation.as_ref().and_then(git::Isolated::signer);
    let mut unsigned = None;
    let mut on = HashMap::from([(tip.to_owned(), theirs.to_owned())]);
    for id in since.out.lines().map(str::trim).filter(|id| !id.is_empty()) {
        let signed = signer.map(|key| crate::commitsign::signed_copy(dir, id, &on, key));
        let new = match signed {
            Some(Ok(new)) => new,
            other => {
                unsigned = Some(match other {
                    Some(Err(why)) => why,
                    _ => "purlis has no signing key here".to_owned(),
                });
                crate::commitsign::unsigned_copy(dir, id, &on)?
            }
        };
        on.insert(id.to_owned(), new);
    }
    // From a terminal, the person's own git is in charge of signing.
    if let Some(why) = unsigned.filter(|_| isolation.is_some()) {
        say(Say::Warn(
            format!(
                "the commits purlis put on the approved push are not signed: {why}. A repository \
                 that requires signed commits will refuse a pull request with them"
            )
            .into(),
        ));
    }
    let new = on
        .remove(ours)
        .ok_or("purlis could not tell what was committed since the push it held")?;
    // The index and the working tree are left as they are, so the files must be the same.
    let tree = |id: &str| ran(dir, &["rev-parse", &format!("{id}^{{tree}}")]);
    if tree(&new)? != tree(ours)? {
        return Err(
            "the commits purlis wrote on the approved push do not have the files the folder has, \
             so nothing was moved"
                .to_owned(),
        );
    }
    Ok(new)
}
