// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat resumed on the pool it ran on** (#9798): its conversation is on that pool's runner,
//! so the chat starts there and nowhere else. Where the conversation is still on an older runner
//! the pool is moving off, which starts no new chat (ADR 0078, 2026-10-21), it is carried to the
//! pool's runner now first, its commits before it.
//!
//! What decides is asked of the runners as the person presses, and every doubt refuses in a
//! sentence that names the pool: a chat is never started without its conversation, beside a run
//! of it that still goes on, or from an older commit than its own last.
//!
//! Pools run on Unix alone, so elsewhere only the words of it are built.

#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use purlis_core::codelink::held::Held;

use crate::host::Moving;
#[cfg(unix)]
use crate::host::SessionHost;

/// A chat about to start again on its conversation on the pool it ran on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(unix), allow(dead_code))]
pub struct Resuming {
    /// The number it last ran under in this project.
    pub number: u32,
    /// Its conversation as a runner is asked for it, by its workspace and profile: `None` for a
    /// chat that has no profile, or works in no workspace, which no runner can look for. It is
    /// still started only on its pool, once its runner is reached and runs it no more.
    pub looked_for: Option<Moving>,
    /// Whether its harness keeps a conversation in a way purlis can look for and carry
    /// ([`purlis_core::conversationmove::moves`]). Never, where it can't be `looked_for`.
    pub can_be_carried: bool,
    /// The branch folder it works in, where it has one.
    pub folder: Option<InAFolder>,
}

/// The branch folder a chat works in.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(unix), allow(dead_code))]
pub struct InAFolder {
    pub repo: String,
    pub branch: String,
    /// The folder in the project, `/`-separated: the same on every machine.
    pub path: String,
}

/// What a runner's list says of the work no commit has where a chat works.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(unix), allow(dead_code))]
pub enum Uncommitted {
    None,
    /// The folder that holds some, in the project.
    In(String),
    /// The runner could not say, and why.
    NotSaid(String),
}

/// **Whether `held`, what a runner listed for `project` with what it could not read, has work no
/// commit has where `chat` works**: in its branch folder, or in any clone of its workspace where
/// it works in those. A file this project at `root` holds as the runner does is none of it, as a
/// drain reads it ([`purlis_core::codelink::held::changed_there_alone`]): a start sends what is
/// not committed here too.
#[cfg(unix)]
pub fn uncommitted(
    root: &Path,
    held: &[Held],
    unread: &[String],
    project: &str,
    chat: &Resuming,
) -> Uncommitted {
    let workspace = chat
        .looked_for
        .as_ref()
        .map(|moving| format!("workspaces/{}/", moving.workspace));
    let its = |path: &str| match (&chat.folder, &workspace) {
        (Some(folder), _) => path == folder.path,
        (None, Some(workspace)) => path
            .strip_prefix(workspace)
            .is_some_and(|rest| !rest.starts_with(".worktrees/")),
        (None, None) => false,
    };
    let mut listed = false;
    for one in held.iter().filter(|one| one.project == project) {
        if its(&one.path) {
            listed = true;
            if !purlis_core::codelink::held::changed_there_alone(root, one).is_empty() {
                return Uncommitted::In(one.path.clone());
            }
        }
    }
    match unread.first() {
        // A list that is not whole says nothing of a folder it leaves out.
        Some(why) if !listed || chat.folder.is_none() => Uncommitted::NotSaid(why.clone()),
        _ => Uncommitted::None,
    }
}

/// **Refuses where `host`, pool `pool`'s runner that has the conversation, still runs the chat**:
/// two programs on one conversation would each write over the other's.
#[cfg(unix)]
pub(crate) fn runs_no_more(
    host: &dyn SessionHost,
    pool: &str,
    chat: &Resuming,
) -> Result<(), String> {
    match host.left_known(chat.number) {
        Some(false) => Ok(()),
        Some(true) => Err(still_runs(pool)),
        None => Err(format!(
            "pool {pool}'s runner did not say whether it still runs this chat, and a second run on \
             its conversation would spoil it. Try again in a moment."
        )),
    }
}

#[cfg(unix)]
pub(crate) fn still_runs(pool: &str) -> String {
    format!(
        "it still runs on pool {pool}'s runner, so it was not started a second time. Wait for it \
         to end, then try again."
    )
}

/// What a chat whose conversation purlis cannot look for is told of while the pool is moving off
/// another: its harness keeps it where purlis cannot look, or it has no profile or workspace to
/// look by. Which of the two runners has it can't be known.
#[cfg(unix)]
pub(crate) fn cannot_be_carried(pool: &str) -> String {
    format!(
        "pool {pool} is moving to a new runner, and purlis can't carry this chat's conversation \
         from the older one. Try again once the older runner is gone, if the conversation was on \
         the new one."
    )
}

/// No runner of `pool` has the conversation, and each said so.
#[cfg(unix)]
pub(crate) fn on_no_runner(pool: &str) -> String {
    format!(
        "no runner of pool {pool} has its conversation. If Devices shows an older runner of \
         {pool} that purlis kept, press Bring back conversations there, then try again."
    )
}

/// `which`, a runner of `pool`, did not say whether it has the conversation. Why says what helps:
/// one too large to read is no smaller the next time.
#[cfg(unix)]
pub(crate) fn did_not_say(pool: &str, which: &str, why: &str) -> String {
    format!(
        "pool {pool}'s {which} could not be asked for its conversation ({why}), so it was not \
         started."
    )
}

/// **Carries `chat`'s conversation from `old`, a runner pool `pool` is moving off, to `now`, its
/// runner now**, once nothing there is left behind. `fetch` brings the older runner's commits
/// home. Changes nothing on the older runner, and the copy is read back and compared before
/// anything is started on it.
#[cfg(unix)]
pub(crate) fn carry(
    root: &Path,
    (old, now): (&dyn SessionHost, &dyn SessionHost),
    pool: &str,
    chat: &Resuming,
    fetch: impl FnOnce() -> Vec<String>,
) -> Result<(), String> {
    let Some(moving) = chat.looked_for.as_ref().filter(|_| chat.can_be_carried) else {
        return Err(cannot_be_carried(pool));
    };
    runs_no_more(old, pool, chat)?;
    // No fetch brings work no commit has, so the chat would go on without it. It is not lost: a
    // draining runner stays while it holds work that is not here ([`crate::poolfollow`]).
    let uncommitted = old.uncommitted_there(chat).map_err(|why| {
        format!(
            "pool {pool}'s older runner could not be asked what it holds that is not committed \
             ({why}). Try again."
        )
    })?;
    match uncommitted {
        Uncommitted::None => {}
        Uncommitted::In(folder) => {
            return Err(format!(
                "{folder} on pool {pool}'s older runner has changes that are not committed, and \
                 the chat would go on without them, so it was not started. That runner stays while \
                 it holds work that is not on this machine."
            ));
        }
        Uncommitted::NotSaid(why) => {
            return Err(format!(
                "pool {pool}'s older runner could not say whether this chat's folder has changes \
                 that are not committed ({why}), and the chat would go on without them, so it was \
                 not started."
            ));
        }
    }
    if let Some(why) = fetch().into_iter().next() {
        return Err(format!(
            "its commits did not come back from pool {pool}'s older runner ({why}), and the chat \
             would go on from an older one, so it was not started."
        ));
    }
    its_commits_are_here(root, pool, &moving.workspace, chat)?;

    let scratch = tempfile::Builder::new()
        .prefix("purlis-resume-")
        .tempdir()
        .map_err(|why| format!("there is no room on this machine to carry it: {why}"))?;
    let (out, back) = (scratch.path().join("out"), scratch.path().join("back"));
    // Why says what helps: a conversation too large to carry is no smaller the next time.
    let failed = |why: String| {
        format!(
            "its conversation was not copied to pool {pool}'s new runner ({why}), so it was not \
             started."
        )
    };
    let gone = || failed("the older runner no longer has it".to_owned());
    let shape = old
        .conversation_there(moving, &out)
        .map_err(failed)?
        .ok_or_else(gone)?;
    now.keeps_conversation(moving, &shape, &out)
        .map_err(failed)?;
    now.conversation_there(moving, &back)
        .map_err(failed)?
        .ok_or_else(|| failed("the new runner does not have what it was sent".to_owned()))?;
    let whole = std::fs::metadata(&out)
        .and_then(|sent| Ok(sent.len() == std::fs::metadata(&back)?.len()))
        .and_then(|same| Ok(same && copied(&back, &out)? == Copied::Whole))
        .map_err(|why| failed(why.to_string()))?;
    if !whole {
        return Err(format!(
            "{} Try again.",
            failed("the new runner holds only part of what it was sent".to_owned())
        ));
    }
    Ok(())
}

/// **Refuses where a commit fetched from pool `pool`'s runner is not on the branch here that the
/// chat's folder is sent from**: the chat would start on an older one.
#[cfg(unix)]
fn its_commits_are_here(
    root: &Path,
    pool: &str,
    workspace: &str,
    chat: &Resuming,
) -> Result<(), String> {
    use purlis_core::runnerhome::{At, fetched};
    let (branches, all_must_come) = match &chat.folder {
        Some(folder) => {
            let repo = purlis_core::repofolder::folder(root, workspace, &folder.repo)
                .map_err(|why| why.to_string())?;
            (vec![(repo, folder.branch.clone())], true)
        }
        None => (
            crate::runnercode::branches_here(root, workspace),
            // A clone the runner never held has nothing to come back.
            false,
        ),
    };
    for (repo, branch) in branches {
        match fetched(&repo, pool, &branch) {
            At::Here => {}
            At::NotFetched if !all_must_come => {}
            At::Beside => {
                return Err(format!(
                    "{branch} here does not hold the commits this chat made on pool {pool}'s \
                     runner. They are in {pool}/{branch}: merge them into {branch}, then try again."
                ));
            }
            At::NotFetched | At::NotKnown => {
                return Err(format!(
                    "{branch} did not come back from pool {pool}'s older runner, so the chat would \
                     go on from an older commit, and it was not started."
                ));
            }
        }
    }
    Ok(())
}

/// How the copy of a conversation on the pool's runner now stands to the one on an older runner.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Copied {
    /// All of it, and whatever the chat has said since.
    Whole,
    /// Only its beginning: a copy that was cut short.
    Part,
    /// Neither holds the other.
    Differs,
}

/// How the copy at `now` stands to the one at `old`. A conversation is only added to, so a whole
/// copy begins with the one it was made from.
#[cfg(unix)]
pub(crate) fn copied(now: &Path, old: &Path) -> std::io::Result<Copied> {
    let (is, was) = (std::fs::metadata(now)?.len(), std::fs::metadata(old)?.len());
    if !same_start(now, old, is.min(was))? {
        return Ok(Copied::Differs);
    }
    Ok(if is < was {
        Copied::Part
    } else {
        Copied::Whole
    })
}

/// What a pool's runner now that has another conversation under this chat's id is told of.
#[cfg(unix)]
pub(crate) fn two_conversations(pool: &str) -> String {
    format!(
        "pool {pool}'s new runner and its older one hold different conversations for this chat, and \
         purlis can't tell which is whole, so neither was started. Start a new chat to go on."
    )
}

/// Whether the files `one` and `other` begin with the same `most` bytes, read in pieces: a
/// conversation can be large.
#[cfg(unix)]
fn same_start(one: &Path, other: &Path, most: u64) -> std::io::Result<bool> {
    use std::io::Read;
    let open = |path: &Path| std::fs::File::open(path).map(|file| file.take(most));
    let (mut one, mut other) = (open(one)?, open(other)?);
    let (mut left, mut right) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    loop {
        let read = one.read(&mut left)?;
        if read == 0 {
            return Ok(true);
        }
        other.read_exact(&mut right[..read])?;
        if left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
