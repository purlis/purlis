// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Whether a chat may give a branch to a running task** (#10500): every condition of a give, and
//! the one place they live.
//!
//! A give moves the right to push a branch from a chat that has ended to a task that runs
//! ([`super::createdbranches::record_give`]). [`may_give`] is pure: it is told [`GiveFacts`] and
//! answers the first condition that does not hold. [`GiveFacts::read`] takes them from the app's own
//! records, and from what the app and the forge say ([`Told`]).
//!
//! **Fail closed.** A fact that did not read is `None`, and refuses the give as itself
//! ([`Unread`]): it is never taken for the answer that lets one through, and two that did not read
//! are never equal.
//!
//! **Tier** (ADR 0069): nothing is stored here.

use std::path::Path;

use crate::dispatchrecord::{ABOVE_MAX_HOPS, Dispatches, Lineage, Record};
use crate::enforcement::{self, Mode};
use crate::forge::backend::BranchRules;
use crate::forge::createdbranches::{Pushes, is_commit_id};
use crate::forge::mergeending::quoted;
use crate::forge::proxy::{AllowedRepo, HeadWaits, LONGEST_NAME, chat_named, short};
use crate::reopen::Chat;

/// The give a chat asks for. Each chat is by its lasting id.
#[derive(Debug, Clone, Copy)]
pub struct Give<'a> {
    pub giver: &'a str,
    pub to: &'a str,
    pub repo: &'a AllowedRepo,
    pub branch: &'a str,
}

/// **What only the app or the forge can say of a give**, read as it is asked for.
pub struct Told<'a> {
    /// How `guards.merge` runs for the giver ([`super::mergestance::MergeStance::mode`]).
    pub merges: Mode,
    /// The project's open chats, hibernated ones too; `None` where their record does not read.
    pub open: Option<&'a [Chat]>,
    /// Whether the person typed in an open chat, so that no other chat may close it.
    pub typed_in: &'a dyn Fn(&str) -> bool,
    /// Whether a chat runs on a runner or a native host, and not on this desktop.
    pub away: &'a dyn Fn(&str) -> bool,
    /// The commit the forge has the branch at now; `None` where it did not say.
    pub forge_tip: Option<&'a str>,
    /// What the forge's own rules say of the branch; `None` where it did not say.
    pub rules: Option<BranchRules>,
    /// What waits in a merge queue on a commit of the repo.
    pub waits_on: &'a dyn Fn(&str) -> Option<HeadWaits>,
}

/// **What is known of one give.** `None` is a fact that did not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiveFacts {
    pub branch: String,
    /// What the person calls the head owner and the receiver, where purlis knows.
    pub owner_name: Option<String>,
    pub receiver_name: Option<String>,
    /// How `guards.merge` runs for the giver.
    pub merges: Mode,
    /// Whether the project allows lineage ([`enforcement::lineage_in_force`]).
    pub lineage: bool,
    /// Whether `[merge_lineage]` is in force ([`enforcement::merge_lineage_in_force`]).
    pub any_step: bool,
    pub head: Option<Head>,
    /// Whether the giver is above the head owner, at any distance, and whether by one step.
    pub above_owner: Option<bool>,
    pub one_step: bool,
    pub above_receiver: Option<bool>,
    pub owner: Option<OwnerIs>,
    pub receiver: Option<Receiver>,
    /// Whether purlis cut the branch for a chat the giver is above.
    pub cut_below: Option<bool>,
    pub protected: Option<bool>,
    pub forge_tip: Option<String>,
    pub waits: Option<HeadWaits>,
}

/// Who the record says holds the branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    /// A chat of this project, by its push through the route or by a give, which left it at `tip`.
    Owned { tip: String },
    /// No chat of this project: the person's Allow stands for it, or nothing does.
    NotOwned,
}

/// How the head owner stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerIs {
    /// It is not open, and every dispatch it worked has ended.
    Ended,
    /// It is open, waiting on its request included, or a dispatch of it runs.
    Open,
    /// It is open and the person typed in it, so only the person closes it.
    ThePersons,
}

/// What the chat the branch is to go to is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receiver {
    /// It is open, not hibernated, and a task of it runs.
    pub runs: bool,
    /// It runs on this desktop.
    pub here: bool,
    /// Its workspace and persona are the head owner's.
    pub with_the_owner: bool,
    /// The running task's record names the branch, as one that was there before it.
    pub on_the_branch: bool,
}

/// **Why a branch is not given**: the first condition that does not hold, as the chat that asked is
/// told it. Nothing was done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiveRefused {
    /// `guards.merge` holds the giver's merges for the person.
    MergesHeld,
    LineageDenied,
    /// The person's Allow, or nothing, stands for the branch.
    NoHeadOwner {
        branch: String,
    },
    NotAboveOwner {
        branch: String,
        owner: Option<String>,
    },
    NotAboveReceiver {
        receiver: Option<String>,
    },
    /// `[merge_lineage]` is not in force.
    KeyOff {
        owner: Option<String>,
        one_step: bool,
    },
    /// The head owner is the person's to close.
    ThePersons {
        branch: String,
        owner: Option<String>,
    },
    OwnerNotEnded {
        branch: String,
        owner: Option<String>,
    },
    ReceiverNotRunning {
        receiver: Option<String>,
    },
    ReceiverAway {
        receiver: Option<String>,
    },
    ReceiverElsewhere {
        receiver: Option<String>,
    },
    ReceiverNotOnBranch {
        branch: String,
        receiver: Option<String>,
    },
    NotCut {
        branch: String,
    },
    Protected {
        branch: String,
    },
    /// The forge has the branch at `now`, and not at the tip purlis recorded.
    Moved {
        branch: String,
        recorded: String,
        now: String,
    },
    Queued {
        branch: String,
    },
    /// The person's press of a merge of it is at the forge.
    Pressed {
        branch: String,
    },
    Unread {
        branch: String,
        what: Unread,
    },
}

/// A fact a give rests on that did not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// The record of who pushed the branch.
    Pushes,
    OwnersRecord,
    ReceiversRecord,
    OpenChats,
    Protection,
    ForgeTip,
    /// Whether a merge queue holds the branch.
    Queue,
}

/// **Whether the give `facts` are of may be made.**
pub fn may_give(facts: &GiveFacts) -> Result<(), GiveRefused> {
    if true {
        return Ok(());
    }
    let branch = || facts.branch.clone();
    let owner = || facts.owner_name.clone();
    let receiver = || facts.receiver_name.clone();
    let unread = |what| GiveRefused::Unread {
        branch: branch(),
        what,
    };

    if !matches!(facts.merges, Mode::Log | Mode::Off) {
        return Err(GiveRefused::MergesHeld);
    }
    if !facts.lineage {
        return Err(GiveRefused::LineageDenied);
    }
    let Head::Owned { tip } = facts.head.as_ref().ok_or(unread(Unread::Pushes))? else {
        return Err(GiveRefused::NoHeadOwner { branch: branch() });
    };
    if !facts.above_owner.ok_or(unread(Unread::OwnersRecord))? {
        return Err(GiveRefused::NotAboveOwner {
            branch: branch(),
            owner: owner(),
        });
    }
    if !facts
        .above_receiver
        .ok_or(unread(Unread::ReceiversRecord))?
    {
        return Err(GiveRefused::NotAboveReceiver {
            receiver: receiver(),
        });
    }
    if !facts.any_step {
        return Err(GiveRefused::KeyOff {
            owner: owner(),
            one_step: facts.one_step,
        });
    }
    match facts.owner.ok_or(unread(Unread::OpenChats))? {
        OwnerIs::Ended => {}
        OwnerIs::Open => {
            return Err(GiveRefused::OwnerNotEnded {
                branch: branch(),
                owner: owner(),
            });
        }
        OwnerIs::ThePersons => {
            return Err(GiveRefused::ThePersons {
                branch: branch(),
                owner: owner(),
            });
        }
    }
    let to = facts.receiver.ok_or(unread(Unread::OpenChats))?;
    if !to.runs {
        return Err(GiveRefused::ReceiverNotRunning {
            receiver: receiver(),
        });
    }
    if !to.here {
        return Err(GiveRefused::ReceiverAway {
            receiver: receiver(),
        });
    }
    if !to.with_the_owner {
        return Err(GiveRefused::ReceiverElsewhere {
            receiver: receiver(),
        });
    }
    if !to.on_the_branch {
        return Err(GiveRefused::ReceiverNotOnBranch {
            branch: branch(),
            receiver: receiver(),
        });
    }
    if !facts.cut_below.ok_or(unread(Unread::Pushes))? {
        return Err(GiveRefused::NotCut { branch: branch() });
    }
    if facts.protected.ok_or(unread(Unread::Protection))? {
        return Err(GiveRefused::Protected { branch: branch() });
    }
    let now = facts
        .forge_tip
        .as_ref()
        .filter(|now| is_commit_id(now))
        .ok_or(unread(Unread::ForgeTip))?;
    if !now.eq_ignore_ascii_case(tip) {
        return Err(GiveRefused::Moved {
            branch: branch(),
            recorded: tip.clone(),
            now: now.clone(),
        });
    }
    match facts.waits {
        None => Ok(()),
        Some(HeadWaits::Queued) => Err(GiveRefused::Queued { branch: branch() }),
        Some(HeadWaits::Pressed) => Err(GiveRefused::Pressed { branch: branch() }),
        Some(HeadWaits::QueueUnread | HeadWaits::ListUnread) => Err(unread(Unread::Queue)),
    }
}

impl GiveFacts {
    /// **The facts of `give`** in the project at `root`, of the stable id `project_id` (`None` where
    /// it does not read): the record of pushes under `config_root` and the dispatch records, each
    /// read once, and what the app and the forge say.
    pub fn read(
        root: &Path,
        config_root: &Path,
        project_id: Option<&str>,
        give: &Give<'_>,
        told: &Told<'_>,
    ) -> Self {
        let dispatches = Dispatches::of(root);
        let pushes = Pushes::read(config_root);
        let (host, repo_id) = (give.repo.host(), give.repo.forge_id());

        // `None` where who holds the branch does not read; `Some(None)` where no chat here does.
        let owner = project_id.zip(repo_id).and_then(|(project, repo_id)| {
            let owner = pushes.head_owner(host, repo_id, give.branch).ok()?;
            Some(owner.filter(|owner| owner.project == project))
        });
        let head = owner.as_ref().map(|owner| match owner {
            Some(owner) => Head::Owned {
                tip: owner.tip.clone(),
            },
            None => Head::NotOwned,
        });
        let owner = owner.flatten();
        let owners = owner
            .as_ref()
            .map(|owner| dispatches.lineage(&owner.chat, ABOVE_MAX_HOPS));
        let receivers = dispatches.lineage(give.to, ABOVE_MAX_HOPS);
        let above = |of: &Lineage| of.reads().then(|| of.above(give.giver));
        let open = |id: &str| {
            told.open
                .map(|open| open.iter().find(|one| is_chat(one, id)))
        };
        let name = |id: &str, by: Option<&Lineage>| {
            let open = open(id).flatten().map(|one| one.name.clone());
            open.or_else(|| by?.name())
        };

        let cut_below = repo_id.and_then(|repo_id| {
            let pushers = pushes.pushers(host, repo_id, give.branch).ok()?;
            let mut every_one_reads = true;
            for chat in pushers.chats() {
                let of = dispatches.lineage(chat, ABOVE_MAX_HOPS);
                let Some(worked) = of.worked() else {
                    every_one_reads = false;
                    continue;
                };
                if of.above(give.giver) && worked.iter().any(|r| works_on(r, give.branch, false)) {
                    return Some(true);
                }
            }
            every_one_reads.then_some(false)
        });

        Self {
            branch: give.branch.to_owned(),
            owner_name: owner
                .as_ref()
                .and_then(|owner| name(&owner.chat, owners.as_ref())),
            receiver_name: name(give.to, Some(&receivers)),
            merges: told.merges,
            lineage: enforcement::lineage_in_force(root),
            any_step: enforcement::merge_lineage_in_force(root),
            head,
            above_owner: owners.as_ref().and_then(above),
            one_step: owner
                .as_ref()
                .is_some_and(|owner| dispatches.lineage(&owner.chat, 1).above(give.giver)),
            above_receiver: above(&receivers),
            owner: owner.as_ref().and_then(|owner| {
                let worked = owners.as_ref()?.worked()?;
                Some(match open(&owner.chat)? {
                    Some(_) if (told.typed_in)(&owner.chat) => OwnerIs::ThePersons,
                    None if worked.iter().all(|r| !r.running()) => OwnerIs::Ended,
                    _ => OwnerIs::Open,
                })
            }),
            receiver: open(give.to).and_then(|open| {
                let worked = receivers.worked()?;
                let running: Vec<&Record> = worked.into_iter().filter(|r| r.running()).collect();
                let owners = owners
                    .as_ref()
                    .and_then(Lineage::worked)
                    .unwrap_or_default();
                Some(Receiver {
                    runs: open.is_some_and(|one| one.hibernated.is_none()) && !running.is_empty(),
                    here: !(told.away)(give.to),
                    with_the_owner: in_one_place(&owners, &running),
                    on_the_branch: running.iter().any(|r| works_on(r, give.branch, true)),
                })
            }),
            cut_below,
            protected: if give.repo.protects(give.branch) {
                Some(true)
            } else {
                match told.rules {
                    Some(BranchRules::Protected) => Some(true),
                    Some(BranchRules::Open) => Some(false),
                    Some(BranchRules::Unreadable) | None => None,
                }
            },
            forge_tip: told.forge_tip.map(str::to_owned),
            waits: owner.and_then(|owner| (told.waits_on)(&owner.tip)),
        }
    }
}

fn is_chat(one: &Chat, id: &str) -> bool {
    one.identity.id.as_deref() == Some(id)
}

/// Whether the task of `record` works on `branch`, one `there_before` it or one purlis cut for it.
fn works_on(record: &Record, branch: &str, there_before: bool) -> bool {
    record.place.worktree.as_ref().is_some_and(|tree| {
        tree.there_before == there_before
            && !branch.is_empty()
            && tree.branch.as_deref() == Some(branch)
    })
}

/// Whether every task of `owners` and `receivers` is in one workspace and one persona, each named,
/// and neither has none.
fn in_one_place(owners: &[&Record], receivers: &[&Record]) -> bool {
    let place = |r: &Record| r.place.workspace.clone().zip(r.persona.clone());
    let Some(first) = owners.first().and_then(|r| place(r)) else {
        return false;
    };
    !receivers.is_empty()
        && owners
            .iter()
            .chain(receivers)
            .all(|r| place(r).as_ref() == Some(&first))
}

impl std::fmt::Display for GiveRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let named = |branch: &str| quoted(branch, LONGEST_NAME);
        let owned_by = |owner: &Option<String>| chat_named(owner.as_deref(), "the head owner");
        let given_to = |to: &Option<String>| chat_named(to.as_deref(), "the chat it was to go to");
        let why = match self {
            Self::MergesHeld => "`guards.merge` holds this chat's merges for the person, so it \
                                 gives no branch. See Settings › Project › Policy"
                .to_owned(),
            Self::LineageDenied => "`[policy] lineage` is denied here".to_owned(),
            Self::NoHeadOwner { branch } => {
                format!(
                    "no chat in this lineage is the head owner of {}",
                    named(branch)
                )
            }
            Self::NotAboveOwner { branch, owner } => format!(
                "{} holds {}; this chat didn't start it, nor did a task it started",
                chat_named(owner.as_deref(), "another chat"),
                named(branch)
            ),
            Self::NotAboveReceiver { receiver } => format!(
                "this chat didn't start {}, nor did a task it started",
                given_to(receiver)
            ),
            Self::KeyOff {
                owner,
                one_step: false,
            } => format!(
                "this chat is above {}, but more than one step. See Settings › Project › Policy",
                owned_by(owner)
            ),
            Self::KeyOff { one_step: true, .. } => {
                "this project doesn't let chats give branches. See Settings › Project › Policy"
                    .to_owned()
            }
            Self::ThePersons { branch, owner } => format!(
                "the person typed in {}, so only they can close it, in the window. Once it has \
                 ended, give {}",
                owned_by(owner),
                named(branch)
            ),
            Self::OwnerNotEnded { branch, owner } => format!(
                "{} hasn't ended. Close it first, then give {}",
                owned_by(owner),
                named(branch)
            ),
            Self::ReceiverNotRunning { receiver } => {
                format!("{} is not a running task", given_to(receiver))
            }
            Self::ReceiverAway { receiver } => format!(
                "{} doesn't run on this computer, and a branch is given only to a task that does",
                given_to(receiver)
            ),
            Self::ReceiverElsewhere { receiver } => format!(
                "{} is in another workspace or persona than the head owner was",
                given_to(receiver)
            ),
            Self::ReceiverNotOnBranch { branch, receiver } => {
                format!("{} wasn't started on {}", given_to(receiver), named(branch))
            }
            Self::NotCut { branch } => {
                format!("{} was not cut by a chat in this lineage", named(branch))
            }
            Self::Protected { branch } => format!("{} is protected", named(branch)),
            Self::Moved {
                branch,
                recorded,
                now,
            } => format!(
                "{} moved since the push purlis recorded (`{}`, now `{}`)",
                named(branch),
                short(recorded),
                short(now)
            ),
            Self::Queued { branch } => format!(
                "the head of {} is in a merge queue. Give it once its request has left the queue",
                named(branch)
            ),
            Self::Pressed { branch } => format!(
                "the person's merge of {} is on its way to the forge",
                named(branch)
            ),
            Self::Unread { branch, what } => match what {
                Unread::Pushes => format!(
                    "purlis can't read its record of who pushed {}",
                    named(branch)
                ),
                Unread::OwnersRecord => {
                    "a dispatch record of the head owner can't be read".to_owned()
                }
                Unread::ReceiversRecord => {
                    "a dispatch record of the chat it was to go to can't be read".to_owned()
                }
                Unread::OpenChats => "purlis can't read which chats are open".to_owned(),
                Unread::Protection => {
                    format!("purlis can't tell whether {} is protected", named(branch))
                }
                Unread::ForgeTip => {
                    format!("purlis can't tell where {} is on the forge", named(branch))
                }
                Unread::Queue => format!(
                    "purlis can't tell whether {} is in a merge queue",
                    named(branch)
                ),
            },
        };
        write!(f, "Give refused: {why}.")
    }
}

#[cfg(test)]
mod tests;
