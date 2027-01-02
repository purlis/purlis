// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat gives a branch to another** (#10674, ADR 0128): `purlis worktree give` and the
//! `worktree_give` tool, as the app answers them. Who gives is the chat of the run, and which branch
//! is the app's own record of the folder's task: neither is a word of the ask. Whether the give may be
//! made is [`may_give`]'s alone, asked before anything is done and again once no push is on its way.
//!
//! In order: the giver's log line, on the disk; no push of the branch is sent from here on
//! ([`MovingHeads::given`]); the pushes already on their way are waited for; the conditions are read
//! again; the give is recorded; the person, the receiver and the giver are told; the log line gets its
//! ending. A step that fails ends the line as not given and leaves the branch whose it was, so the same
//! give can be made again.
//!
//! **Tier** (ADR 0069): nothing is stored here; the record is
//! [`purlis_core::forge::createdbranches`]'s and the log [`purlis_core::enforcement`]'s.
//!
//! [`MovingHeads::given`]: crate::mergeholds::MovingHeads::given

use std::fmt;
use std::path::{Component, Path};
use std::sync::Arc;
use std::time::{Duration, Instant};

use purlis_core::dispatchplace::Tree;
use purlis_core::enforcement::{self, LoggedGive};
use purlis_core::forge::backend::BranchRules;
use purlis_core::forge::branchgive::{
    Give, GiveFacts, GiveRefused, Head, Told, Unread, is_of, may_give,
};
use purlis_core::forge::createdbranches::{self, CreatedBranch, Given};
use purlis_core::forge::mergeending::quoted;
use purlis_core::forge::mergestance::MergeStance;
use purlis_core::forge::proxy::{AllowedRepo, ChatId, HeadWaits};
use purlis_core::hookwire::GiveAsk;

use super::{ChatSession, ForgeRoutes, objects, protection, routes};
use crate::branchgiving;
use crate::planes::Held;

/// The longest name of a folder or a chat a refusal shows, in characters.
const LONGEST_NAME: usize = 200;

/// How often a push that is on its way is looked for again.
const LOOKS_AGAIN: Duration = Duration::from_millis(50);

/// **Why no branch was given.** What the chat is told.
#[derive(Debug)]
pub enum NotGiven {
    Refused(GiveRefused),
    /// The chat runs on a runner or a native host.
    Elsewhere,
    NoRoute,
    /// The folder is none a task of this project was given, on a branch.
    NoSuchFolder {
        folder: String,
    },
    NotServed {
        folder: String,
    },
    /// No chat of that number is open.
    NoSuchChat {
        to: String,
    },
    ProjectIdUnread,
}

impl From<GiveRefused> for NotGiven {
    fn from(why: GiveRefused) -> Self {
        Self::Refused(why)
    }
}

impl fmt::Display for NotGiven {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let named = |said: &str| quoted(said, LONGEST_NAME);
        let why = match self {
            Self::Refused(why) => return why.fmt(f),
            Self::Elsewhere => "this chat runs on a runner or a native host, so it gives no \
                                branch. A chat that runs on the computer purlis's window is on can"
                .to_owned(),
            Self::NoRoute => "this chat has no forge route, so it gives no branch".to_owned(),
            Self::NoSuchFolder { folder } => format!(
                "{} is no task's branch folder here. Name one on the branch, by its path or as \
                 `<repo>/<piece>`",
                named(folder)
            ),
            Self::NotServed { folder } => format!(
                "this chat's forge route doesn't serve the repo {} is of",
                named(folder)
            ),
            Self::NoSuchChat { to } => format!("no chat {} is open here", named(to)),
            Self::ProjectIdUnread => "purlis can't read this project's id. Only the person can \
                                      repair it; tell them so"
                .to_owned(),
        };
        write!(f, "Give refused: {why}.")
    }
}

/// What a give reads of its giver's run.
struct Route {
    run: String,
    giver: String,
    allowed: Vec<AllowedRepo>,
    lookup: Arc<dyn objects::NodeRepos>,
    protection: Arc<protection::RunProtection>,
    merges: Arc<dyn MergeStance>,
}

impl ForgeRoutes {
    /// One look at the run of chat `session`: the forge is asked with no lock held.
    fn gives_with(&self, session: &ChatSession) -> Result<Route, NotGiven> {
        let run = self.sessions().of_run.get(session).cloned();
        let run = run.ok_or(NotGiven::NoRoute)?;
        let live = self.live();
        let live = live.get(&run).ok_or(NotGiven::NoRoute)?;
        if live.peer.is_some() {
            return Err(NotGiven::Elsewhere);
        }
        Ok(Route {
            giver: live.chat.clone(),
            allowed: live.allowed.clone(),
            lookup: live.lookup.clone(),
            protection: live.protection.clone(),
            merges: live.merges.clone(),
            run,
        })
    }

    /// Whether the run of chat `session` is a runner's or a native host's.
    fn runs_elsewhere(&self, session: &ChatSession) -> bool {
        let run = self.sessions().of_run.get(session).cloned();
        run.is_some_and(|run| (self.live().get(&run)).is_some_and(|live| live.peer.is_some()))
    }
}

/// The last two names of `folder`: its repo's and its own.
fn names_of(folder: &str) -> Option<(&str, &str)> {
    let mut names = Path::new(folder).components().rev();
    let mut name = || match names.next()? {
        Component::Normal(name) => name.to_str(),
        _ => None,
    };
    let piece = name()?;
    Some((name()?, piece))
}

/// The branch of the task folder `folder` names, and the repo of `allowed` it is of, by the app's own
/// dispatch records.
fn branch_of<'a>(
    root: &Path,
    config_root: &Path,
    allowed: &'a [AllowedRepo],
    folder: &str,
) -> Result<(String, &'a AllowedRepo), NotGiven> {
    let none = || NotGiven::NoSuchFolder {
        folder: folder.to_owned(),
    };
    let (repo, piece) = names_of(folder).ok_or_else(none)?;
    let records = purlis_core::dispatchrecord::list(root);
    let mut trees = records.iter().filter_map(|record| {
        let tree = Tree::of(record)?;
        let is_it = tree.repo == repo && tree.piece == piece;
        is_it.then_some((tree, record.place.worktree.as_ref()?))
    });
    let (Some((tree, worktree)), None) = (trees.next(), trees.next()) else {
        return Err(none());
    };
    let branch = tree.branch.ok_or_else(none)?;
    let served = allowed
        .iter()
        .find(|one| is_of(root, config_root, &tree.workspace, worktree, one) == Some(true));
    let served = served.ok_or_else(|| NotGiven::NotServed {
        folder: folder.to_owned(),
    })?;
    Ok((branch, served))
}

/// **Gives the branch `asked` names, for the chat it is of**, and answers what that chat is told,
/// either way. The pushes on their way are waited for as long as `settle`.
pub fn give(held: &Held, asked: &GiveAsk, settle: Duration) -> Result<String, NotGiven> {
    if crate::runnerdispatches::heard_from_a_pool(held, asked.chat).is_some() {
        return Err(NotGiven::Elsewhere);
    }
    let (root, chats) = (held.root(), held.chats());
    let routes = routes().ok_or(NotGiven::NoRoute)?;
    let route = routes.gives_with(&ChatSession::new(root, asked.chat))?;
    let config_root = held.merge_holds().records_in().ok_or(NotGiven::NoRoute)?;
    let (branch, repo) = branch_of(root, &config_root, &route.allowed, &asked.folder)?;
    let to = match asked.to.parse::<u32>() {
        Ok(number) => chats.id_of(number),
        Err(_) => Some(asked.to.clone()),
    };
    let to = to.ok_or_else(|| NotGiven::NoSuchChat {
        to: asked.to.clone(),
    })?;
    let project_id = purlis_core::scaffold::planefile::id_to_hold_by(root)
        .map_err(|_| NotGiven::ProjectIdUnread)?;
    let (host, port, path) = (repo.host(), repo.port(), repo.path());
    let give = Give {
        giver: &route.giver,
        to: &to,
        repo,
        branch: &branch,
    };
    let moving = held.merge_holds().moving();
    // Each time from the start: what the first look found may have changed since.
    let facts = |mine: bool| {
        let open = chats.recorded_chats();
        let run = ChatId::new(&route.run);
        let tip = objects::tip_now(route.lookup.as_ref(), &run, repo, &branch);
        let rules = match route.protection.protects(host, path, &branch) {
            Ok(true) => Some(BranchRules::Protected),
            Ok(false) => Some(BranchRules::Open),
            Err(_) => None,
        };
        GiveFacts::read(
            root,
            &config_root,
            Some(&project_id),
            &give,
            &Told {
                merges: route.merges.mode(),
                open: Some(&open),
                typed_in: &|id| {
                    chats.session_of_id(id).is_some_and(|chat| {
                        crate::dispatched::stepped_in(held, chat)
                            || held.tasks().ledger().keyed(chat)
                    })
                },
                away: &|id| {
                    chats.session_of_id(id).is_none_or(|chat| {
                        chats.pool_of(chat).is_some()
                            || routes.runs_elsewhere(&ChatSession::new(root, chat))
                    })
                },
                forge_tip: tip.as_deref(),
                rules,
                waits_on: &|oid| {
                    if !mine && moving.is_given(host, port, path, oid) {
                        return Some(HeadWaits::BeingGiven);
                    }
                    held.merge_holds().waits_on_head(host, port, path, oid)
                },
            },
        )
    };
    let first = facts(false);
    may_give(&first)?;

    let unread = || GiveRefused::Unread {
        branch: branch.clone(),
        what: Unread::Pushes,
    };
    let repo_id = repo.forge_id().ok_or_else(unread)?;
    let owner = createdbranches::owner_line_read(&config_root, host, repo_id, &branch)
        .ok()
        .flatten()
        .ok_or_else(unread)?;
    let named = format!("{host}/{path}");
    let logged = LoggedGive {
        repo: &named,
        repo_id,
        branch: &branch,
        tip: &owner.tip,
        from: &owner.chat,
        to: &to,
    };
    enforcement::write_give(root, &route.giver, &logged).map_err(|why| {
        tracing::warn!("purlis: a give was refused: its log line was not written ({why:?})");
        GiveRefused::LogUnwritten
    })?;

    let given = || -> Result<(), GiveRefused> {
        let branch = || branch.clone();
        let _no_push = moving
            .given(host, port, path, &owner.tip)
            .ok_or_else(|| GiveRefused::BeingGiven { branch: branch() })?;
        let until = Instant::now() + settle;
        while moving.moves(host, port, path, &owner.tip) {
            if Instant::now() >= until {
                return Err(GiveRefused::InFlight { branch: branch() });
            }
            std::thread::sleep(LOOKS_AGAIN);
        }
        let now = facts(true);
        may_give(&now)?;
        // A push that was waited for moved it: the give is of what the log line says, or is not.
        if let Some(Head::Owned { tip }) = now.head
            && tip != owner.tip
        {
            return Err(GiveRefused::Moved {
                branch: branch(),
                recorded: owner.tip.clone(),
                now: tip,
            });
        }
        createdbranches::record_give(
            &config_root,
            &project_id,
            &to,
            &Given {
                by: route.giver.clone(),
                from: owner.chat.clone(),
            },
            &CreatedBranch {
                host: host.to_owned(),
                repo: path.to_owned(),
                repo_id: Some(repo_id),
                branch: branch(),
                tip: owner.tip.clone(),
                fast_forward_only: false,
            },
        )
        .map_err(|why| {
            tracing::warn!("purlis: a give was not recorded: {why}");
            GiveRefused::NotRecorded { branch: branch() }
        })
    };
    if let Err(why) = given() {
        branchgiving::end(root, &route.giver, &logged, false);
        return Err(why.into());
    }
    let (kept, said) = branchgiving::tell(held, &route.giver, &logged);
    if kept {
        branchgiving::end(root, &route.giver, &logged, true);
    } else {
        tracing::warn!("purlis: that a branch was given was not kept in the Inbox");
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_named_by_its_path_or_by_its_repo_and_piece() {
        for folder in [
            "app/parser-1a2b3c4d",
            "/p/workspaces/alpha/.worktrees/app/parser-1a2b3c4d",
            "app/parser-1a2b3c4d/",
        ] {
            assert_eq!(
                names_of(folder),
                Some(("app", "parser-1a2b3c4d")),
                "{folder}"
            );
        }
        for folder in ["", "parser", "../parser", "app/..", "/parser"] {
            assert_eq!(names_of(folder), None, "{folder}");
        }
    }
}
