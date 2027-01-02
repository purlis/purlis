// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The branches a chat made through the forge route**, the app's own record (P0b).
//!
//! A chat may move (force-push) only a branch it created: one the forge confirmed it made, in a
//! push that went through the route. That fact is kept here, in the machine config root, which no
//! chat's sandbox can write, and nowhere a chat can influence: not the piece log (a chat can
//! write a `claimed` line into it), not a clone's refs (a chat can delete or never fetch them).
//!
//! One line of JSON per push the forge confirmed, appended (the creation first, then each later
//! push): `{"project_id","chat","host","repo","repo_id","branch","tip"}`. **Every part of the key
//! is a stable identity, none a name a person can reuse:** the plane's project id (a path can later
//! hold another project), the chat's id, and the forge's numeric id of the repo (a repo deleted and
//! made again at the same path has another one). `tip` is the commit that push left the branch at.
//!
//! **A chat may move a branch only from the tip it last put there.** For one `(host, repo id,
//! branch)` **the push line that stands decides** ([`tip_of`]): the last push line makes its project
//! and chat the owner and its `tip` the branch's tip, until a `gone` line of that chat ends it.
//! The route reads
//! this at every update it checks, not once at a run's start, and lets an update through only when
//! its old id *is* that tip. So a branch deleted and made again (by a colleague, or by another chat
//! the person let push it, whose line becomes the last), or pushed to by anyone else, has another
//! tip and the update is refused, whether or not a `gone` line was written and whether or not the
//! chat's run read an advertisement.
//!
//! **The route does not make a name again while its record is another chat's** (#7848,
//! [`name_hold`]): a forge that deleted the branch after a merge leaves the record standing,
//! and a second chat's push of the name would end it with no press of the person's. **Once that
//! chat has ended, the app frees the name itself** where the forge no longer lists the branch
//! (#9196, [`free_ended`]).
//!
//! **A record is never inherited**: a chat with another id (a resumed chat gets one) owns none of
//! them, and neither does a chat of another project with the same id; the route refuses every
//! update it makes to such a branch: the person pushes it.
//!
//! **A give is the one other line that makes an owner** (#10658, [`record_give`]): it names its
//! receiver as the `chat`, says who gave the branch and whose it was ([`Given`]), and has no `via`.
//! The receiver is the head owner from then on, and neither the giver nor the old owner is, as
//! if its own push through the route stood ([`Owner::is_head_owner`]), but that it may only add to
//! the branch. A build from before gives reads the line as the receiver's with no `via`: one that
//! may only add, and that no lineage counts. No name is inherited by it: it is an act of a chat,
//! written down.
//!
//! **A push confirmed after a give says so** (#10672, [`Line::since_give`]): the receiver's own, or
//! that of the chat that took the branch up once the receiver had ended. So the give is never read
//! as the person's Allow one push later, nor an Allow as the give. **Any other chat's push confirmed
//! then was checked before the give, and only moves the owner's tip** ([`Line::pushed_by`]).
//!
//! **One exception: the parent of an ended task, on the branch purlis cut for it** (ADR 0128,
//! amended 2026-11-24). The parent may take up the branch of its *direct* child, in the same
//! workspace, run by the same persona, whose task has ended, and only the branch purlis cut for
//! that task, where the last line is a route-confirmed push ([`Via::Route`], never the person's
//! Allow), from the same tip rule ([`tip_for`]). **The link is the app's own dispatch record**
//! ([`crate::dispatchrecord::lineage_allows`], which no sandboxed chat can write and which obeys
//! `[policy]`'s `lineage`, an allowance on by default whose strict value is `deny`), never a
//! session record or any file a chat writes. It never
//! reaches a protected branch or a delete: the route refuses those before it reads an owner.
//! **The confirmed push is then recorded under the pusher**, so the task can no longer move the
//! branch. The link runs one way: a task never moves a branch of the chat that dispatched it.
//! **While the task still runs, its parent may merge that branch and nothing else** (#9745;
//! amended 2026-12-25): [`Standing::RunningTask`], which no push and no other write reads.
//!
//! **A `gone` line is an earlier end of the record**, not the guard: the route reads the forge's
//! advertisement of the repo before a push, and a recorded branch it does not list gets a `gone`
//! line ([`forget`]), **naming the chat whose route read it** (or, from [`free_ended`], the ended
//! chat whose record the app's own read ends), and it ends that chat's record
//! only (#7848): the route does not make a held name again, but the record can still pass to
//! another chat (the person's Allow, or a parent's push of its ended task's branch) before the
//! first chat's route notes what it read, and that `gone` ends nothing of the new owner's. A
//! branch made again through the route is a new push line.
//!
//! **Fail closed.** A line with no project id or no repo id (written before they were keys) is
//! owned by nobody. A line whose `tip` is not a full commit id (missing, empty or garbled) leaves
//! the branch with no tip to match, so every update to it is refused. A line that does not parse
//! as JSON is skipped; what an update needs is a tip that line would have had to supply, so the
//! worst a skipped line does is leave an older tip that the forge itself no longer holds. **Not so
//! for a give**, which leaves the tip where it was: skipped, it would leave the old owner standing
//! at the forge's own tip. So a give that does not read whole is never skipped: the branch is
//! nobody's and its name is held, until the person's Allow or a `gone` line ([`standing`]). A push
//! through the route confirmed meanwhile was checked before the give, and is not recorded. **A merge
//! skips none** ([`merge_standing`]): a line after the branch's last push that does not read may
//! be a newer push of it, so the branch is nobody's until its next push is recorded (#10651).

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::dispatchrecord::{Link, TaskOn};

/// The file, in purlis's directory of the machine config root (`config_root` is the parent,
/// `~/.config`): the folder every sandbox denies a chat to write ([`crate::machine::dirs_spelled`]).
pub fn file_in(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join("forge-created-branches.jsonl")
}

/// One branch the forge confirmed a push made or moved, as the policy read it from the push's
/// command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedBranch {
    pub host: String,
    /// The lower-case repo path, kept for a person reading the file; never the key.
    pub repo: String,
    /// The forge's numeric id of the repo; `None` where the route does not know it, and then
    /// nothing is recorded.
    pub repo_id: Option<u64>,
    pub branch: String,
    /// The commit the push left the branch at.
    pub tip: String,
    /// **The push was checked as one that may only add to the branch** (the chat held it by the
    /// person's Allow, [`OwnedTip::fast_forward_only`]): its route line is recorded
    /// [`Via::Allow`] whatever the file says when the forge confirms it, so a line written
    /// between the check and the confirm can never drop the marker (#7841). Read only by a
    /// [`Via::Route`] record.
    pub fast_forward_only: bool,
}

#[derive(Serialize, Deserialize)]
struct Line {
    /// Present on a give alone, which has no `via`. **Written first**, so a line torn anywhere
    /// past this key still says it was a give ([`GIVEN_KEY`]).
    #[serde(
        default,
        deserialize_with = "given_or_damaged",
        skip_serializing_if = "Option::is_none"
    )]
    given: Option<GivenRead>,
    /// Absent in a line written before the plane's project id was a key: no project owns it.
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    chat: String,
    host: String,
    repo: String,
    /// Absent in a line written before the forge's repo id was a key: no repo owns it.
    #[serde(default)]
    repo_id: Option<u64>,
    branch: String,
    #[serde(default)]
    tip: String,
    /// The branch was seen gone from the forge by the route of the chat the line names: that
    /// chat's record of it ends ([`standing`]). With no chat (a line written before #7848), the
    /// record that stands ends, whoever's it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    gone: bool,
    /// How the line came to be written; absent before the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<Via>,
    /// On a push confirmed after a give, which has no `via`: the give the branch is held by since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since_give: Option<SinceGive>,
    /// On a push line whose `chat` did not push: the chat that did, which the give had already taken
    /// the branch from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pushed_by: Option<String>,
    /// On a give: when it was made, UTC, RFC 3339. What its giver said of a head until then counts
    /// for none ([`Pushers::voids`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    at: Option<String>,
}

/// The give a later push line follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SinceGive {
    by: String,
    from: String,
    /// The chat it was given to.
    to: String,
}

/// **How a push line came to be written**: what lets a reader tell a push the forge confirmed
/// through the route from the person's **Allow** (`docs/plane-format.md`). A line without it
/// (written before the key, or by [`record`]) is neither, and is never taken for a route push:
/// like an Allow, a branch it holds moves only forward ([`OwnedTip::fast_forward_only`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Via {
    /// The forge confirmed a push that went through the route.
    Route,
    /// The person pressed Allow on *Let this chat push it* ([`crate::windowonly::let_chat_push`]).
    Allow,
}

/// **Who gave a branch, and whose it was** (#10658): what a give line says beside its receiver,
/// the line's `chat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// The chat that gave it.
    pub by: String,
    /// The head owner it was given from.
    pub from: String,
}

impl Given {
    fn names_both(&self) -> bool {
        !self.by.is_empty() && !self.from.is_empty()
    }
}

/// A line's `given`, as it read. A key that is there and does not read as a [`Given`] is damage,
/// never a line without the key.
#[derive(Serialize)]
#[serde(untagged)]
enum GivenRead {
    Whole(Given),
    Damaged,
}

/// How the key of a give is spelled in the file. A quote inside a JSON string is escaped, so no
/// name a line holds can spell it.
const GIVEN_KEY: &str = r#""given":"#;

fn given_or_damaged<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<GivenRead>, D::Error> {
    let value = serde_json::Value::deserialize(de)?;
    Ok(Some(match serde_json::from_value::<Given>(value) {
        Ok(given) if given.names_both() => GivenRead::Whole(given),
        _ => GivenRead::Damaged,
    }))
}

/// How long a write waits for the one before it.
const WAIT: Duration = Duration::from_secs(5);

/// **One write of the record at a time**, from what it reads of it to its last line (#10674): a give
/// and a push confirmed meanwhile each write what they make of who holds the branch. Taken by every
/// writer, and by no reader.
fn one_writer(config_root: &Path) -> io::Result<crate::filelock::Held> {
    crate::filelock::beside(&file_in(config_root), WAIT, "the record of branches")
}

/// Writes `lines` at the record's end, as its one writer.
fn append(config_root: &Path, lines: &[Line]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let _one = one_writer(config_root)?;
    append_as_the_writer(config_root, lines)
}

/// [`append`], by a caller that is the [`one_writer`] already.
fn append_as_the_writer(config_root: &Path, lines: &[Line]) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(crate::machine::dir(config_root))?;
    let mut options = OpenOptions::new();
    options.create(true).read(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(file_in(config_root))?;
    // A last line with no end was torn: this one starts on a line of its own, not glued to it.
    let mut torn = !ends_a_line(&mut file)?;
    // One `write` per line to a file opened for append, so concurrent routes do not tear it.
    for line in lines {
        let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
        if std::mem::take(&mut torn) {
            text.insert(0, '\n');
        }
        text.push('\n');
        file.write_all(text.as_bytes())?;
    }
    file.flush()
}

/// Whether `file` is empty or its last byte ends a line.
fn ends_a_line(file: &mut std::fs::File) -> io::Result<bool> {
    if file.seek(SeekFrom::End(0))? == 0 {
        return Ok(true);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last == *b"\n")
}

/// Records that `chat` of the project with the stable id `project_id` made, or moved to a new tip,
/// each of `created`. A
/// branch whose repo id is not known is not recorded: it could never be matched.
pub fn record(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    created: &[CreatedBranch],
) -> io::Result<()> {
    record_via(config_root, project_id, chat, created, None)
}

/// [`record`], saying how the lines came to be written ([`Via`]): the route's confirmed push
/// is [`Via::Route`] (`forgeroute`'s `record_created`), the person's Allow [`Via::Allow`].
///
/// **A branch a chat owns by the person's Allow, or by a line with no `via`, stays non-lineage
/// when the chat pushes it again through the route**: the later line keeps the earlier one's
/// marker, so the Allow never becomes a route push one push later and so never chains to the
/// chat that asked for the child ([`tip_for`]). Only a branch the chat made through the route
/// itself, or took up by lineage from another chat, is a route line. **A push the route checked as
/// one that may only add** ([`CreatedBranch::fast_forward_only`]) is recorded [`Via::Allow`] from
/// that check, not from the file read again at the confirm, where another chat's line may stand
/// by then (#7841).
pub fn record_via(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    created: &[CreatedBranch],
    via: Option<Via>,
) -> io::Result<()> {
    if via == Some(Via::Route) {
        return record_pushed(config_root, project_id, chat, created, &|_, _| false);
    }
    let lines: Vec<Line> = created
        .iter()
        .filter(|c| c.repo_id.is_some())
        .map(|c| push_line(project_id, chat, c, via))
        .collect();
    append(config_root, &lines)
}

/// [`record_via`] of [`Via::Route`], where `takes_up(owner, branch)` says whether `chat` may take up
/// `branch` from `owner` now ([`crate::dispatchrecord::lineage_allows`]). It is asked only of a
/// branch another chat holds by a give.
///
/// **The push may have been checked before a give that stands now.** So where the branch was given,
/// a push makes its chat the owner only where the chat is the one that holds it, or may take it up.
/// Any other leaves the owner as it is, and moves its tip. Where the line that stands does not read,
/// the push is not recorded, and that is the error, once the others are.
pub fn record_pushed(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    created: &[CreatedBranch],
    takes_up: &dyn Fn(&str, &str) -> bool,
) -> io::Result<()> {
    if created.iter().all(|c| c.repo_id.is_none()) {
        return Ok(());
    }
    let _one = one_writer(config_root)?;
    let mut lines = Vec::new();
    let mut unread = None;
    for c in created {
        let Some(repo_id) = c.repo_id else {
            continue;
        };
        let stands = match owner_line_read(config_root, &c.host, repo_id, &c.branch) {
            Ok(stands) => stands,
            Err(why) => {
                unread = Some(why);
                continue;
            }
        };
        let its_own = stands
            .as_ref()
            .filter(|owner| owner.project == project_id && owner.chat == chat);
        let given = stands.as_ref().and_then(|owner| {
            let given = owner.given.as_ref()?;
            Some((owner, given))
        });
        if let Some((owner, given)) = given {
            let holds = its_own.is_some()
                || (owner.project == project_id && takes_up(&owner.chat, &c.branch));
            let (project, holder) = if holds {
                (project_id, chat)
            } else {
                (owner.project.as_str(), owner.chat.as_str())
            };
            lines.push(Line {
                since_give: Some(given.clone()),
                pushed_by: (!holds).then(|| chat.to_owned()),
                ..push_line(project, holder, c, None)
            });
            continue;
        }
        let via = if c.fast_forward_only {
            // The check read the chat's Allow: the marker it read is the one recorded.
            Some(Via::Allow)
        } else {
            its_own.map_or(Some(Via::Route), |earlier| earlier.via)
        };
        lines.push(push_line(project_id, chat, c, via));
    }
    append_as_the_writer(config_root, &lines)?;
    unread.map_or(Ok(()), Err)
}

fn push_line(project_id: &str, chat: &str, pushed: &CreatedBranch, via: Option<Via>) -> Line {
    Line {
        given: None,
        project_id: Some(project_id.to_owned()),
        chat: chat.to_owned(),
        host: pushed.host.clone(),
        repo: pushed.repo.clone(),
        repo_id: pushed.repo_id,
        branch: pushed.branch.clone(),
        tip: pushed.tip.clone(),
        gone: false,
        via,
        since_give: None,
        pushed_by: None,
        at: None,
    }
}

/// Records that `given.by` gave `branch`, at its `tip`, to the chat `to` of the project
/// `project_id`: `to` is the head owner from this line on. **Whether the give may be made is the
/// caller's to have settled** ([`super::branchgive::may_give`]); this writes it down.
///
/// **Only where the record still says what the give says**, read as the record's one writer: the
/// branch is `given.from`'s, as its head owner, at that `tip`. So a push confirmed just before is seen,
/// and one confirmed just after finds the give. A give that is refused, or that would make no owner,
/// writes nothing; **one whose line is not whole on the disk is an error, and is taken out again**.
pub fn record_give(
    config_root: &Path,
    project_id: &str,
    to: &str,
    given: &Given,
    branch: &CreatedBranch,
) -> io::Result<()> {
    let line = Line {
        given: Some(GivenRead::Whole(given.clone())),
        at: Some(jiff::Timestamp::now().to_string()),
        ..push_line(project_id, to, branch, None)
    };
    let names_all = given.names_both()
        && !branch.host.is_empty()
        && !branch.branch.is_empty()
        && to != given.by
        && to != given.from;
    let repo_id = branch
        .repo_id
        .filter(|_| names_all && !is_damaged_give(&line));
    let Some(repo_id) = repo_id else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the give names no owner, giver, other receiver, repo, branch or commit",
        ));
    };
    let _one = one_writer(config_root)?;
    let holds = owner_line_read(config_root, &branch.host, repo_id, &branch.branch)?;
    if !holds.is_some_and(|owner| {
        owner.is_head_owner()
            && owner.project == project_id
            && owner.chat == given.from
            && owner.tip.eq_ignore_ascii_case(&branch.tip)
    }) {
        return Err(io::Error::other(
            "the branch is not the one the give says, by purlis's record of pushes",
        ));
    }
    let path = file_in(config_root);
    let was = std::fs::metadata(&path)?.len();
    append_as_the_writer(config_root, &[line])
        .and_then(|()| std::fs::File::open(&path)?.sync_data())
        .inspect_err(|_| {
            // One that stays torn reads as damage, and then the branch is no chat's.
            let _ = OpenOptions::new()
                .write(true)
                .open(&path)
                .and_then(|file| file.set_len(was));
        })
}

/// Ends `chat`'s record of each of `gone`, in the project `project_id`: the forge's advertisement,
/// as that chat's route read it, no longer lists it. **The line names its chat, so it ends that
/// chat's record only** (#7848): where the record has since passed to another chat (the person's
/// Allow, or its parent's push by lineage), it ends nothing.
/// With no project or chat named it writes nothing: a line with no chat ends whoever's record.
pub fn forget(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    gone: &[CreatedBranch],
) -> io::Result<()> {
    if project_id.is_empty() || chat.is_empty() {
        return Ok(());
    }
    let lines: Vec<Line> = gone
        .iter()
        .filter(|c| c.repo_id.is_some())
        .map(|c| Line {
            tip: String::new(),
            gone: true,
            ..push_line(project_id, chat, c, None)
        })
        .collect();
    append(config_root, &lines)
}

/// **Ends the records of ended chats' branches the forge no longer lists** (#9196; ADR 0128,
/// amended 2026-12-07): of the project `project_id` alone, each record that stands whose chat
/// `ended` names and whose branch `listed` answers is not there gets that chat's `gone` line
/// ([`forget`]). `listed` is the app's own read of the forge, and **any error of it ends
/// nothing and stops the sweep**: a forge that refuses or limits is not asked again for the
/// branches after it. `ended` is asked again after the forge answers, and the record read again, so a
/// chat open once more, or a line written meanwhile, keeps its name.
///
/// At most `most` branches are asked about, starting at the `from`th of them and going round.
/// A caller that starts the next sweep at [`Swept::next`] reaches them all, past the one a
/// sweep stopped at.
pub fn free_ended(
    config_root: &Path,
    project_id: &str,
    ended: &dyn Fn() -> BTreeSet<String>,
    listed: &dyn Fn(&CreatedBranch) -> Result<bool, String>,
    from: usize,
    most: usize,
) -> io::Result<Swept> {
    let text = match text_of(config_root) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(Swept::default()),
        read => read?,
    };
    let chats = ended();
    let theirs: Vec<(Owner, CreatedBranch)> = standing_of(&text, project_id)
        .into_iter()
        .filter(|(owner, _)| chats.contains(&owner.chat))
        .collect();
    let len = theirs.len();
    let start = from % len.max(1);
    let mut swept = Swept::default();
    let mut asked = 0;
    let mut freed_at = Vec::new();
    for (at, (owner, branch)) in theirs
        .iter()
        .enumerate()
        .cycle()
        .skip(start)
        .take(most.min(len))
    {
        asked += 1;
        match listed(branch) {
            Ok(false) => {}
            Ok(true) => continue,
            Err(why) => {
                swept.unanswered = Some(why);
                break;
            }
        }
        let now = branch
            .repo_id
            .and_then(|repo_id| owner_line(config_root, &branch.host, repo_id, &branch.branch));
        if now.as_ref() != Some(owner) || !ended().contains(&owner.chat) {
            continue;
        }
        forget(
            config_root,
            project_id,
            &owner.chat,
            std::slice::from_ref(branch),
        )?;
        swept.freed.push(branch.clone());
        freed_at.push(at);
    }
    // The first not asked about, counted in the list as it is without the ones freed.
    let stop = (start + asked) % len.max(1);
    swept.next = stop - freed_at.iter().filter(|at| **at < stop).count();
    Ok(swept)
}

/// What one sweep of [`free_ended`] did.
#[derive(Debug, Default)]
pub struct Swept {
    /// The records it ended.
    pub freed: Vec<CreatedBranch>,
    /// Where the next sweep starts.
    pub next: usize,
    /// Why it stopped early, where the forge did not answer.
    pub unanswered: Option<String>,
}

/// Every record of the project `project_id` that stands in `text`, whatever its repo, with its
/// owner, in the order its repo and then its branch was first seen.
fn standing_of(text: &str, project_id: &str) -> Vec<(Owner, CreatedBranch)> {
    let mut repos: Vec<(String, u64)> = Vec::new();
    for line in text.lines() {
        if let Ok(Line {
            host,
            repo_id: Some(repo_id),
            ..
        }) = serde_json::from_str::<Line>(line)
            && !repos.iter().any(|(h, id)| *h == host && *id == repo_id)
        {
            repos.push((host, repo_id));
        }
    }
    repos
        .iter()
        .flat_map(|(host, repo_id)| standing(text, host, *repo_id, None))
        .filter_map(|(_, line)| {
            let line = line?;
            let owner = owner_in(&line).filter(|owner| owner.project == project_id)?;
            let branch = CreatedBranch {
                host: line.host,
                repo: line.repo,
                repo_id: line.repo_id,
                branch: line.branch,
                tip: owner.tip.clone(),
                fast_forward_only: false,
            };
            Some((owner, branch))
        })
        .collect()
}

/// The record file's text: the one way it is opened to be read.
fn text_of(config_root: &Path) -> io::Result<String> {
    #[cfg(any(test, feature = "test-support"))]
    reads::one();
    std::fs::read_to_string(file_in(config_root))
}

/// How many times this thread has opened the record file to read it, for a test that holds a merge
/// to one, as [`crate::dispatchrecord::reads`] counts the dispatch records.
#[cfg(any(test, feature = "test-support"))]
pub mod reads {
    use std::cell::Cell;

    thread_local! {
        static READS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn one() {
        READS.with(|reads| reads.set(reads.get() + 1));
    }

    /// The reads since the last call, and counting begins again.
    pub fn taken() -> usize {
        READS.with(|reads| reads.replace(0))
    }
}

/// A full commit id: 40 (SHA-1) or 64 (SHA-256) hex digits.
pub fn is_commit_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// For each branch of the repo `repo_id` on `host`, in the order first seen: the tip `chat` of
/// `project_id` last put on it, or `None` where the last line is nobody's, someone else's, gone
/// or has no tip that reads. Any doubt (no file, an unreadable one) is no branch.
fn decided(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
) -> Vec<(String, Option<String>)> {
    let Ok(text) = text_of(config_root) else {
        return Vec::new();
    };
    standing(&text, host, repo_id, None)
        .into_iter()
        .map(|(branch, line)| {
            let tip = line
                .and_then(|l| owner_in(&l))
                .filter(|o| o.project == project_id && o.chat == chat)
                .map(|o| o.tip);
            (branch, tip)
        })
        .collect()
}

/// **The push line that stands** for each branch of the repo `repo_id` on `host` (only `branch`
/// where one is named), in the order first seen: the last push line, unless a `gone` line ended
/// it since. **A `gone` line ends only the record of the chat it names** (#7848): the standing
/// line's project and chat must be the `gone` line's, so a chat whose route read the forge while
/// a merge had deleted the name never ends the record of a chat the name has passed to since. A
/// `gone` line with no chat (written before the key) ends whichever line stands.
///
/// **A give that does not read whole stands as damage** ([`is_damaged_give`]), so no line under it
/// makes an owner. One that does not say its branch damages every branch's line before it.
fn standing(
    text: &str,
    host: &str,
    repo_id: u64,
    branch: Option<&str>,
) -> Vec<(String, Option<Line>)> {
    let mut standing: Vec<(String, Option<Line>)> = Vec::new();
    for line in text.lines() {
        let read = serde_json::from_str::<Line>(line).ok();
        let names_a_give = match &read {
            Some(line) => line.given.is_some() && line.repo_id.is_none(),
            None => line.contains(GIVEN_KEY),
        };
        if names_a_give {
            for (_, stands) in &mut standing {
                if let Some(stands) = stands {
                    stands.given = Some(GivenRead::Damaged);
                }
            }
            continue;
        }
        let Some(line) = read else {
            continue;
        };
        if line.host != host
            || line.repo_id != Some(repo_id)
            || branch.is_some_and(|b| b != line.branch)
        {
            continue;
        }
        let at = match standing.iter().position(|(b, _)| *b == line.branch) {
            Some(at) => at,
            None => {
                standing.push((line.branch.clone(), None));
                standing.len() - 1
            }
        };
        let entry = &mut standing[at].1;
        if !line.gone || line.given.is_some() {
            *entry = Some(line);
        } else if line.chat.is_empty()
            || entry
                .as_ref()
                .is_some_and(|s| s.project_id == line.project_id && s.chat == line.chat)
        {
            *entry = None;
        }
    }
    standing
}

/// Who the push line that stands for `branch` of the repo `repo_id` on `host` makes its owner, and
/// the tip it left: `(project id, chat, tip)`, **read from the file now**. `None` unless that line is a
/// push with a project, a chat and a tip that reads.
pub fn owner_of(
    config_root: &Path,
    host: &str,
    repo_id: u64,
    branch: &str,
) -> Option<(String, String, String)> {
    owner_line(config_root, host, repo_id, branch).map(|o| (o.project, o.chat, o.tip))
}

/// **The line by which `chat` of the project `project_id` holds a branch `branch` it was given**, in
/// whichever repo that is: for a reader that knows the chat's folder and not the forge's repo. `None`
/// where it holds none so, and where the record does not read.
pub fn given_to(config_root: &Path, project_id: &str, chat: &str, branch: &str) -> Option<Owner> {
    let text = text_of(config_root).ok()?;
    standing_of(&text, project_id)
        .into_iter()
        .find(|(owner, at)| owner.chat == chat && at.branch == branch && owner.was_given_it())
        .map(|(owner, _)| owner)
}

/// The last line for a branch, as [`owner_of`] reads it, with how it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub project: String,
    pub chat: String,
    /// Lower-case.
    pub tip: String,
    pub via: Option<Via>,
    /// The give it holds the branch by, where the line that stands is one or a push since.
    given: Option<SinceGive>,
}

impl Owner {
    /// **Whether it is the head owner**: a push through the route stands for it, or a give. The
    /// person's Allow, and a line with no marker, make none. Every reader that asks whether a line
    /// counts for a lineage or a vouch asks this.
    pub fn is_head_owner(&self) -> bool {
        self.via == Some(Via::Route) || self.given.is_some()
    }

    /// Who gave it the branch, and whose it was before, where it holds it by a give.
    pub fn given(&self) -> Option<Given> {
        self.given.as_ref().map(|given| Given {
            by: given.by.clone(),
            from: given.from.clone(),
        })
    }

    /// Whether the branch was given to this very chat: not where it took it up from the receiver.
    pub fn was_given_it(&self) -> bool {
        self.given.as_ref().is_some_and(|g| g.to == self.chat)
    }

    /// The tip it left, for a chat that may move the branch from it.
    fn own_tip(self) -> OwnedTip {
        OwnedTip {
            fast_forward_only: self.via != Some(Via::Route),
            given: self.given.is_some(),
            tip: self.tip,
        }
    }
}

/// **The chat [`owner_of`] names, told apart from a record that could not be read** (#8356):
/// `Ok(None)` where there is no record file or it names no owner, and an error where the file is
/// there and could not be read, or the branch's give does not read, so a caller that lets
/// something through only for a branch no other chat owns refuses rather than read that as no
/// owner.
pub fn owner_read(
    config_root: &Path,
    host: &str,
    repo_id: u64,
    branch: &str,
) -> std::io::Result<Option<String>> {
    Ok(owner_line_read(config_root, host, repo_id, branch)?.map(|owner| owner.chat))
}

/// [`owner_of`], with the line's [`Via`].
pub fn owner_line(config_root: &Path, host: &str, repo_id: u64, branch: &str) -> Option<Owner> {
    owner_line_read(config_root, host, repo_id, branch)
        .ok()
        .flatten()
}

/// [`owner_line`], told apart from a record that could not be read, as [`owner_read`] says, from
/// **one read of the file**.
pub fn owner_line_read(
    config_root: &Path,
    host: &str,
    repo_id: u64,
    branch: &str,
) -> io::Result<Option<Owner>> {
    let text = match text_of(config_root) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(None),
        read => read?,
    };
    owner_that_stands(&text, host, repo_id, branch)
}

/// **The record as one read of the file found it**, for a merge, which asks it both who owns the
/// head ([`merge_standing_in`]) and who ever pushed it ([`Self::pushers`]).
#[derive(Debug)]
pub struct Pushes {
    path: PathBuf,
    /// `None` where the file is there and did not read; empty where there is none.
    text: Option<String>,
}

impl Pushes {
    pub fn read(config_root: &Path) -> Self {
        Self {
            path: file_in(config_root),
            text: match text_of(config_root) {
                Err(why) if why.kind() == io::ErrorKind::NotFound => Some(String::new()),
                read => read.ok(),
            },
        }
    }

    /// [`owner_line_read`] for a merge: unread too where a line after the branch's last push may
    /// be a newer one that does not read ([`hides_a_newer_push`]), or the line that stands is a give
    /// that does not ([`is_damaged_give`]).
    fn newest_owner(
        &self,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Result<Option<Owner>, NewestUnread> {
        let text = self.text.as_deref().ok_or(NewestUnread)?;
        if hides_a_newer_push(text, host, repo_id, branch) {
            return Err(NewestUnread);
        }
        owner_that_stands(text, host, repo_id, branch).map_err(|_| NewestUnread)
    }

    /// **The head owner of `branch`** ([`Owner::is_head_owner`]), for a give: unread as it is for a
    /// merge, where the branch's newest push can't be told.
    pub(super) fn head_owner(
        &self,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Result<Option<Owner>, NewestUnread> {
        let owner = self.newest_owner(host, repo_id, branch)?;
        Ok(owner.filter(Owner::is_head_owner))
    }

    /// **What holds the base of the merge of `head` from `chat` of `project_id`** (#10663): the
    /// line that stands for it is any other chat's, a task of this one's included, or it can't be
    /// told whose it is. `None` where it is this chat's own, or no chat's. `name_of` says what a
    /// chat of this project is called.
    pub fn base_held_from(
        &self,
        project_id: Option<&str>,
        chat: &str,
        head: &HeadToMerge<'_>,
        name_of: &dyn Fn(&str) -> Option<String>,
    ) -> Option<BaseHeld> {
        match self.newest_owner(head.host, head.repo_id, head.base_ref?) {
            Err(NewestUnread) => Some(BaseHeld::RecordUnread),
            Ok(None) => None,
            Ok(Some(owner)) => {
                let this_projects = project_id == Some(owner.project.as_str());
                (!this_projects || owner.chat != chat).then(|| BaseHeld::Anothers {
                    owner: this_projects.then(|| name_of(&owner.chat)).flatten(),
                })
            }
        }
    }

    /// **The chat below `chat` that pushed `head`** (#10668), of a head `chat` may merge: `None`
    /// where the line that stands is its own, and a chat with no name where that can't be told.
    /// `name_of` says what a chat of this project is called.
    pub fn pushed_below(
        &self,
        chat: &str,
        head: &HeadToMerge<'_>,
        name_of: &dyn Fn(&str) -> Option<String>,
    ) -> Option<PushedBelow> {
        let owner = match self.newest_owner(head.host, head.repo_id, head.branch) {
            Ok(Some(owner)) if owner.chat == chat => return None,
            Ok(Some(owner)) => name_of(&owner.chat),
            Ok(None) | Err(NewestUnread) => None,
        };
        Some(PushedBelow { owner })
    }

    /// **Who pushed `branch` of the repo `repo_id` on `host`, ever**: for a vouch, which no chat
    /// that pushed the branch may give (#10645). A line that ended a record, or one another chat's
    /// push came after, takes no chat off it.
    ///
    /// **Fail closed, unlike the other readers here**: any line that does not parse, or a give that
    /// does not read whole, may be of this very branch, so it makes the whole record unread. A chat
    /// a branch was given to counts as one that pushed it. No file is a record of no pushes.
    pub fn pushers(
        &self,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Result<Pushers, PushersUnread> {
        let unread = |line| PushersUnread {
            path: self.path.clone(),
            line,
        };
        let text = self.text.as_deref().ok_or_else(|| unread(None))?;
        let mut chats = Vec::new();
        let mut receivers = Vec::new();
        let mut heads = Vec::new();
        for (at, line) in text.lines().enumerate() {
            let line: Line = serde_json::from_str(line).map_err(|_| unread(Some(at + 1)))?;
            if is_damaged_give(&line) {
                return Err(unread(Some(at + 1)));
            }
            let of_it = line.host == host && line.repo_id == Some(repo_id) && line.branch == branch;
            if !of_it || line.gone || line.chat.is_empty() {
                continue;
            }
            heads.push(Head {
                tip: line.tip.to_ascii_lowercase(),
                checked_before_a_give: line.pushed_by.is_some(),
                given_by: match &line.given {
                    Some(GivenRead::Whole(given)) => Some(given.by.clone()),
                    _ => None,
                },
                given_at: line.at,
                given_from: match &line.given {
                    Some(GivenRead::Whole(given)) => Some(given.from.clone()),
                    _ => None,
                },
                pushed_by: None,
            });
            let by = line.pushed_by.unwrap_or_else(|| line.chat.clone());
            if line.given.is_some() {
                receivers.push(line.chat);
            } else {
                if let Some(head) = heads.last_mut() {
                    head.pushed_by = Some(by.clone());
                }
                chats.push(by);
            }
        }
        let owner = standing(text, host, repo_id, Some(branch))
            .pop()
            .and_then(|(_, line)| owner_in(&line?));
        Ok(Pushers {
            owner,
            chats,
            receivers,
            heads,
        })
    }
}

/// The branch's newest push can't be told ([`Pushes::newest_owner`]).
pub(super) struct NewestUnread;

/// Who the line of `text` that stands for `branch` makes its owner: an error where it is a give
/// that does not read whole.
fn owner_that_stands(
    text: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
) -> io::Result<Option<Owner>> {
    let Some((_, Some(line))) = standing(text, host, repo_id, Some(branch)).pop() else {
        return Ok(None);
    };
    if is_damaged_give(&line) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a line that may give the branch to another chat does not read",
        ));
    }
    Ok(owner_in(&line))
}

/// Whether `line` is a give that makes no owner of the branch it is about.
fn is_damaged_give(line: &Line) -> bool {
    line.given.is_some() && (line.repo_id.is_none() || owner_in(line).is_none())
}

/// Whether a line of `text` after the last push of `branch` that reads may be a newer push of it:
/// one that does not read, or one of that branch name on `host` that names no repo id.
fn hides_a_newer_push(text: &str, host: &str, repo_id: u64, branch: &str) -> bool {
    for line in text.lines().rev().filter(|line| !line.trim().is_empty()) {
        let Ok(line) = serde_json::from_str::<Line>(line) else {
            return true;
        };
        if line.host != host || line.branch != branch {
            continue;
        }
        match line.repo_id {
            None => return true,
            Some(id) if id == repo_id && !line.gone => return false,
            Some(_) => {}
        }
    }
    false
}

/// Who a line makes the owner: `None` unless it has a project, a chat and a tip that reads, and,
/// on a give, a `given` that does. A give is told by `given` alone, so a `via` beside it counts
/// for nothing; one that says the branch is `gone` too contradicts itself, and makes no owner.
fn owner_in(line: &Line) -> Option<Owner> {
    let project = line.project_id.clone().filter(|p| !p.is_empty())?;
    let given = match &line.given {
        None => line.since_give.clone(),
        Some(GivenRead::Whole(given)) if !line.gone => Some(SinceGive {
            by: given.by.clone(),
            from: given.from.clone(),
            to: line.chat.clone(),
        }),
        Some(_) => return None,
    };
    (!line.chat.is_empty() && is_commit_id(&line.tip)).then(|| Owner {
        project,
        chat: line.chat.clone(),
        tip: line.tip.to_ascii_lowercase(),
        via: line.via.filter(|_| given.is_none()),
        given,
    })
}

/// **Every chat the record says pushed a branch**, and the one whose line stands
/// ([`Pushes::pushers`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pushers {
    /// Whose push line stands, as [`owner_line`] answers.
    pub owner: Option<Owner>,
    chats: Vec<String>,
    /// Every chat it was given to.
    receivers: Vec<String>,
    /// Every head the record says it had, oldest first.
    heads: Vec<Head>,
}

/// One head of a branch, by one line of the record.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    /// Lower-case.
    tip: String,
    /// The push was checked before a give that stood as it was confirmed.
    checked_before_a_give: bool,
    /// The chat that gave the branch at this head, where the line is a give, and when.
    given_by: Option<String>,
    given_at: Option<String>,
    /// The chat it was given from, where the line is a give.
    given_from: Option<String>,
    /// The chat that pushed it, where the line is a push.
    pushed_by: Option<String>,
}

impl Pushers {
    /// Every chat that pushed the branch, standing or not: not one that was only given it.
    pub(super) fn chats(&self) -> impl Iterator<Item = &str> {
        self.chats.iter().map(String::as_str)
    }

    /// Whether chat `chat` pushed the branch, or was given it, whoever's it is now.
    pub fn has(&self, chat: &str) -> bool {
        self.pushed(chat) || self.receivers.iter().any(|given| given == chat)
    }

    /// Whether chat `chat` pushed the branch.
    pub fn pushed(&self, chat: &str) -> bool {
        self.chats.iter().any(|pushed| pushed == chat)
    }

    /// **The chat that last pushed the head `sha`**, which a chat the branch was given to since did
    /// not. `None` where no line says.
    pub fn pusher_of(&self, sha: &str) -> Option<&str> {
        let of_it = self.heads.iter().rev();
        of_it
            .filter(|head| head.tip.eq_ignore_ascii_case(sha))
            .find_map(|head| head.pushed_by.as_deref())
    }

    /// **The give that holds the branch now, where `chat` had the branch before it** or before an
    /// earlier give: the chat that made it, and the one it was made to. `None` where the branch is
    /// `chat`'s again, by a push, the person's Allow or a give.
    pub fn given_away_by(&self, chat: &str) -> Option<(&str, &str)> {
        let owner = self.owner.as_ref()?;
        let give = owner.given.as_ref()?;
        let had_it = self
            .heads
            .iter()
            .any(|head| head.given_from.as_deref() == Some(chat));
        (had_it && owner.chat != chat && give.to != chat)
            .then_some((give.by.as_str(), give.to.as_str()))
    }

    /// **Whether what `chat` said of a head at `said_at` is void since its give of the branch**
    /// (#10674): it was said before the last give `chat` made, or as it was made. So no vouch of a
    /// giver's from before counts for any head of the receiver's. A time that does not read voids it.
    pub fn voids(&self, chat: &str, said_at: &str) -> bool {
        let of_chat = |head: &&Head| head.given_by.as_deref() == Some(chat);
        let Some(give) = self.heads.iter().rfind(of_chat) else {
            return false;
        };
        let time = |at: &str| at.parse::<jiff::Timestamp>().ok();
        let gave = give.given_at.as_deref().and_then(time);
        match (gave, time(said_at)) {
            (Some(gave), Some(said)) => said <= gave,
            _ => true,
        }
    }

    /// **Whether `chat` gave the branch and `sha` is no head pushed since** (D4.5): it may not vouch
    /// for that head, and a vouch it gave for it is void. A head the branch had at the give or
    /// before, or by a push that was in flight then, is none pushed since, though it came back later.
    pub fn gave_before(&self, chat: &str, sha: &str) -> bool {
        let Some(give) = self
            .heads
            .iter()
            .rposition(|head| head.given_by.as_deref() == Some(chat))
        else {
            return false;
        };
        let (until, since) = self.heads.split_at(give + 1);
        let at = |head: &&Head| head.tip.eq_ignore_ascii_case(sha);
        let old = until.iter().any(|head| at(&head))
            || since
                .iter()
                .any(|head| at(&head) && head.checked_before_a_give);
        old || !since.iter().any(|head| at(&head))
    }
}

/// **The record is there and does not read whole** ([`Pushes::pushers`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushersUnread {
    pub path: PathBuf,
    /// The first line that does not read, from 1; `None` where the file itself did not read.
    pub line: Option<usize>,
}

/// **Why a push may not make a branch name**, so the refusal says what actually failed (#9217).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameHold {
    /// The record names another chat as the owner.
    AnothersRecord,
    /// The record file is there and does not read, so every name is held, or the name's give
    /// does not.
    RecordUnread,
    /// The project's id does not read, so whose any record is can't be told: every name is held.
    ProjectIdUnread,
}

/// **Whether the name `branch` is held from `chat`, and why**: the push line that stands names an
/// owner that [`owned_tip_for`] would not answer `chat` of `project_id` for (neither the chat
/// itself nor, by `lineage`, its ended task). Making the name again through the route would end
/// that record, so the route does not (#7848). A record file that is there and does not read
/// holds every name. `None` is free to make.
pub fn name_hold(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
    lineage: &dyn Fn(&str) -> bool,
) -> Option<NameHold> {
    match owner_read(config_root, host, repo_id, branch) {
        Err(_) => Some(NameHold::RecordUnread),
        Ok(None) => None,
        Ok(Some(_)) => owned_tip_for(
            config_root,
            project_id,
            chat,
            host,
            repo_id,
            branch,
            lineage,
        )
        .is_none()
        .then_some(NameHold::AnothersRecord),
    }
}

/// [`tip_of`], or, where the branch's last line makes a **head owner** ([`Owner::is_head_owner`]: a
/// route-confirmed push or a give) of a chat of the same project and `lineage(owner)` says `chat`
/// may take it up (a parent and its ended child's cut branch:
/// [`crate::dispatchrecord::lineage_allows`], from the app's own dispatch records, asked only when
/// the branch is another chat's), that line's tip. A line the
/// person's Allow wrote, or one with no `via`, is never lineage.
pub fn tip_for(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
    lineage: &dyn Fn(&str) -> bool,
) -> Option<String> {
    owned_tip_for(
        config_root,
        project_id,
        chat,
        host,
        repo_id,
        branch,
        lineage,
    )
    .map(|t| t.tip)
}

/// **Why the record gives a chat no standing on the head of a merge** ([`Standing::Not`]), for the
/// words a held merge is told with (#9745). It lets nothing through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOwned {
    /// The record does not read, or a line that may be the branch's newest push does not.
    RecordUnread,
    /// No line that stands makes a chat its owner.
    Nobody,
    /// A line stands, at the forge's tip, that counts for no chat here: another project's, or one
    /// that is no route push and no give (the person's Allow).
    DoesNotCount,
    /// `owner` pushed it, whom the chat did not start, nor did a task of its. `None` is a chat
    /// purlis has no name for.
    NotAbove { owner: Option<String> },
    /// `owner`, a task of the chat's, pushed it as another persona.
    AnotherPersona { owner: Option<String> },
    /// A task below the chat pushed `branch`, which purlis did not cut for it.
    NotCut { branch: String },
    /// The chat is above `owner`, which pushed it, by more than one step, and the project's
    /// `[merge_lineage]` is not in force. `the_key_alone` where nothing else holds the merge.
    MoreThanOneStep {
        owner: Option<String>,
        the_key_alone: bool,
    },
    /// A task below the chat pushed it, and the project denies `[policy] lineage`.
    LineageDenied,
    /// A dispatch record on the way from the chat to `owner`, which pushed it, does not read.
    DispatchUnread { owner: Option<String> },
    /// The forge's tip is not the push that stands, whoever's it is: the branch moved since.
    MovedSince,
}

/// The head one merge merges, as the forge says it now, and the request it is the head of: what
/// [`merge_standing`] is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadToMerge<'a> {
    pub host: &'a str,
    /// The forge's numeric id of the repo.
    pub repo_id: u64,
    pub branch: &'a str,
    /// The forge's tip of `branch`, which the merge is pinned to.
    pub sha: &'a str,
    /// The request's number, and the branch it merges into. `None` where the read of the head did
    /// not say. A vouch is for one request into one base, and a merge goes into no base another
    /// chat's record holds ([`Pushes::base_held_from`]).
    pub request: Option<u64>,
    pub base_ref: Option<&'a str>,
}

/// **What the app's records say of a chat and the head it would merge** ([`merge_standing`]). Read
/// for a merge alone: a push reads [`owned_tip_for`] and [`name_hold`], and never sees
/// [`Self::RunningTask`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// The chat has a tip of its own on the branch, by its own push, the person's Allow or a task
    /// of its that has ended: what [`owned_tip_for`] answers.
    Own(OwnedTip),
    /// A task the chat gave, or with `[merge_lineage]` in force one further below it, running now,
    /// last pushed the branch purlis cut for it, and left it at this tip (lower-case; #9745; ADR
    /// 0128, amended 2026-12-25).
    RunningTask(String),
    /// Neither, and why, where the record says.
    Not(Option<NotOwned>),
}

/// **What the app's records say of one merge**, each record read once: how the chat stands to the
/// head, and what the vouches for it come to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtMerge {
    pub standing: Standing,
    pub vouched: super::requestvouch::Vouched,
    /// Who can vouch, where no *ready* counts.
    pub who_can: super::requestvouch::WhoCan,
    /// What the chat whose *not ready* stands is called, where one does and purlis knows it.
    pub not_ready_by: Option<String>,
    /// What holds the branch the request merges into from this chat, whatever protects it.
    pub base: Option<BaseHeld>,
    /// The chat below this one that pushed the head, where this chat did not ([`PushedBelow`]).
    pub below: Option<PushedBelow>,
}

/// **The head is the merging chat's to merge, and a chat below it pushed it** (#10668): a task that
/// runs, or one that has ended, whose head [`Standing::Own`] answers too. Such a merge does not ask
/// the forge to delete the head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushedBelow {
    /// What that chat is called, and `None` where purlis has no name for it.
    pub owner: Option<String>,
}

/// **Why the record holds a merge's base from the merging chat** (#10663).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseHeld {
    /// Another chat's push line, or its Allow, stands for it. `owner` is what that chat is called,
    /// and `None` one purlis has no name for.
    Anothers { owner: Option<String> },
    /// The record does not read, or a line that may be the branch's newest push does not.
    RecordUnread,
}

impl AtMerge {
    /// `standing`, where no vouch counts and nothing is known of who can give one. A running task's
    /// head is one a chat below pushed, whose name is not known.
    pub fn unvouched(standing: Standing) -> Self {
        Self {
            below: matches!(standing, Standing::RunningTask(_))
                .then_some(PushedBelow { owner: None }),
            standing,
            vouched: super::requestvouch::Vouched::Nobody,
            who_can: super::requestvouch::WhoCan::Others,
            not_ready_by: None,
            base: None,
        }
    }

    /// `standing`, where the *ready* of the chat of lasting id `chat` counts.
    pub fn vouched_by(standing: Standing, chat: &str) -> Self {
        Self {
            vouched: super::requestvouch::Vouched::Ready(chat.to_owned()),
            ..Self::unvouched(standing)
        }
    }
}

/// **How chat `chat` of the project `project_id` stands to the head `head` of a merge**, from one
/// read of the record of created branches and at most one load of the dispatch records (#10639).
/// `project_id` is `None` where it could not be read, and then no line is the chat's.
///
/// `link(owner)` says whether `owner`, another chat, is a task below `chat` on this branch
/// ([`crate::dispatchrecord::link_to`]). It is asked once, and only of the head owner
/// ([`Owner::is_head_owner`]) of the same project: a line the person's Allow wrote is never lineage.
pub fn merge_standing(
    config_root: &Path,
    project_id: Option<&str>,
    chat: &str,
    head: &HeadToMerge<'_>,
    link: &dyn Fn(&Owner) -> Link,
) -> Standing {
    merge_standing_in(&Pushes::read(config_root), project_id, chat, head, link)
}

/// [`merge_standing`], from the record as `pushes` read it.
pub fn merge_standing_in(
    pushes: &Pushes,
    project_id: Option<&str>,
    chat: &str,
    head: &HeadToMerge<'_>,
    link: &dyn Fn(&Owner) -> Link,
) -> Standing {
    let owner = match pushes.newest_owner(head.host, head.repo_id, head.branch) {
        Err(_) => return Standing::Not(Some(NotOwned::RecordUnread)),
        Ok(None) => return Standing::Not(Some(NotOwned::Nobody)),
        Ok(Some(owner)) => owner,
    };
    let mut why = Some(NotOwned::DoesNotCount);
    if project_id == Some(owner.project.as_str()) {
        if owner.chat == chat {
            return Standing::Own(owner.own_tip());
        }
        if owner.is_head_owner() {
            why = match link(&owner) {
                Link::Task(TaskOn::Ended) => return Standing::Own(owner.own_tip()),
                Link::Task(TaskOn::Running) => return Standing::RunningTask(owner.tip),
                Link::NotCut => Some(NotOwned::NotCut {
                    branch: head.branch.to_owned(),
                }),
                Link::AnotherPersona { name } => Some(NotOwned::AnotherPersona { owner: name }),
                Link::NotAbove { name } => Some(NotOwned::NotAbove { owner: name }),
                Link::MoreThanOneStep {
                    name,
                    the_key_alone,
                } => Some(NotOwned::MoreThanOneStep {
                    owner: name,
                    the_key_alone,
                }),
                Link::Denied => Some(NotOwned::LineageDenied),
                Link::Unread { name } => Some(NotOwned::DispatchUnread { owner: name }),
                Link::Unsaid => None,
            };
        }
    }
    Standing::Not(if owner.tip.eq_ignore_ascii_case(head.sha) {
        why
    } else {
        Some(NotOwned::MovedSince)
    })
}

/// The tip a chat may move a branch from, and whether it may move it only forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTip {
    /// Lower-case.
    pub tip: String,
    /// **The chat owns the branch by anything but a route push** ([`Via::Allow`], which a later
    /// push keeps, or a line with no `via`, which an Allow of #7415's time to #7552's is): the
    /// branch may have been made by someone else, and floor item 6 of ADR 0125's 2026-11-27
    /// amendment holds, so its new tip must descend from the forge's (#7841). Only a
    /// [`Via::Route`] line, a branch the chat made through the route, may be rewound. A branch held
    /// by a give moves only forward too, though purlis cut it ([`Self::given`]).
    pub fast_forward_only: bool,
    /// The chat holds the branch by a give, its own or that of the ended task it takes it up from.
    pub given: bool,
}

impl OwnedTip {
    /// **Whether the chat is no head owner of the branch**, which somebody else may have made: it
    /// holds it by the person's Allow, or by a line with no marker.
    pub fn only_allowed(&self) -> bool {
        self.fast_forward_only && !self.given
    }
}

/// [`tip_for`], from **one read of the file**, with whether the update must be a fast-forward
/// ([`OwnedTip::fast_forward_only`]): the last line for the branch says both, so a line written
/// between two reads can never pair one line's tip with another's marker.
pub fn owned_tip_for(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
    lineage: &dyn Fn(&str) -> bool,
) -> Option<OwnedTip> {
    let owner = owner_line(config_root, host, repo_id, branch)?;
    if owner.project != project_id {
        return None;
    }
    (owner.chat == chat || (owner.is_head_owner() && lineage(&owner.chat))).then(|| owner.own_tip())
}

/// The tip `chat` of the project `project_id` last put on `branch` of the repo with forge id
/// `repo_id` on `host`, **read from the file now**: `None` unless the last line for the branch is
/// this chat's push with a tip that reads. An update to the branch is allowed only from this id.
pub fn tip_of(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
    branch: &str,
) -> Option<String> {
    decided(config_root, project_id, chat, host, repo_id)
        .into_iter()
        .find(|(b, _)| b == branch)
        .and_then(|(_, tip)| tip)
}

/// The branches of the repo with forge id `repo_id` on `host` that `chat` of the project
/// `project_id` itself made or last pushed, and that have not been seen gone since.
pub fn created_by(
    config_root: &Path,
    project_id: &str,
    chat: &str,
    host: &str,
    repo_id: u64,
) -> Vec<String> {
    decided(config_root, project_id, chat, host, repo_id)
        .into_iter()
        .filter_map(|(branch, tip)| tip.map(|_| branch))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = "01J0000000000000000000000A";
    const OTHER_PROJECT: &str = "01J0000000000000000000000B";
    const REPO_ID: u64 = 7;

    fn made(branch: &str) -> CreatedBranch {
        CreatedBranch {
            host: "github.com".into(),
            repo: "o/r".into(),
            repo_id: Some(REPO_ID),
            branch: branch.into(),
            tip: "a".repeat(40),
            fast_forward_only: false,
        }
    }

    fn own(dir: &Path, project: &str, chat: &str) -> Vec<String> {
        created_by(dir, project, chat, "github.com", REPO_ID)
    }

    #[test]
    fn lineage_is_asked_only_of_a_route_push_line_never_the_persons_allow_or_an_unmarked_one() {
        let dir = tempfile::tempdir().unwrap();
        let yes = |_: &str| true;
        for (via, lets) in [
            (Some(Via::Route), true),
            (Some(Via::Allow), false),
            (None, false),
        ] {
            record_via(dir.path(), PROJECT, "child", &[made("cut")], via).unwrap();
            let tip = tip_for(
                dir.path(),
                PROJECT,
                "parent",
                "github.com",
                REPO_ID,
                "cut",
                &yes,
            );
            assert_eq!(tip.is_some(), lets, "{via:?}");
        }
    }

    #[test]
    fn a_merge_reads_the_record_once_and_nothing_is_the_chats_where_a_part_of_it_does_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let (at, elsewhere) = ("a".repeat(40), "b".repeat(40));
        let stands = |project: Option<&str>, chat: &str, sha: &str, link: Link| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: REPO_ID,
                branch: "cut",
                sha,
                request: None,
                base_ref: None,
            };
            let _ = reads::taken();
            let said = merge_standing(dir.path(), project, chat, &head, &|_| link.clone());
            assert_eq!(reads::taken(), 1);
            said
        };
        let not = |why| Standing::Not(Some(why));
        let mine = Some(PROJECT);
        let unsaid = || Link::Unsaid;
        assert_eq!(stands(mine, "child", &at, unsaid()), not(NotOwned::Nobody));

        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        let own = Standing::Own(OwnedTip {
            tip: at.clone(),
            fast_forward_only: false,
            given: false,
        });
        assert_eq!(stands(mine, "child", &at, unsaid()), own);
        let ended = || Link::Task(TaskOn::Ended);
        let running = || Link::Task(TaskOn::Running);
        assert_eq!(stands(mine, "parent", &at, ended()), own);
        assert_eq!(
            stands(mine, "parent", &at, running()),
            Standing::RunningTask(at.clone())
        );
        let name = || Some("the child".to_owned());
        for (link, why) in [
            (unsaid(), None),
            (
                Link::NotCut,
                Some(NotOwned::NotCut {
                    branch: "cut".to_owned(),
                }),
            ),
            (
                Link::NotAbove { name: name() },
                Some(NotOwned::NotAbove { owner: name() }),
            ),
            (
                Link::AnotherPersona { name: name() },
                Some(NotOwned::AnotherPersona { owner: name() }),
            ),
            (
                Link::MoreThanOneStep {
                    name: name(),
                    the_key_alone: true,
                },
                Some(NotOwned::MoreThanOneStep {
                    owner: name(),
                    the_key_alone: true,
                }),
            ),
            (Link::Denied, Some(NotOwned::LineageDenied)),
            (
                Link::Unread { name: name() },
                Some(NotOwned::DispatchUnread { owner: name() }),
            ),
        ] {
            assert_eq!(
                stands(mine, "parent", &at, link.clone()),
                Standing::Not(why)
            );
            assert_eq!(
                stands(mine, "parent", &elsewhere, link),
                not(NotOwned::MovedSince)
            );
        }
        // Another project's chat, and a project whose id does not read.
        for project in [Some(OTHER_PROJECT), None] {
            for (chat, link) in [
                ("child", unsaid()),
                ("parent", ended()),
                ("parent", running()),
            ] {
                assert_eq!(
                    stands(project, chat, &at, link),
                    not(NotOwned::DoesNotCount),
                    "{project:?} {chat}"
                );
            }
        }

        // The person's Allow is never lineage, whatever the task's records say.
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Allow),
        )
        .unwrap();
        for link in [ended(), running()] {
            assert_eq!(
                stands(mine, "parent", &at, link),
                not(NotOwned::DoesNotCount)
            );
        }

        // A record that is there and does not read makes nobody the owner, and says that.
        std::fs::write(file_in(dir.path()), [0xff, 0xfe]).unwrap();
        assert_eq!(
            stands(mine, "child", &at, unsaid()),
            not(NotOwned::RecordUnread)
        );
    }

    #[test]
    fn a_later_route_push_of_a_branch_the_person_allowed_stays_non_lineage() {
        let dir = tempfile::tempdir().unwrap();
        let yes = |_: &str| true;
        let lineage = || {
            tip_for(
                dir.path(),
                PROJECT,
                "parent",
                "github.com",
                REPO_ID,
                "cut",
                &yes,
            )
        };
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Allow),
        )
        .unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        assert_eq!(
            lineage(),
            None,
            "the Allow is not a route push, however often it moves"
        );
        let owner = owner_line(dir.path(), "github.com", REPO_ID, "cut").unwrap();
        assert_eq!(owner.via, Some(Via::Allow));
        // An unmarked line stays unmarked.
        record(dir.path(), PROJECT, "child", &[made("old")]).unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("old")],
            Some(Via::Route),
        )
        .unwrap();
        let owner = owner_line(dir.path(), "github.com", REPO_ID, "old").unwrap();
        assert_eq!(owner.via, None);
    }

    #[test]
    fn a_branch_a_chat_made_through_the_route_stays_a_route_line_and_a_new_owner_starts_one() {
        let dir = tempfile::tempdir().unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        let via = |branch: &str| {
            owner_line(dir.path(), "github.com", REPO_ID, branch)
                .unwrap()
                .via
        };
        assert_eq!(via("cut"), Some(Via::Route));
        // The person's Allow of a branch another chat owned does not make the new owner's later
        // route push a route line; a route push of another chat's branch (lineage) does.
        record_via(
            dir.path(),
            PROJECT,
            "other",
            &[made("cut")],
            Some(Via::Allow),
        )
        .unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "other",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        assert_eq!(via("cut"), Some(Via::Allow));
        record_via(
            dir.path(),
            PROJECT,
            "third",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        assert_eq!(via("cut"), Some(Via::Route));
    }

    #[test]
    fn lineage_is_not_asked_for_a_chat_of_another_project() {
        let dir = tempfile::tempdir().unwrap();
        record_via(
            dir.path(),
            OTHER_PROJECT,
            "child",
            &[made("cut")],
            Some(Via::Route),
        )
        .unwrap();
        let asked = std::cell::Cell::new(false);
        let spy = |_: &str| {
            asked.set(true);
            true
        };
        let tip = tip_for(
            dir.path(),
            PROJECT,
            "parent",
            "github.com",
            REPO_ID,
            "cut",
            &spy,
        );
        assert_eq!(tip, None);
        assert!(!asked.get(), "another project's chat is never asked about");
    }

    #[test]
    fn a_line_without_via_still_reads_and_a_marked_one_reads_back_its_marker() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "a", &[made("old")]).unwrap();
        record_via(dir.path(), PROJECT, "a", &[made("new")], Some(Via::Allow)).unwrap();
        let via =
            |branch: &str| owner_line(dir.path(), "github.com", REPO_ID, branch).map(|o| o.via);
        assert_eq!(via("old"), Some(None));
        assert_eq!(via("new"), Some(Some(Via::Allow)));
        let text = std::fs::read_to_string(file_in(dir.path())).unwrap();
        assert!(text.lines().next().unwrap().find("via").is_none(), "{text}");
        assert!(text.contains(r#""via":"allow""#), "{text}");
    }

    #[test]
    fn a_branch_is_the_creating_chats_own_and_no_other_chats() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["work"]);
        assert!(own(dir.path(), PROJECT, "chat-b").is_empty());
    }

    #[test]
    fn another_projects_chat_with_the_same_id_owns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        record(dir.path(), OTHER_PROJECT, "chat-a", &[made("theirs")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["work"]);
        assert_eq!(own(dir.path(), OTHER_PROJECT, "chat-a"), ["theirs"]);
    }

    #[test]
    fn a_repo_made_again_at_the_same_path_owns_nothing() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        // The same host and path, another forge id: a repo deleted and created again.
        assert!(created_by(dir.path(), PROJECT, "chat-a", "github.com", REPO_ID + 1).is_empty());
    }

    #[test]
    fn a_branch_is_own_only_in_the_repo_and_host_it_was_made_in() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        assert!(created_by(dir.path(), PROJECT, "chat-a", "gitlab.com", REPO_ID).is_empty());
        assert!(created_by(dir.path(), PROJECT, "chat-a", "github.com", 8).is_empty());
    }

    #[test]
    fn a_branch_seen_gone_is_nobodys_until_made_again() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work"), made("keep")]).unwrap();
        forget(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["keep"]);
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["work", "keep"]);
    }

    /// Every way [`forget`] could end a record that is not the caller's (#7848).
    #[test]
    fn forget_ends_no_record_but_the_named_projects_named_chats() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        // The same chat id in another project, another chat, and no chat or project at all.
        for (project, chat) in [
            (OTHER_PROJECT, "chat-a"),
            (PROJECT, "chat-b"),
            (PROJECT, ""),
            ("", "chat-a"),
        ] {
            forget(dir.path(), project, chat, &[made("work")]).unwrap();
            assert_eq!(
                own(dir.path(), PROJECT, "chat-a"),
                ["work"],
                "{project:?} {chat:?}"
            );
        }
    }

    #[test]
    fn forget_with_no_chat_or_project_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        forget(dir.path(), PROJECT, "", &[made("work")]).unwrap();
        forget(dir.path(), "", "chat-a", &[made("work")]).unwrap();
        assert!(!file_in(dir.path()).exists());
    }

    /// Q-M10 and R-126: a line purlis can't read may be a branch's newest push, so no older line
    /// is taken for it. A push recorded after the damage is the newest again.
    #[test]
    fn a_merge_is_no_chats_while_the_newest_line_of_its_branch_may_be_one_that_does_not_read() {
        let stands = |dir: &Path| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: REPO_ID,
                branch: "cut",
                sha: &"a".repeat(40),
                request: Some(7),
                base_ref: Some("main"),
            };
            matches!(
                merge_standing(dir, Some(PROJECT), "a", &head, &|_| Link::Unsaid),
                Standing::Own(_)
            )
        };
        let push = |dir: &Path, branch: &str| {
            record_via(dir, PROJECT, "a", &[made(branch)], Some(Via::Route)).unwrap();
        };
        let host_reported = format!(
            r#"{{"project_id":"{PROJECT}","chat":"b","host":"github.com","repo":"o/r","repo_id":7,"branch":"cut","tip":"{}","via":"host"}}"#,
            "a".repeat(40)
        );
        let no_repo_id = format!(
            r#"{{"project_id":"{PROJECT}","chat":"b","host":"github.com","repo":"o/r","branch":"cut","tip":"{}"}}"#,
            "a".repeat(40)
        );
        for (what, line) in [
            ("a line cut short", r#"{"project_id":"01J00000"#),
            ("not JSON", "not json"),
            ("a push reported by a native host", &host_reported),
            ("a line with no repo id", &no_repo_id),
        ] {
            let dir = tempfile::tempdir().unwrap();
            push(dir.path(), "cut");
            assert!(stands(dir.path()), "{what}: as it was");
            let mut file = OpenOptions::new()
                .append(true)
                .open(file_in(dir.path()))
                .unwrap();
            writeln!(file, "{line}").unwrap();
            assert!(!stands(dir.path()), "{what}");
            push(dir.path(), "other");
            assert!(!stands(dir.path()), "{what}, then another branch's push");
            push(dir.path(), "cut");
            assert!(stands(dir.path()), "{what}, then its own next push");
        }
    }

    #[test]
    fn a_name_is_held_by_another_while_another_chats_record_of_it_stands() {
        let dir = tempfile::tempdir().unwrap();
        let held = |project: &str, chat: &str, lineage: bool| match name_hold(
            dir.path(),
            project,
            chat,
            "github.com",
            REPO_ID,
            "work",
            &|_| lineage,
        ) {
            None => false,
            Some(NameHold::AnothersRecord) => true,
            Some(other) => panic!("the record reads: {other:?}"),
        };
        assert!(!held(PROJECT, "chat-b", false), "no record");
        record_via(
            dir.path(),
            PROJECT,
            "chat-a",
            &[made("work")],
            Some(Via::Route),
        )
        .unwrap();
        assert!(!held(PROJECT, "chat-a", false), "its own");
        assert!(held(PROJECT, "chat-b", false), "another chat's");
        assert!(held(OTHER_PROJECT, "chat-a", false), "another project's");
        assert!(
            !held(PROJECT, "parent", true),
            "an ended task's, by lineage"
        );
        forget(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        assert!(!held(PROJECT, "chat-b", false), "ended by its own chat");
    }

    #[test]
    fn a_record_that_does_not_read_holds_every_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(file_in(dir.path())).unwrap();
        let why = name_hold(
            dir.path(),
            PROJECT,
            "chat-a",
            "github.com",
            REPO_ID,
            "work",
            &|_| false,
        );
        assert_eq!(why, Some(NameHold::RecordUnread));
    }

    #[test]
    fn a_branch_made_again_by_another_chat_is_theirs_and_not_the_first_chats() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("work")]).unwrap();
        record(dir.path(), PROJECT, "chat-b", &[made("work")]).unwrap();
        assert!(own(dir.path(), PROJECT, "chat-a").is_empty());
        assert_eq!(own(dir.path(), PROJECT, "chat-b"), ["work"]);
    }

    #[test]
    fn an_old_line_with_no_project_id_or_repo_id_is_owned_by_nobody() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::machine::dir(dir.path())).unwrap();
        std::fs::write(
            file_in(dir.path()),
            concat!(
                "{\"project\":\"/work/p\",\"chat\":\"chat-a\",\"host\":\"github.com\",",
                "\"repo\":\"o/r\",\"branch\":\"old\"}\n",
                "{\"project_id\":\"01J0000000000000000000000A\",\"chat\":\"chat-a\",",
                "\"host\":\"github.com\",\"repo\":\"o/r\",\"branch\":\"no-repo-id\"}\n",
            ),
        )
        .unwrap();
        assert!(own(dir.path(), PROJECT, "chat-a").is_empty());
        assert!(own(dir.path(), "", "chat-a").is_empty());
        // A new line beside them still reads.
        record(dir.path(), PROJECT, "chat-a", &[made("new")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["new"]);
    }

    #[test]
    fn a_branch_with_no_known_repo_id_is_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        let mut unknown = made("work");
        unknown.repo_id = None;
        record(dir.path(), PROJECT, "chat-a", &[unknown]).unwrap();
        assert!(!file_in(dir.path()).exists());
    }

    #[test]
    fn a_line_that_does_not_read_grants_nothing_and_loses_no_other() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("one")]).unwrap();
        let mut f = OpenOptions::new()
            .append(true)
            .open(file_in(dir.path()))
            .unwrap();
        f.write_all(b"not json\n").unwrap();
        record(dir.path(), PROJECT, "chat-a", &[made("two")]).unwrap();
        assert_eq!(own(dir.path(), PROJECT, "chat-a"), ["one", "two"]);
    }

    fn owned(dir: &Path, chat: &str, branch: &str) -> Option<OwnedTip> {
        owned_tip_for(dir, PROJECT, chat, "github.com", REPO_ID, branch, &|_| {
            false
        })
    }

    #[test]
    fn a_push_checked_as_only_adding_is_recorded_allow_whatever_line_is_written_before_its_confirm()
    {
        let dir = tempfile::tempdir().unwrap();
        record_via(
            dir.path(),
            PROJECT,
            "a",
            &[made("theirs")],
            Some(Via::Allow),
        )
        .unwrap();
        // The check reads the chat's Allow: the push may only add to the branch.
        let checked = owned(dir.path(), "a", "theirs").expect("a's by the Allow");
        assert!(checked.fast_forward_only);
        // Between the check and the forge's confirm, the person lets another chat push it.
        record_via(
            dir.path(),
            PROJECT,
            "b",
            &[made("theirs")],
            Some(Via::Allow),
        )
        .unwrap();
        let mut pushed = made("theirs");
        pushed.tip = "b".repeat(40);
        pushed.fast_forward_only = checked.fast_forward_only;
        record_via(dir.path(), PROJECT, "a", &[pushed], Some(Via::Route)).unwrap();

        let owner = owner_line(dir.path(), "github.com", REPO_ID, "theirs").unwrap();
        assert_eq!(
            owner.via,
            Some(Via::Allow),
            "the marker the check read is kept"
        );
        assert!(owned(dir.path(), "a", "theirs").unwrap().fast_forward_only);
    }

    #[test]
    fn a_branch_held_by_a_line_with_no_via_moves_only_forward_and_a_route_line_does_not() {
        let dir = tempfile::tempdir().unwrap();
        // A line written before `via` was a key (an Allow of #7415's time reads the same).
        record(dir.path(), PROJECT, "a", &[made("old")]).unwrap();
        record_via(dir.path(), PROJECT, "a", &[made("cut")], Some(Via::Route)).unwrap();

        assert!(owned(dir.path(), "a", "old").unwrap().fast_forward_only);
        assert!(!owned(dir.path(), "a", "cut").unwrap().fast_forward_only);
    }

    #[test]
    fn the_last_owner_is_who_pushed_last_with_the_tip_it_left() {
        let dir = tempfile::tempdir().unwrap();
        assert!(owner_of(dir.path(), "github.com", REPO_ID, "work").is_none());
        record(dir.path(), PROJECT, "task", &[made("work")]).unwrap();
        let mut moved = made("work");
        moved.tip = "b".repeat(40);
        record(dir.path(), PROJECT, "asker", &[moved]).unwrap();
        assert_eq!(
            owner_of(dir.path(), "github.com", REPO_ID, "work"),
            Some((PROJECT.to_owned(), "asker".to_owned(), "b".repeat(40)))
        );
        // The task's route saw it gone: the asker's record stands; the asker's ends it.
        forget(dir.path(), PROJECT, "task", &[made("work")]).unwrap();
        assert!(owner_of(dir.path(), "github.com", REPO_ID, "work").is_some());
        forget(dir.path(), PROJECT, "asker", &[made("work")]).unwrap();
        assert!(owner_of(dir.path(), "github.com", REPO_ID, "work").is_none());
    }

    #[test]
    fn a_dispatcher_takes_up_its_tasks_branch_and_the_task_then_loses_it() {
        let dir = tempfile::tempdir().unwrap();
        let tip = |chat: &str, project: &str, repo_id: u64| {
            tip_for(
                dir.path(),
                project,
                chat,
                "github.com",
                repo_id,
                "work",
                &|owner| owner == "task" && chat == "asker",
            )
        };
        record_via(
            dir.path(),
            PROJECT,
            "task",
            &[made("work")],
            Some(Via::Route),
        )
        .unwrap();
        // The task is the owner; its dispatcher may move the branch from the recorded tip.
        assert_eq!(tip("task", PROJECT, REPO_ID), Some("a".repeat(40)));
        assert_eq!(tip("asker", PROJECT, REPO_ID), Some("a".repeat(40)));
        // Not another chat, another project's chat of the same id, or another repo.
        assert_eq!(tip("other", PROJECT, REPO_ID), None);
        assert_eq!(tip("asker", OTHER_PROJECT, REPO_ID), None);
        assert_eq!(tip("asker", PROJECT, REPO_ID + 1), None);
        // The dispatcher's confirmed push is recorded under it: now the task cannot move it.
        let mut moved = made("work");
        moved.tip = "c".repeat(40);
        record(dir.path(), PROJECT, "asker", &[moved]).unwrap();
        assert_eq!(tip("asker", PROJECT, REPO_ID), Some("c".repeat(40)));
        assert_eq!(tip("task", PROJECT, REPO_ID), None);
    }

    #[test]
    fn a_branch_nobody_dispatched_from_is_not_taken_up() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "task", &[made("work")]).unwrap();
        let never = |_: &str| false;
        assert_eq!(
            tip_for(
                dir.path(),
                PROJECT,
                "asker",
                "github.com",
                REPO_ID,
                "work",
                &never
            ),
            None
        );
    }

    fn ended(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// One sweep with `who` ended and the forge answering `answer` for every branch.
    fn sweep(dir: &Path, who: &[&str], answer: Result<bool, String>) -> Vec<String> {
        free_ended(dir, PROJECT, &|| ended(who), &|_| answer.clone(), 0, 100)
            .unwrap()
            .freed
            .into_iter()
            .map(|c| c.branch)
            .collect()
    }

    #[test]
    fn an_ended_chats_branch_the_forge_no_longer_lists_is_freed() {
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "a", &[made("wip")], Some(Via::Route)).unwrap();
        record_via(dir.path(), PROJECT, "a", &[made("held")], Some(Via::Allow)).unwrap();
        assert_eq!(sweep(dir.path(), &["a"], Ok(false)), ["wip", "held"]);
        assert!(own(dir.path(), PROJECT, "a").is_empty());
    }

    #[test]
    fn a_live_chats_branch_stays_held_and_the_forge_is_not_asked_of_it() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "live", &[made("wip")]).unwrap();
        let asked = std::cell::Cell::new(0);
        let freed = free_ended(
            dir.path(),
            PROJECT,
            &|| ended(&["another"]),
            &|_| {
                asked.set(asked.get() + 1);
                Ok(false)
            },
            0,
            100,
        )
        .unwrap();
        assert!(freed.freed.is_empty());
        assert_eq!(asked.get(), 0);
        assert_eq!(own(dir.path(), PROJECT, "live"), ["wip"]);
    }

    #[test]
    fn a_forge_that_does_not_answer_or_still_lists_the_branch_frees_nothing() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "a", &[made("wip")]).unwrap();
        assert!(sweep(dir.path(), &["a"], Err("502".into())).is_empty());
        assert!(sweep(dir.path(), &["a"], Ok(true)).is_empty());
        assert_eq!(own(dir.path(), PROJECT, "a"), ["wip"]);
    }

    #[test]
    fn another_projects_record_is_neither_asked_about_nor_freed() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), OTHER_PROJECT, "a", &[made("wip")]).unwrap();
        assert!(sweep(dir.path(), &["a"], Ok(false)).is_empty());
        assert_eq!(own(dir.path(), OTHER_PROJECT, "a"), ["wip"]);
    }

    #[test]
    fn a_chat_open_again_by_the_time_the_forge_answers_keeps_its_name() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "a", &[made("wip")]).unwrap();
        let reopened = std::cell::Cell::new(false);
        let freed = free_ended(
            dir.path(),
            PROJECT,
            &|| {
                if reopened.get() {
                    ended(&[])
                } else {
                    ended(&["a"])
                }
            },
            &|_| {
                reopened.set(true);
                Ok(false)
            },
            0,
            100,
        )
        .unwrap();
        assert!(freed.freed.is_empty());
        assert_eq!(own(dir.path(), PROJECT, "a"), ["wip"]);
    }

    #[test]
    fn a_record_moved_while_the_forge_was_asked_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        record(dir.path(), PROJECT, "a", &[made("wip")]).unwrap();
        let freed = free_ended(
            dir.path(),
            PROJECT,
            &|| ended(&["a"]),
            &|_| {
                let mut moved = made("wip");
                moved.tip = "b".repeat(40);
                record(dir.path(), PROJECT, "a", &[moved]).unwrap();
                Ok(false)
            },
            0,
            100,
        )
        .unwrap();
        assert!(freed.freed.is_empty());
        assert_eq!(own(dir.path(), PROJECT, "a"), ["wip"]);
    }

    /// One sweep of chat `a`'s records from `from`: the branches asked about, and what it did.
    fn asking(
        dir: &Path,
        from: usize,
        most: usize,
        answer: &dyn Fn(&str) -> Result<bool, String>,
    ) -> (Vec<String>, Swept) {
        let asked = std::cell::RefCell::new(Vec::new());
        let swept = free_ended(
            dir,
            PROJECT,
            &|| ended(&["a"]),
            &|c| {
                asked.borrow_mut().push(c.branch.clone());
                answer(&c.branch)
            },
            from,
            most,
        )
        .unwrap();
        (asked.into_inner(), swept)
    }

    fn three_of_a(dir: &Path) {
        record(
            dir,
            PROJECT,
            "a",
            &[made("one"), made("two"), made("three")],
        )
        .unwrap();
    }

    #[test]
    fn a_sweep_asks_no_more_than_its_most_and_the_next_one_starts_where_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        three_of_a(dir.path());
        let (first, swept) = asking(dir.path(), 0, 2, &|_| Ok(true));
        let (then, _) = asking(dir.path(), swept.next, 2, &|_| Ok(true));
        assert_eq!(first, ["one", "two"]);
        assert_eq!(then, ["three", "one"]);
    }

    #[test]
    fn the_first_branch_the_forge_does_not_answer_for_stops_the_sweep_and_the_next_goes_on_past_it()
    {
        let dir = tempfile::tempdir().unwrap();
        three_of_a(dir.path());
        let limited = |branch: &str| match branch {
            "two" => Err("429 Too Many Requests".to_owned()),
            _ => Ok(false),
        };
        let (first, swept) = asking(dir.path(), 0, 100, &limited);
        assert_eq!(first, ["one", "two"]);
        assert_eq!(swept.unanswered.as_deref(), Some("429 Too Many Requests"));
        // `one` is gone from the list, and the next sweep starts after `two` all the same.
        let (then, _) = asking(dir.path(), swept.next, 1, &|_| Ok(true));
        assert_eq!(then, ["three"]);
    }

    /// Who a vouch is refused to (#10645): every chat that ever pushed the branch, whoever owns
    /// it now and whatever ended its record.
    #[test]
    fn every_chat_that_ever_pushed_a_branch_is_one_of_its_pushers() {
        let dir = tempfile::tempdir().unwrap();
        let of = |branch: &str| {
            Pushes::read(dir.path())
                .pushers("github.com", 7, branch)
                .unwrap()
        };
        assert_eq!(of("one"), Pushers::default(), "no record");
        let made = |branch: &str| CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: branch.into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        };
        let route = Some(Via::Route);
        record_via(dir.path(), PROJECT, "chat-a", &[made("one")], route).unwrap();
        forget(dir.path(), PROJECT, "chat-a", &[made("one")]).unwrap();
        assert_eq!(of("one").owner, None);
        assert!(of("one").has("chat-a"));
        let both = [made("one"), made("two")];
        record_via(dir.path(), PROJECT, "chat-b", &both, route).unwrap();
        record(dir.path(), "another-project", "chat-c", &[made("two")]).unwrap();

        let one = of("one");
        assert_eq!(one.owner.as_ref().map(|o| o.chat.as_str()), Some("chat-b"));
        assert_eq!(one.owner, owner_line(dir.path(), "github.com", 7, "one"));
        assert!(one.has("chat-a") && one.has("chat-b") && !one.has("chat-c"));
        assert!(of("two").has("chat-c") && !of("two").has("chat-a"));
        for (host, id) in [("gitlab.com", 7), ("github.com", 8)] {
            assert_eq!(
                Pushes::read(dir.path()).pushers(host, id, "one"),
                Ok(Pushers::default())
            );
        }
    }

    #[test]
    fn a_line_that_does_not_parse_leaves_a_branchs_pushers_unread() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_in(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{}\n").unwrap();
        let unread = |line| {
            Err(PushersUnread {
                path: path.clone(),
                line,
            })
        };
        assert_eq!(
            Pushes::read(dir.path()).pushers("github.com", 7, "one"),
            unread(Some(1))
        );
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(
            Pushes::read(dir.path()).pushers("github.com", 7, "one"),
            unread(None)
        );
    }

    #[test]
    fn no_file_is_no_branch() {
        let dir = tempfile::tempdir().unwrap();
        assert!(own(dir.path(), PROJECT, "chat-a").is_empty());
    }

    const ROUTE: Option<Via> = Some(Via::Route);

    fn by_giver() -> Given {
        Given {
            by: "giver".into(),
            from: "old-owner".into(),
        }
    }

    /// The old owner's route push of `cut`, then the giver's give of it to the receiver.
    fn a_given_branch(dir: &Path) {
        record_via(dir, PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        record_give(dir, PROJECT, "receiver", &by_giver(), &made("cut")).unwrap();
    }

    fn last_line(dir: &Path) -> String {
        let text = std::fs::read_to_string(file_in(dir)).unwrap();
        text.lines().last().unwrap().to_owned()
    }

    fn append_text(dir: &Path, text: &str) {
        let mut file = OpenOptions::new().append(true).open(file_in(dir)).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn cut_owner(dir: &Path) -> Option<Owner> {
        owner_line(dir, "github.com", REPO_ID, "cut")
    }

    #[test]
    fn a_give_makes_its_receiver_the_head_owner_and_neither_the_giver_nor_the_old_owner() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        let mut line: serde_json::Value = serde_json::from_str(&last_line(dir.path())).unwrap();
        let at = line.as_object_mut().unwrap().remove("at").unwrap();
        at.as_str().unwrap().parse::<jiff::Timestamp>().unwrap();
        assert_eq!(
            line,
            serde_json::json!({
                "project_id": PROJECT,
                "chat": "receiver",
                "host": "github.com",
                "repo": "o/r",
                "repo_id": 7,
                "branch": "cut",
                "tip": "a".repeat(40),
                "given": {"by": "giver", "from": "old-owner"},
            })
        );
        assert_eq!(
            cut_owner(dir.path()),
            Some(Owner {
                project: PROJECT.into(),
                chat: "receiver".into(),
                tip: "a".repeat(40),
                via: None,
                given: Some(SinceGive {
                    by: "giver".into(),
                    from: "old-owner".into(),
                    to: "receiver".into(),
                }),
            })
        );
        for (chat, tip) in [
            (
                "receiver",
                Some(OwnedTip {
                    tip: "a".repeat(40),
                    fast_forward_only: true,
                    given: true,
                }),
            ),
            ("giver", None),
            ("old-owner", None),
        ] {
            assert_eq!(owned(dir.path(), chat, "cut"), tip, "{chat}");
            assert_eq!(own(dir.path(), PROJECT, chat).len(), tip.iter().len());
        }
        // A push of its own makes the receiver no route owner: it still only adds.
        record_via(dir.path(), PROJECT, "receiver", &[made("cut")], ROUTE).unwrap();
        assert!(
            owned(dir.path(), "receiver", "cut")
                .unwrap()
                .fast_forward_only
        );
    }

    #[test]
    fn a_push_line_names_no_give() {
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "a", &[made("cut")], ROUTE).unwrap();
        assert!(!last_line(dir.path()).contains("given"));
        assert_eq!(cut_owner(dir.path()).unwrap().given(), None);
    }

    /// **The record's line as the last build before `given` reads it**, copied from
    /// 83e49429b6 and never to be changed: a build that old may read a newer build's file.
    mod before_given {
        use serde::Deserialize;

        #[derive(Deserialize)]
        pub struct Line {
            #[serde(default)]
            pub project_id: Option<String>,
            #[serde(default)]
            pub chat: String,
            pub host: String,
            pub repo: String,
            #[serde(default)]
            pub repo_id: Option<u64>,
            pub branch: String,
            #[serde(default)]
            pub tip: String,
            #[serde(default)]
            pub gone: bool,
            #[serde(default)]
            pub via: Option<Via>,
        }

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Via {
            Route,
            Allow,
        }
    }

    #[test]
    fn a_build_from_before_gives_reads_one_as_the_receivers_with_no_via() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        let text = std::fs::read_to_string(file_in(dir.path())).unwrap();
        // That build skips a line it can't read, which would leave the old owner standing.
        let lines: Vec<before_given::Line> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0].via, Some(before_given::Via::Route));
        let give = lines.last().unwrap();
        assert_eq!(give.project_id.as_deref(), Some(PROJECT));
        assert_eq!(give.chat, "receiver");
        assert_eq!(
            (give.host.as_str(), give.repo.as_str(), give.repo_id),
            ("github.com", "o/r", Some(REPO_ID))
        );
        assert_eq!((give.branch.as_str(), &give.tip), ("cut", &"a".repeat(40)));
        // With no `via` that build lets the owner only add, and asks no lineage of the line.
        assert_eq!(give.via, None);
        assert!(!give.gone);
    }

    /// Holds that `cut` is no chat's to push or merge, and that its name is held.
    fn no_chats(dir: &Path, what: &str) {
        no_chats_branch(dir, "cut", what);
    }

    /// [`no_chats`], of `branch`.
    fn no_chats_branch(dir: &Path, branch: &str, what: &str) {
        let yes = |_: &str| true;
        assert_eq!(
            owner_line(dir, "github.com", REPO_ID, branch),
            None,
            "{what}"
        );
        for chat in ["receiver", "giver", "old-owner"] {
            let tip = owned_tip_for(dir, PROJECT, chat, "github.com", REPO_ID, branch, &yes);
            assert_eq!(tip, None, "{what}: {chat}");
            let own = own(dir, PROJECT, chat);
            assert!(!own.contains(&branch.to_owned()), "{what}: {chat}");
            let head = HeadToMerge {
                host: "github.com",
                repo_id: REPO_ID,
                branch,
                sha: &"a".repeat(40),
                request: None,
                base_ref: None,
            };
            let ended = |_: &Owner| Link::Task(TaskOn::Ended);
            assert_eq!(
                merge_standing(dir, Some(PROJECT), chat, &head, &ended),
                Standing::Not(Some(NotOwned::RecordUnread)),
                "{what}: {chat}"
            );
            assert_eq!(
                name_hold(dir, PROJECT, chat, "github.com", REPO_ID, branch, &yes),
                Some(NameHold::RecordUnread),
                "{what}: {chat}"
            );
        }
        assert!(owner_read(dir, "github.com", REPO_ID, branch).is_err());
        assert!(
            Pushes::read(dir)
                .pushers("github.com", REPO_ID, branch)
                .is_err()
        );
        // Last: the sweep ends the records of the other branches it finds gone.
        let freed = sweep(dir, &["old-owner", "receiver"], Ok(false));
        assert!(!freed.contains(&branch.to_owned()), "{what}");
    }

    #[test]
    fn a_damaged_give_leaves_the_branch_no_chats_and_never_the_old_owners() {
        let give = |key: &str, value: serde_json::Value| {
            let mut line = serde_json::json!({
                "project_id": PROJECT, "chat": "receiver", "host": "github.com", "repo": "o/r",
                "repo_id": 7, "branch": "cut", "tip": "a".repeat(40),
                "given": {"by": "giver", "from": "old-owner"},
            });
            line[key] = value;
            line.to_string()
        };
        let null = || serde_json::Value::Null;
        for line in [
            give("given", null()),
            give("given", serde_json::json!(true)),
            give("given", serde_json::json!({"by": "giver"})),
            give("given", serde_json::json!({"by": "", "from": "old-owner"})),
            give("given", serde_json::json!({"by": "giver", "from": ""})),
            give(
                "given",
                serde_json::json!({"by": "giver", "from": "old-owner", "until": "later"}),
            ),
            give("chat", "".into()),
            give("chat", null()),
            give("project_id", null()),
            give("tip", "a1b2".into()),
            give("repo_id", null()),
            give("repo_id", "7".into()),
            give("branch", null()),
            give("via", "lent".into()),
            give("gone", true.into()),
        ] {
            let dir = tempfile::tempdir().unwrap();
            record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
            append_text(dir.path(), &format!("{line}\n"));
            no_chats(dir.path(), &line);
            // The person's Allow, a line of its own, makes an owner again.
            let allow = Some(Via::Allow);
            record_via(dir.path(), PROJECT, "receiver", &[made("cut")], allow).unwrap();
            assert_eq!(cut_owner(dir.path()).unwrap().chat, "receiver", "{line}");
        }
    }

    #[test]
    fn a_give_torn_anywhere_past_its_first_key_leaves_the_branch_no_chats() {
        let whole = tempfile::tempdir().unwrap();
        a_given_branch(whole.path());
        let give = last_line(whole.path());
        let key = r#"{"given":"#;
        assert!(give.starts_with(key), "{give}");
        for at in key.len()..give.len() {
            let dir = tempfile::tempdir().unwrap();
            record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
            append_text(dir.path(), &format!("{}\n", &give[..at]));
            no_chats(dir.path(), &give[..at]);
        }
    }

    /// Holds that `branch` is `chat`'s own, to push and to merge.
    fn is_the_chats(dir: &Path, branch: &str, chat: &str) {
        assert!(owned(dir, chat, branch).is_some(), "{branch}");
        let head = HeadToMerge {
            host: "github.com",
            repo_id: REPO_ID,
            branch,
            sha: &"a".repeat(40),
            request: None,
            base_ref: None,
        };
        assert!(matches!(
            merge_standing(dir, Some(PROJECT), chat, &head, &|_| Link::Unsaid),
            Standing::Own(_)
        ));
    }

    #[test]
    fn a_give_that_does_not_say_its_branch_leaves_every_branch_before_it_no_chats_and_none_after() {
        let whole = tempfile::tempdir().unwrap();
        a_given_branch(whole.path());
        let give = last_line(whole.path());
        let no_repo = give.replace(r#""repo_id":7"#, r#""repo_id":null"#);
        assert_ne!(no_repo, give);
        for line in [&give[..give.len() / 2], no_repo.as_str()] {
            let dir = tempfile::tempdir().unwrap();
            let before = [made("cut"), made("second")];
            record_via(dir.path(), PROJECT, "old-owner", &before, ROUTE).unwrap();
            append_text(dir.path(), &format!("{line}\n"));
            record_via(dir.path(), PROJECT, "old-owner", &[made("after")], ROUTE).unwrap();
            is_the_chats(dir.path(), "after", "old-owner");
            no_chats(dir.path(), line);
            no_chats_branch(dir.path(), "second", line);
        }
    }

    #[test]
    fn a_whole_give_of_one_branch_leaves_the_others_alone() {
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "old-owner", &[made("second")], ROUTE).unwrap();
        a_given_branch(dir.path());
        is_the_chats(dir.path(), "second", "old-owner");
        is_the_chats(dir.path(), "cut", "receiver");
        let pushers = Pushes::read(dir.path()).pushers("github.com", REPO_ID, "second");
        assert!(!pushers.unwrap().has("receiver"));
    }

    /// R-019: whoever pushed a base last, or was given it, holds it from every other chat.
    #[test]
    fn a_base_is_held_from_every_chat_but_the_one_whose_line_stands_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let held = |chat: &str, base: Option<&str>| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: REPO_ID,
                branch: "head",
                sha: &"a".repeat(40),
                request: Some(7),
                base_ref: base,
            };
            let name_of = |id: &str| Some(format!("the {id}"));
            Pushes::read(dir.path()).base_held_from(Some(PROJECT), chat, &head, &name_of)
        };
        let anothers = |name: Option<&str>| {
            Some(BaseHeld::Anothers {
                owner: name.map(str::to_owned),
            })
        };
        assert_eq!(held("reader", Some("cut")), None, "no record at all");
        a_given_branch(dir.path());
        assert_eq!(held("receiver", Some("cut")), None, "its own, by a give");
        assert_eq!(
            held("old-owner", Some("cut")),
            anothers(Some("the receiver"))
        );
        assert_eq!(held("reader", Some("main")), None, "nobody's");
        assert_eq!(held("reader", None), None, "no base said");
        forget(dir.path(), PROJECT, "receiver", &[made("cut")]).unwrap();
        assert_eq!(held("reader", Some("cut")), None, "gone from the forge");
        record_via(dir.path(), OTHER_PROJECT, "reader", &[made("cut")], ROUTE).unwrap();
        assert_eq!(
            held("reader", Some("cut")),
            anothers(None),
            "another project's"
        );
        append_text(dir.path(), "not json\n");
        assert_eq!(held("reader", Some("cut")), Some(BaseHeld::RecordUnread));
    }

    #[test]
    fn a_torn_give_glued_to_the_next_line_leaves_the_branch_no_chats() {
        let whole = tempfile::tempdir().unwrap();
        a_given_branch(whole.path());
        let give = last_line(whole.path());
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        let push = last_line(dir.path());
        append_text(dir.path(), &format!("{}{push}\n", &give[..give.len() / 2]));
        no_chats(
            dir.path(),
            "a torn give and the old owner's push on one line",
        );
    }

    #[test]
    fn a_line_appended_after_a_torn_one_starts_a_line_of_its_own() {
        let whole = tempfile::tempdir().unwrap();
        a_given_branch(whole.path());
        let give = last_line(whole.path());
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        append_text(dir.path(), &give[..give.len() / 2]);
        let next = [made("next"), made("last")];
        record_via(dir.path(), PROJECT, "old-owner", &next, ROUTE).unwrap();
        for branch in ["next", "last"] {
            is_the_chats(dir.path(), branch, "old-owner");
        }
        let text = std::fs::read_to_string(file_in(dir.path())).unwrap();
        assert_eq!(text.lines().count(), 4, "{text}");
        no_chats(dir.path(), "a torn give with no end of line");
    }

    #[test]
    fn a_line_that_names_a_give_and_a_route_push_is_a_give() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        let line = last_line(dir.path()).replacen('{', r#"{"via":"route","#, 1);
        append_text(dir.path(), &format!("{line}\n"));
        let owner = cut_owner(dir.path()).unwrap();
        assert_eq!((owner.via, owner.given()), (None, Some(by_giver())));
    }

    /// `cut` at the commit of forty `at`s.
    fn cut_at(at: &str) -> CreatedBranch {
        CreatedBranch {
            tip: at.repeat(40),
            ..made("cut")
        }
    }

    /// The tip `chat` may move `cut` from, where the receiver is its ended task.
    fn takes_up(dir: &Path, chat: &str) -> Option<OwnedTip> {
        let ended = |owner: &str| owner == "receiver" && chat == "asker";
        owned_tip_for(dir, PROJECT, chat, "github.com", REPO_ID, "cut", &ended)
    }

    /// How `chat` stands to a merge of `cut` at the commit of forty `at`s, where its link to
    /// whoever owns it is `link`.
    fn stands(dir: &Path, chat: &str, at: &str, link: &Link) -> Standing {
        let head = HeadToMerge {
            host: "github.com",
            repo_id: REPO_ID,
            branch: "cut",
            sha: &at.repeat(40),
            request: None,
            base_ref: None,
        };
        merge_standing(dir, Some(PROJECT), chat, &head, &|_| link.clone())
    }

    /// R-107, R-234, R-235, R-238: at the give, and after a push of the receiver's own.
    #[test]
    fn a_given_branch_is_its_receivers_to_every_reader_and_its_askers_once_the_receiver_ends() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        for at in ["a", "b"] {
            if at == "b" {
                record_via(dir.path(), PROJECT, "receiver", &[cut_at(at)], ROUTE).unwrap();
            }
            let tip = OwnedTip {
                tip: at.repeat(40),
                fast_forward_only: true,
                given: true,
            };
            assert!(cut_owner(dir.path()).unwrap().was_given_it(), "{at}");
            assert_eq!(owned(dir.path(), "receiver", "cut"), Some(tip.clone()));
            assert_eq!(takes_up(dir.path(), "asker"), Some(tip.clone()), "{at}");
            for chat in ["giver", "old-owner"] {
                assert_eq!(takes_up(dir.path(), chat), None, "{at}: {chat}");
            }
            let stood = |chat, on| stands(dir.path(), chat, at, &Link::Task(on));
            assert_eq!(
                stood("asker", TaskOn::Running),
                Standing::RunningTask(at.repeat(40))
            );
            assert_eq!(stood("asker", TaskOn::Ended), Standing::Own(tip.clone()));
            assert_eq!(stood("receiver", TaskOn::Running), Standing::Own(tip));
        }
    }

    /// A given branch is purlis's own, and a branch the person allowed may be anybody's.
    #[test]
    fn a_tip_held_by_a_give_is_not_one_held_by_the_persons_allow() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        assert!(!owned(dir.path(), "receiver", "cut").unwrap().only_allowed());
        let allow = Some(Via::Allow);
        record_via(dir.path(), PROJECT, "receiver", &[made("cut")], allow).unwrap();
        let mut pushed = cut_at("b");
        pushed.fast_forward_only = true;
        for _ in 0..2 {
            assert!(owned(dir.path(), "receiver", "cut").unwrap().only_allowed());
            assert_eq!(takes_up(dir.path(), "asker"), None, "the Allow came after");
            let of = std::slice::from_ref(&pushed);
            record_via(dir.path(), PROJECT, "receiver", of, ROUTE).unwrap();
        }
    }

    /// R-236: the name, as a push that would make it again asks for it.
    #[test]
    fn a_given_name_is_held_for_its_receiver_and_the_chat_that_may_take_it_up() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        let held = |chat: &str, lineage: bool| {
            let ended = |_: &str| lineage;
            name_hold(
                dir.path(),
                PROJECT,
                chat,
                "github.com",
                REPO_ID,
                "cut",
                &ended,
            )
        };
        assert_eq!(held("receiver", false), None);
        assert_eq!(held("asker", true), None, "its ended task's");
        for chat in ["giver", "old-owner", "asker"] {
            assert_eq!(held(chat, false), Some(NameHold::AnothersRecord), "{chat}");
        }
    }

    /// R-237.
    #[test]
    fn a_given_name_is_freed_once_its_receiver_ended_and_not_once_the_old_owner_did() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        assert!(sweep(dir.path(), &["old-owner", "giver"], Ok(false)).is_empty());
        assert_eq!(cut_owner(dir.path()).unwrap().chat, "receiver");
        assert_eq!(sweep(dir.path(), &["receiver"], Ok(false)), ["cut"]);
        assert_eq!(cut_owner(dir.path()), None);
    }

    /// R-103: the old owner's push and the giver's, checked before the give and confirmed after it.
    #[test]
    fn a_push_confirmed_after_the_give_only_moves_the_receivers_tip() {
        for (chat, fast_forward_only) in [("old-owner", false), ("giver", true)] {
            let dir = tempfile::tempdir().unwrap();
            a_given_branch(dir.path());
            let pushed = CreatedBranch {
                fast_forward_only,
                ..cut_at("b")
            };
            record_via(dir.path(), PROJECT, chat, &[pushed], ROUTE).unwrap();
            let owner = cut_owner(dir.path()).unwrap();
            assert_eq!(
                (owner.chat.as_str(), &owner.tip),
                ("receiver", &"b".repeat(40))
            );
            assert!(owner.was_given_it());
            assert_eq!(owned(dir.path(), chat, "cut"), None, "{chat}");
            let pushers = Pushes::read(dir.path())
                .pushers("github.com", REPO_ID, "cut")
                .unwrap();
            assert!(pushers.pushed(chat), "{chat} wrote that head");
            assert!(!pushers.pushed("receiver"));
        }
    }

    /// R-103, round 3: nor does that push bring the old owner back past a give that does not read.
    #[test]
    fn a_push_confirmed_after_a_give_that_does_not_read_is_not_recorded() {
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        append_text(dir.path(), "{\"given\":\n");
        let pushed = [cut_at("b"), made("other")];
        assert!(record_via(dir.path(), PROJECT, "old-owner", &pushed, ROUTE).is_err());
        is_the_chats(dir.path(), "other", "old-owner");
        no_chats(dir.path(), "a push after a damaged give");
    }

    /// R-238: as of any owner, but that the branch still moves only forward.
    #[test]
    fn a_chat_that_took_up_a_given_branch_is_its_head_owner_and_not_its_receiver() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        let ended = |owner: &str, branch: &str| owner == "receiver" && branch == "cut";
        record_pushed(dir.path(), PROJECT, "asker", &[cut_at("b")], &ended).unwrap();
        let owner = cut_owner(dir.path()).unwrap();
        assert_eq!(owner.chat, "asker");
        assert!(owner.is_head_owner() && !owner.was_given_it());
        let tip = owned(dir.path(), "asker", "cut").unwrap();
        assert!(tip.fast_forward_only && !tip.only_allowed());
        assert_eq!(owned(dir.path(), "receiver", "cut"), None);
    }

    /// R-067: which heads the giver may speak of.
    #[test]
    fn a_giver_speaks_only_of_heads_pushed_since_its_give() {
        let dir = tempfile::tempdir().unwrap();
        record_via(dir.path(), PROJECT, "old-owner", &[cut_at("9")], ROUTE).unwrap();
        a_given_branch(dir.path());
        // In flight at the give, then the receiver's own, then a head from before brought back.
        record_via(dir.path(), PROJECT, "old-owner", &[cut_at("b")], ROUTE).unwrap();
        for at in ["c", "9"] {
            record_via(dir.path(), PROJECT, "receiver", &[cut_at(at)], ROUTE).unwrap();
        }
        let pushers = Pushes::read(dir.path())
            .pushers("github.com", REPO_ID, "cut")
            .unwrap();
        for (at, before) in [
            ("9", true),
            ("a", true),
            ("b", true),
            ("c", false),
            ("d", true),
        ] {
            assert_eq!(pushers.gave_before("giver", &at.repeat(40)), before, "{at}");
            assert!(!pushers.gave_before("reader", &at.repeat(40)));
        }
        assert!(!pushers.gave_before("giver", &"C".repeat(40)), "any case");
    }

    /// A build from before the key reads a later push as it reads the give.
    #[test]
    fn a_build_from_before_gives_reads_a_push_since_one_as_the_receivers_with_no_via() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        for chat in ["receiver", "old-owner"] {
            record_via(dir.path(), PROJECT, chat, &[cut_at("b")], ROUTE).unwrap();
            let line: before_given::Line = serde_json::from_str(&last_line(dir.path())).unwrap();
            assert_eq!((line.chat.as_str(), line.via), ("receiver", None), "{chat}");
            assert_eq!(line.tip, "b".repeat(40));
        }
    }

    #[test]
    fn a_give_that_would_make_no_owner_is_refused_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let given = |by: &str, from: &str| Given {
            by: by.into(),
            from: from.into(),
        };
        let no_repo = CreatedBranch {
            repo_id: None,
            ..made("cut")
        };
        let no_tip = CreatedBranch {
            tip: "a1b2".into(),
            ..made("cut")
        };
        for (project, to, given, branch) in [
            ("", "receiver", by_giver(), made("cut")),
            (PROJECT, "", by_giver(), made("cut")),
            (PROJECT, "receiver", given("", "old-owner"), made("cut")),
            (PROJECT, "receiver", given("giver", ""), made("cut")),
            (PROJECT, "receiver", by_giver(), no_repo),
            (PROJECT, "receiver", by_giver(), no_tip),
        ] {
            let refused = record_give(dir.path(), project, to, &given, &branch).unwrap_err();
            assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
            assert!(!file_in(dir.path()).exists());
        }
    }

    /// R-103, D-02's review: a give and a push the forge confirmed meanwhile, each of which reads who
    /// holds the branch and then writes. Whichever is first, the receiver holds it after both.
    #[test]
    fn a_give_racing_a_confirmed_push_never_loses_the_branch_to_the_old_owner() {
        for round in 0..200 {
            let dir = tempfile::tempdir().unwrap();
            record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
            let both = std::sync::Barrier::new(2);
            let given = std::thread::scope(|threads| {
                let pushes = threads.spawn(|| {
                    both.wait();
                    record_via(dir.path(), PROJECT, "old-owner", &[cut_at("b")], ROUTE).unwrap();
                });
                both.wait();
                let given = record_give(dir.path(), PROJECT, "receiver", &by_giver(), &made("cut"));
                pushes.join().unwrap();
                given
            });
            let owner = cut_owner(dir.path()).unwrap();
            // The push was first, so the branch was no longer at the give's commit.
            let holds = if given.is_ok() {
                "receiver"
            } else {
                "old-owner"
            };
            assert_eq!(owner.chat, holds, "round {round}");
            assert_eq!(owner.tip, "b".repeat(40), "round {round}");
        }
    }

    /// D-02's review: a give takes the branch from the chat it names, as the record has it now.
    #[test]
    fn a_give_of_a_branch_the_record_does_not_hold_as_it_says_is_refused_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let refused = |project: &str, to: &str, from: &str, branch: &CreatedBranch| {
            let before = std::fs::read_to_string(file_in(dir.path())).unwrap_or_default();
            let given = Given {
                by: "giver".into(),
                from: from.into(),
            };
            assert!(
                record_give(dir.path(), project, to, &given, branch).is_err(),
                "{project} {to} {from} {branch:?}"
            );
            let after = std::fs::read_to_string(file_in(dir.path())).unwrap_or_default();
            assert_eq!(after, before);
        };
        refused(PROJECT, "receiver", "old-owner", &made("cut"));
        record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        let named = |host: &str, branch: &str| CreatedBranch {
            host: host.into(),
            branch: branch.into(),
            ..made("cut")
        };
        refused(OTHER_PROJECT, "receiver", "old-owner", &made("cut"));
        refused(PROJECT, "receiver", "another", &made("cut"));
        refused(PROJECT, "old-owner", "old-owner", &made("cut"));
        refused(PROJECT, "giver", "old-owner", &made("cut"));
        refused(PROJECT, "receiver", "old-owner", &cut_at("b"));
        refused(PROJECT, "receiver", "old-owner", &named("", "cut"));
        refused(PROJECT, "receiver", "old-owner", &named("github.com", ""));
        // The person's Allow makes no head owner.
        let allowed = [made("allowed")];
        record_via(dir.path(), PROJECT, "old-owner", &allowed, Some(Via::Allow)).unwrap();
        refused(PROJECT, "receiver", "old-owner", &allowed[0]);
        record_give(dir.path(), PROJECT, "receiver", &by_giver(), &made("cut")).unwrap();
        refused(PROJECT, "another", "old-owner", &made("cut"));
    }

    /// R-109: whoever had the branch before the give that holds it now is told of that give, and nobody
    /// who may push it is.
    #[test]
    fn a_heads_pusher_is_the_chat_that_pushed_it_and_not_one_given_the_branch_at_it() {
        let dir = tempfile::tempdir().unwrap();
        a_given_branch(dir.path());
        // In flight at the give, then the receiver's own.
        record_via(dir.path(), PROJECT, "old-owner", &[cut_at("b")], ROUTE).unwrap();
        record_via(dir.path(), PROJECT, "receiver", &[cut_at("c")], ROUTE).unwrap();
        let pushed = Pushes::read(dir.path())
            .pushers("github.com", REPO_ID, "cut")
            .unwrap();
        for (at, by) in [
            ("a", Some("old-owner")),
            ("b", Some("old-owner")),
            ("c", Some("receiver")),
            ("d", None),
        ] {
            assert_eq!(pushed.pusher_of(&at.repeat(40)), by, "{at}");
        }
    }

    #[test]
    fn the_branch_a_chat_was_given_is_found_by_its_name_for_that_chat_alone() {
        let dir = tempfile::tempdir().unwrap();
        let given = |chat: &str, branch: &str| given_to(dir.path(), PROJECT, chat, branch);
        assert_eq!(given("receiver", "cut"), None, "no record");
        a_given_branch(dir.path());
        assert!(given("receiver", "cut").is_some_and(|owner| owner.was_given_it()));
        assert_eq!(given("old-owner", "cut"), None);
        assert_eq!(given("receiver", "another"), None);
        assert_eq!(given_to(dir.path(), "another", "receiver", "cut"), None);
    }

    #[test]
    fn a_chat_that_had_the_branch_before_a_give_finds_who_gave_it_and_to_whom() {
        let dir = tempfile::tempdir().unwrap();
        let away = |chat: &str| {
            let pushed = Pushes::read(dir.path())
                .pushers("github.com", REPO_ID, "cut")
                .unwrap();
            pushed
                .given_away_by(chat)
                .map(|(by, to)| (by.to_owned(), to.to_owned()))
        };
        let give = |by: &str, to: &str| Some((by.to_owned(), to.to_owned()));
        record_via(dir.path(), PROJECT, "old-owner", &[made("cut")], ROUTE).unwrap();
        assert_eq!(away("old-owner"), None, "before any give");

        record_give(dir.path(), PROJECT, "receiver", &by_giver(), &made("cut")).unwrap();
        for at in ["a", "b"] {
            if at == "b" {
                record_via(dir.path(), PROJECT, "receiver", &[cut_at(at)], ROUTE).unwrap();
            }
            assert_eq!(away("old-owner"), give("giver", "receiver"), "{at}");
            for chat in ["giver", "receiver", "reader"] {
                assert_eq!(away(chat), None, "{at}: {chat}");
            }
        }

        // Given on: both who had it are told who has it now.
        let on = Given {
            by: "another-giver".into(),
            from: "receiver".into(),
        };
        record_give(dir.path(), PROJECT, "third", &on, &cut_at("b")).unwrap();
        for chat in ["old-owner", "receiver"] {
            assert_eq!(away(chat), give("another-giver", "third"), "{chat}");
        }

        // Given back: it is the old owner's, and its asker's once that one has taken it up.
        let back = Given {
            by: "giver".into(),
            from: "third".into(),
        };
        record_give(dir.path(), PROJECT, "old-owner", &back, &cut_at("b")).unwrap();
        assert_eq!(away("old-owner"), None);
        assert_eq!(away("third"), give("giver", "old-owner"));
        let ended = |owner: &str, _: &str| owner == "old-owner";
        record_pushed(dir.path(), PROJECT, "asker", &[cut_at("c")], &ended).unwrap();
        assert_eq!(cut_owner(dir.path()).unwrap().chat, "asker");
        assert_eq!(away("old-owner"), None, "its asker's");

        // The person's Allow makes it the old owner's again.
        let allowed = [cut_at("b")];
        record_via(dir.path(), PROJECT, "old-owner", &allowed, Some(Via::Allow)).unwrap();
        assert_eq!(away("old-owner"), None);
    }

    /// D-04: a vouch the giver gave before its give counts for no head, not even one the record first
    /// has after it.
    #[test]
    fn a_vouch_given_before_the_give_is_void_and_one_after_it_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let second = jiff::SignedDuration::from_secs(1);
        let before = (jiff::Timestamp::now() - second).to_string();
        a_given_branch(dir.path());
        let after = (jiff::Timestamp::now() + second).to_string();
        let voids = |chat: &str, at: &str| {
            Pushes::read(dir.path())
                .pushers("github.com", REPO_ID, "cut")
                .unwrap()
                .voids(chat, at)
        };
        assert!(voids("giver", &before));
        assert!(!voids("giver", &after));
        assert!(voids("giver", "not a time"));
        assert!(!voids("reader", &before), "the giver's alone");
        // A give with no time voids every vouch of its giver's.
        let text = std::fs::read_to_string(file_in(dir.path())).unwrap();
        let mut give: serde_json::Value =
            serde_json::from_str(text.lines().last().unwrap()).unwrap();
        give.as_object_mut().unwrap().remove("at").unwrap();
        append_text(dir.path(), &format!("{give}\n"));
        assert!(voids("giver", &after));
    }
}
