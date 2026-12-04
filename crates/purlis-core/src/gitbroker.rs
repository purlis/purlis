// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A clone or a worktree a chat asks the app to make for it: **a brokered git action**
//! (ADR 0067 §2, #1335).
//!
//! A sandboxed chat may not write a clone's `.git/config`, its hooks, or the editor settings a
//! checkout carries (`.vscode/`, `.idea/`, `.claude/settings.json`), and `git clone` and
//! `git worktree add` write all of them. A branch folder's own git directory is in its clone's
//! `.git` too, so `purlis worktree update` and `push` are handed over the same way
//! ([`crate::pieceupdate`], qw387), for a chat standing in that folder or above it, and so is
//! `purlis worktree remove`, never forced, for a chat above the folder (#3879). So `purlis clone` and `purlis worktree add`, run in a
//! chat the app started, hand the work to the app over the chat's hook socket
//! ([`crate::hookwire::Ask::Git`]), and the app runs **the same core functions** the terminal's
//! commands run — [`crate::repocmd::clone::clone`] and [`crate::piececmd::add`] — so git is
//! hardened the one way it always is ([`crate::worktree::git`]). The chat's own writes to those
//! files stay denied.
//!
//! What the app takes from the ask is checked against its own record of the chat, never the
//! ask's word:
//! - **the workspace** must be one the chat already writes its ordinary files in: the chat
//!   stands at the project root, or inside that workspace ([`bound`]). The one exception is a
//!   workspace the ask itself makes (`purlis workspace create <name> <repo>…`,
//!   [`GitWork::Create`]): it must not be there yet, and is made by the brokered create's own
//!   rules before anything is cloned into it;
//! - **the clone's host** must be one the chat's sandbox may reach, where the chat runs
//!   sandboxed ([`hosts`]);
//! - **the piece log** credits the chat and the persona the app recorded for it;
//! - **no configuration the chat could have shaped names a program** (D-1335-7): every git
//!   call reads no global or system file ([`git::Isolated`]), and a repository whose own
//!   config defines a driver, a helper or an include is refused before any git runs in it
//!   ([`runs_a_program`]).

use std::path::{Path, PathBuf};

use crate::counts::plural;
use crate::hookwire::{Answer, GitAsk, GitWork};
use crate::pieces::Who;
use crate::repocmd::{self, Say};
use crate::worktree::git;

/// **A push refused for unsigned commits, kept as work waiting on signing** (#5630): the window
/// puts the setup in front of the person on the lane and in the chat, and the chat is told the
/// same in its answer. It never runs setup itself.
fn waits_on_signing(
    root: &Path,
    ws: &str,
    (repo, piece): (&str, &str),
    asker: &Asker,
    refused: crate::pieceupdate::UnsignedRefused,
    now: jiff::Timestamp,
) {
    let waiting = crate::signingsetup::retry::Waiting {
        ws: ws.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
        branch: refused.branch,
        kind: refused.kind,
        host: refused.host,
        path: refused.path,
        commit: refused.commit,
        chat_id: asker.id.clone(),
        at: now.as_second(),
        sent: false,
        why: None,
    };
    if let Err(why) = crate::signingsetup::retry::note_refused(root, waiting) {
        tracing::warn!("purlis: a push refused for unsigned commits was not kept: {why}");
    }
}

/// **Who is open, as the app reads it for a chat's prune** (A2.4, R-069): the chats whose
/// claims hold a folder, and where each open chat stands. A prune reads it again before each
/// folder's mark and at each check after it, so a chat that claims or enters a folder while
/// others go keeps it. Nothing is read for any other ask.
#[derive(Clone)]
pub enum Open {
    /// The app's own reading, as its sweeper reads who is open: from the session host where the
    /// project's chats run in one, else from the window.
    Reading(std::sync::Arc<dyn crate::sweep::sweeper::WhoIsOpen>),
    /// The asker's [`Asker::live`] alone, no chat standing in any folder: for a caller that
    /// knows no chat can stand in one, as a test's world.
    FromAsker,
    /// Not known: a prune keeps every folder (fail closed).
    NotKnown,
}

impl std::fmt::Debug for Open {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Reading(_) => "Reading",
            Self::FromAsker => "FromAsker",
            Self::NotKnown => "NotKnown",
        })
    }
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Reading(a), Self::Reading(b)) => {
                std::ptr::addr_eq(std::sync::Arc::as_ptr(a), std::sync::Arc::as_ptr(b))
            }
            (Self::FromAsker, Self::FromAsker) | (Self::NotKnown, Self::NotKnown) => true,
            _ => false,
        }
    }
}

impl Eq for Open {}

impl Open {
    /// Who is open now, for `asker`.
    pub fn read(&self, asker: &Asker) -> crate::dispatchplace::OpenChats {
        match self {
            Self::Reading(reading) => reading.open_chats(),
            Self::FromAsker => crate::dispatchplace::OpenChats {
                live: asker.live.clone(),
                ..crate::dispatchplace::OpenChats::nobody()
            },
            Self::NotKnown => crate::sweep::sweeper::not_known(),
        }
    }
}

/// What the app knows of the chat that asks: its own record, never the ask's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asker {
    /// The app's number for the chat.
    pub chat: u32,
    /// Where the chat stands.
    pub cwd: Option<PathBuf>,
    /// The persona the app started it as.
    pub persona: Option<String>,
    /// Whether it runs a harness. A shell tab is the operator's own and is never sandboxed.
    pub harnessed: bool,
    /// Whether a person started this run of it without the sandbox (ruling V78 a).
    pub unsandboxed: bool,
    /// **Who is open, as the app reads it for a chat's prune** (A2.4): read again before each
    /// folder's mark and at each check after it, never once for the whole prune.
    pub open: Open,
    /// **Whether the chat's sandbox, as its start compiled it, keeps the chat from writing
    /// anything in the project root's `.git`** ([`crate::sandbox::Confines::roots_git`]): only
    /// then does the app save or update the project for it. False for a chat with no sandbox,
    /// one in a project whose `.git` is not a folder, and one whose start this app did not
    /// compile.
    pub roots_git_held: bool,
    /// The paths the chat's sandbox keeps it from reading ([`crate::sandbox::Access::ReadWrite`]),
    /// as its start compiled them: a save the app makes for it stages nothing below them.
    pub unreadable: Vec<crate::sandbox::Denial>,
    /// The machine store the app holds, whose device id names the piece log (FD-25), as the
    /// window's own pieces are named (`worktrees::window`); `None` on a machine that keeps none.
    pub config: Option<PathBuf>,
    /// The chat's stable id (ADR 0066), which a branch folder's claim names its one live writer
    /// by (#3901); `None` for a chat that has none.
    pub id: Option<String>,
    /// The chats the app has, live or not yet back since a restart, as a branch folder's claim
    /// is judged against them (#3901); `None` where no app said, and a folder another chat
    /// holds is then refused.
    pub live: Option<Vec<crate::piececlaim::Live>>,
    /// The strictest `[policy]` along the chain that dispatched the chat, as the app's record of
    /// it keeps it ([`crate::reopen::HandedFrom::policy`]): what the app does for it runs no
    /// looser (Q308a, Q308b; the review of #7113). `None` for a chat no dispatch started.
    pub policy: Option<String>,
    /// **What the session host records of the chat**, which the project policy decides its acts
    /// in a branch folder by (M75-25, #7034; [`crate::policy::claimedfolder`]): the app's record
    /// of a chat it has open, and the app refuses a chat it has none of before any ask is run.
    pub decided_as: crate::policy::decide::ChatFacts,
}

/// **What a brokered act tells the policy of itself** (M75-25): the app runs the git
/// (`brokered`), with none of the repository's hooks (`skip-hooks`), never forced and never
/// amending. One value for the brokered commit, update and removal.
pub const BROKERED: crate::policy::decide::GitFacts = crate::policy::decide::GitFacts {
    force: false,
    skip_hooks: true,
    brokered: true,
    amend: false,
};

/// **The git facts of a plain git's claim** (M75-25): what the guard read of its line, for the
/// chat's own git, never the app's. `force` is false: a commit or an update rewrites no remote,
/// and a push's claim is not one the policy decides here ([`crate::policy::claimedfolder::action_of`]).
fn ask_facts(work: &GitWork) -> crate::policy::decide::GitFacts {
    let (amend, skip_hooks) = match work {
        GitWork::WorktreeClaim {
            amend, skip_hooks, ..
        } => (*amend, *skip_hooks),
        _ => (false, false),
    };
    crate::policy::decide::GitFacts {
        force: false,
        skip_hooks,
        brokered: false,
        amend,
    }
}

/// **The project policy's word on `asker`'s `act` in the branch folder `at`** (M75-25, #7034),
/// asked before the one-writer mutex is taken: what to record once it is, or the refusal.
pub(crate) fn judged_folder(
    root: &Path,
    asker: &Asker,
    at: &crate::worktree::Located,
    act: crate::piececlaim::Act,
    git: crate::policy::decide::GitFacts,
) -> Result<crate::policy::claimedfolder::Cleared, String> {
    use crate::policy::claimedfolder::{self, Asking};
    let asking = Asking {
        chat: asker.chat,
        id: asker.id.as_deref(),
        facts: &asker.decided_as,
    };
    claimedfolder::judge(root, &asking, at, act, git)
}

/// Runs `ask` for `asker` in the project at `root`, every git call reading `isolation`'s
/// configuration and nothing else, and answers every line it said with its exit status, or
/// why it was not run.
pub fn answer(
    root: &Path,
    asker: &Asker,
    ask: &GitAsk,
    isolation: &git::Isolated,
    now: jiff::Timestamp,
) -> Answer {
    answer_telling(root, asker, ask, isolation, now).answer
}

/// What the app makes of a chat's git ask ([`answer_telling`]): the answer the chat reads, and
/// what the person is needed for, if anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered {
    pub answer: Answer,
    /// **The need the person is told of** (#3877): only an update of the project root left for
    /// a reason no chat can settle ([`crate::planegit::Left::needs_the_person`]), which the
    /// app raises as a needs-you item naming the window's Update. Every other refusal is the
    /// chat's to retry, told in the answer alone.
    pub needs: Option<crate::state::Need>,
    /// **The commit a branch folder's push sent** (T1-41, Q277), where it went: what the app
    /// records as the chat's push, never a `HEAD` read after it.
    pub pushed: Option<String>,
}

impl From<Answer> for Answered {
    fn from(answer: Answer) -> Self {
        Self {
            answer,
            needs: None,
            pushed: None,
        }
    }
}

/// [`answer`], and what the person is needed for ([`Answered::needs`]).
pub fn answer_telling(
    root: &Path,
    asker: &Asker,
    ask: &GitAsk,
    isolation: &git::Isolated,
    now: jiff::Timestamp,
) -> Answered {
    git::isolated(isolation, || isolated_answer(root, asker, ask, now))
}

fn isolated_answer(root: &Path, asker: &Asker, ask: &GitAsk, now: jiff::Timestamp) -> Answered {
    let no = |why: String| Answered::from(Answer::No { why });
    let mut needs = None;
    let mut sent = None;
    // The guard's question before plain git writes a branch folder (#3931): no git runs, so
    // none of the checks below on where git would run is asked.
    if let GitWork::WorktreeClaim {
        repo, piece, act, ..
    } = &ask.work
    {
        let folder = crate::worktree::Located {
            workspace: ask.workspace.clone(),
            repo: repo.clone(),
            piece: piece.clone(),
        };
        // The first claim is recorded only for a branch folder of the chat's own workspace,
        // standing on disk (the review of #8010, F1): the names are the chat's own words. The
        // mutex answers every claim as it did.
        let recordable = bound(root, asker.cwd.as_deref(), &ask.workspace).is_ok()
            && a_branch_folder_there(root, &folder);
        let git = ask_facts(&ask.work);
        return Answered::from(claim(root, asker, &folder, *act, git, recordable, now));
    }
    // A workspace the ask makes is one no chat works in yet: the chat need only stand in the
    // project. Every other ask writes a workspace the chat already writes.
    let placed = match &ask.work {
        GitWork::Create { .. } => in_the_project(root, asker.cwd.as_deref()),
        // A branch folder's own git: the chat stands in it, or above it in its workspace.
        GitWork::WorktreeUpdate { repo, piece, .. }
        | GitWork::WorktreePush { repo, piece, .. }
        | GitWork::WorktreeDone { repo, piece }
        | GitWork::WorktreeAbandon { repo, piece, .. } => {
            bound(root, asker.cwd.as_deref(), &ask.workspace)
                .and_then(|()| at_or_above(root, asker.cwd.as_deref(), repo, piece))
        }
        // A branch folder of the chat's own workspace, from above it: never the one it stands
        // in, whose removal would take the chat's own folder from under it (#3879).
        GitWork::WorktreeRemove { repo, piece, .. } => {
            bound(root, asker.cwd.as_deref(), &ask.workspace)
                .and_then(|()| above(root, asker.cwd.as_deref(), repo, piece))
        }
        // Every finished folder of the chat's own workspace (ADR 0110), from wherever in it
        // the chat stands: the folder it stands in is kept ([`crate::prune::Asker::stands_in`]).
        GitWork::WorktreePrune { .. } => bound(root, asker.cwd.as_deref(), &ask.workspace),
        // The project root: only for the chat whose place it is.
        GitWork::RootUpdate {} => at_the_root(root, asker.cwd.as_deref()),
        // The project itself: any chat that stands in it.
        GitWork::RootSave { .. } => saved_from(root, asker.cwd.as_deref()),
        // A clone's own checkout: the chat stands in it, or above it in its workspace.
        GitWork::CloneUpdate { repo, .. } => bound(root, asker.cwd.as_deref(), &ask.workspace)
            .and_then(|()| at_or_above_clone(root, asker.cwd.as_deref(), &ask.workspace, repo)),
        _ => bound(root, asker.cwd.as_deref(), &ask.workspace),
    };
    if let Err(why) = placed {
        return no(why);
    }
    if matches!(ask.work, GitWork::RootSave { .. } | GitWork::RootUpdate {}) {
        // The app writes the project's git for a chat only where the chat cannot: elsewhere
        // the chat's own git does, as it does outside a chat.
        if !asker.roots_git_held || !crate::worktree::is_own_git_dir(&root.join(".git")) {
            return no(crate::hookwire::LEFT_TO_THE_CHAT.to_owned());
        }
        if let Err(why) = crate::worktree::git_files_refused(&root.join(".git")) {
            return no(why);
        }
    }
    let hosts = match hosts(root, asker) {
        Ok(hosts) => hosts,
        Err(why) => return no(why),
    };
    let mut checked = Vec::new();
    for repo in touched(root, &ask.workspace, &ask.work) {
        match checked_repo_for(&repo, reaches_for(root, &ask.work)) {
            Ok(found) => checked.push((repo, found)),
            Err(why) => return no(why),
        }
    }
    let mut lines = Vec::new();
    let mut say = |line: Say| lines.push(line);
    let code = match &ask.work {
        GitWork::Create { vision, repos } => match crate::brokered::create_workspace_at(
            root,
            &ask.workspace,
            vision.as_deref(),
            repos,
            hosts.as_deref(),
            now,
            &mut say,
        ) {
            Ok(code) => code,
            Err(why) => return no(why),
        },
        GitWork::Clone { repos } => repocmd::clone::clone(
            &repocmd::clone::Request {
                root,
                ws: &ask.workspace,
                repos,
                now,
                author: &crate::wscmd::ensure::author(),
                hosts: hosts.as_deref(),
                watch: None,
            },
            &mut say,
        ),
        GitWork::WorktreeUpdate { repo, piece, .. } | GitWork::WorktreePush { repo, piece, .. } => {
            let sandboxed = match commit::sandboxed(root, asker) {
                Ok(sandboxed) => sandboxed,
                Err(why) => return no(why),
            };
            let reach = crate::pieceupdate::Reach {
                hosts: hosts.as_deref(),
                sandboxed_at: asker.cwd.as_deref().filter(|_| sandboxed),
                for_a_chat: true,
            };
            let at = crate::pieceupdate::Piece {
                root,
                ws: &ask.workspace,
                repo,
                piece,
            };
            // One live writer per branch folder (#3901): a second chat is refused, naming the
            // chat that holds it; a chat writing in a folder nobody live holds takes it.
            let act = match &ask.work {
                GitWork::WorktreePush { .. } => crate::piececlaim::Act::Push,
                _ => crate::piececlaim::Act::Update,
            };
            let folder = crate::worktree::Located {
                workspace: ask.workspace.clone(),
                repo: repo.clone(),
                piece: piece.clone(),
            };
            // The project policy first (M75-25), then the mutex, which holds in every mode. The
            // app's git runs none of the repository's hooks, and its update never forces.
            let cleared = match judged_folder(root, asker, &folder, act, BROKERED) {
                Ok(cleared) => cleared,
                Err(why) => return no(why),
            };
            if let Err(why) =
                crate::piececlaim::take(root, &folder, &who(asker), asker.live.as_deref(), act, now)
            {
                return no(why);
            }
            cleared.record(root);
            let held = git::isolation().unwrap_or_default();
            let place = (ask.workspace.as_str(), repo.as_str(), piece.as_str());
            let reaches = reaches_for(root, &ask.work);
            let ran = in_a_checked_folder_for(root, place, &held, reaches, || match &ask.work {
                GitWork::WorktreeUpdate { step, .. } => {
                    crate::pieceupdate::update(&at, step, &reach, &mut say)
                }
                // `lease` is the `--force-with-lease` typed, which asks for nothing a plain
                // push does not (#3895).
                GitWork::WorktreePush { .. } => {
                    let (code, unsigned, pushed) =
                        crate::pieceupdate::push_sent(&at, &reach, &mut say);
                    sent = pushed;
                    if let Some(refused) = unsigned {
                        waits_on_signing(root, &ask.workspace, (repo, piece), asker, refused, now);
                    } else if code == 0 {
                        if let Some(config) = asker.config.as_deref() {
                            crate::pieceupdate::note_if_signed(&at, config);
                        }
                        crate::signingsetup::retry::note_pushed(
                            root,
                            &ask.workspace,
                            repo,
                            piece,
                            false,
                        );
                    }
                    code
                }
                _ => 1,
            });
            match ran {
                Ok(code) => code,
                Err(NotRun::Repo(why)) => return no(why),
                Err(NotRun::Folder(why)) => return no(why.to_string()),
            }
        }
        GitWork::WorktreeRemove {
            repo,
            piece,
            delete_branch,
        } => {
            // Never forced: the ask has no word for it. A folder holding an uncommitted change
            // or a commit no other ref reaches, its branch not landed by its files, is
            // refused, naming what would be lost, and a folder purlis cut for a task is
            // refused as it is from a terminal. And one live writer per branch folder (#3901):
            // a folder another live chat holds is not removed for this one, and a removal
            // ends the folder's claim.
            let folder = crate::worktree::Located {
                workspace: ask.workspace.clone(),
                repo: repo.clone(),
                piece: piece.clone(),
            };
            // A removal is the folder's `discard` (M75-25): the project policy decides it first,
            // so a folder another chat owns is not removed for this one where
            // `guards-git-claimed-folder` holds, and its owner record stands (Q339.9).
            if let Err(why) = judged_folder(
                root,
                asker,
                &folder,
                crate::piececlaim::Act::Remove,
                BROKERED,
            ) {
                return no(why);
            }
            let held = git::isolation().unwrap_or_default();
            let mut not_run = None;
            let mut not_marked = None;
            let removed = crate::piececlaim::removing(
                root,
                &folder,
                &who(asker),
                crate::piececlaim::Judged::ByAChat(asker.live.as_deref()),
                // Its mark is taken inside, once the folder is held: none is its own yet.
                None,
                now,
                || {
                    let ran = in_a_checked_folder(root, &ask.workspace, repo, piece, &held, || {
                        // Marked before git runs, as the terminal's is (B-11, R-060), inside the
                        // checked folder so its reads are pinned too: a state that will not take
                        // the mark, or a folder being removed already, refuses it. Its end
                        // writes its Removed line.
                        let marking = match crate::prune::mark_removal(
                            root,
                            &crate::sweep::Folder {
                                ws: ask.workspace.clone(),
                                repo: repo.clone(),
                                piece: piece.clone(),
                            },
                            *delete_branch,
                            false,
                            &who(asker),
                            now,
                        ) {
                            Ok(marking) => marking,
                            Err(why) => {
                                not_marked = Some(why);
                                return 1;
                            }
                        };
                        let mut remove = || {
                            crate::piececmd::remove_for_a_chat(
                                root,
                                &ask.workspace,
                                repo,
                                piece,
                                *delete_branch,
                                crate::finished::Forge::asking(
                                    &crate::finished::merged::of_the_plane(
                                        root,
                                        &ask.workspace,
                                        &crate::forge::Caller::command(),
                                    ),
                                ),
                                &mut say,
                            )
                        };
                        // What git ignores there goes with the folder: refused, named (#3879),
                        // with every other reason it is kept (#4500). A branch it deletes is
                        // kept under the mark's hidden ref.
                        let code = match &marking {
                            Some(marking) => match marking.removing(now, remove) {
                                Ok(code) => code,
                                Err(why) => {
                                    not_marked = Some(why.to_string());
                                    1
                                }
                            },
                            None => remove(),
                        };
                        if let Some(marking) = marking
                            && let Err(why) = marking.ended(root, code == 0, now)
                        {
                            tracing::warn!(
                                "purlis: the end of a chat's removal was not recorded: {why}"
                            );
                        }
                        code
                    });
                    match ran {
                        Ok(code) => code,
                        Err(NotRun::Repo(why)) => {
                            not_run = Some(why);
                            1
                        }
                        Err(NotRun::Folder(why)) => {
                            not_run = Some(why.to_string());
                            1
                        }
                    }
                },
            );
            if let Some(why) = not_marked {
                return no(crate::prune::refused_for_records(&why));
            }
            match (removed, not_run) {
                (_, Some(why)) | (Err(why), _) => return no(why),
                (Ok(code), None) => code,
            }
        }
        // Never forced: a folder that is not finished is kept, and why is said (ADR 0110). A
        // place that cannot be read is refused: whether it is a folder the prune would take
        // cannot be told.
        // Each folder's git runs in its checked clone and folder, and each removal is held to
        // its claim, as a chat's own removal is.
        GitWork::WorktreePrune {
            repo,
            dry_run,
            keep_branches,
        } => {
            let Some(cwd) = asker
                .cwd
                .as_deref()
                .filter(|cwd| std::fs::canonicalize(cwd).is_ok())
            else {
                return no(
                    "the app could not place where this chat stands, so it will not \
                           prune branch folders for it"
                        .to_owned(),
                );
            };
            let standing_in =
                crate::worktree::locate(root, cwd).map(|at| crate::finished::Folder {
                    repo: at.repo,
                    piece: at.piece,
                });
            // Recorded as the terminal's prune is: a state that cannot be written refuses it
            // (B-11). Its own lines are A2.2's and A2.4's.
            let records = match crate::prune::records_for(root, false, *dry_run, now) {
                Ok(records) => records,
                Err(why) => return no(crate::prune::refused_for_records(&why)),
            };
            // Who is open, read again before each folder's mark and at each check after it.
            let open = || asker.open.read(asker);
            crate::prune::prune(
                &crate::prune::Asked {
                    ws: &ask.workspace,
                    repo: repo.as_deref(),
                    dry_run: *dry_run,
                    keep_branches: *keep_branches,
                    forge: crate::finished::Forge::asking(&crate::finished::merged::of_the_plane(
                        root,
                        &ask.workspace,
                        &crate::forge::Caller::command(),
                    )),
                    open: &open,
                    records: &*records,
                },
                &crate::prune::Asker {
                    who: &who(asker),
                    live: asker.live.as_deref(),
                    brokered: true,
                    stands_in: standing_in.as_ref(),
                },
                root,
                now,
                &mut say,
            )
        }
        // The piece log a sandboxed chat may not write (#8357), written for it only where the
        // folder's claim lets it: a folder another live chat holds is refused, naming it. The
        // folder is read in its checked clone, as the chat's other branch folder asks are.
        GitWork::WorktreeDone { repo, piece } | GitWork::WorktreeAbandon { repo, piece, .. } => {
            let what = match &ask.work {
                GitWork::WorktreeAbandon { reason, .. } => {
                    crate::pieces::Declaration::Abandoned { reason }
                }
                _ => crate::pieces::Declaration::Done,
            };
            let folder = crate::worktree::Located {
                workspace: ask.workspace.clone(),
                repo: repo.clone(),
                piece: piece.clone(),
            };
            let held = git::isolation().unwrap_or_default();
            let ran = in_a_checked_folder(root, &ask.workspace, repo, piece, &held, || {
                crate::piececlaim::declaring(
                    root,
                    &folder,
                    &who(asker),
                    asker.live.as_deref(),
                    || crate::piececmd::declare_at(root, &folder, what, &who(asker), now, &mut say),
                )
            });
            let code = match ran {
                Ok(Ok(code)) => code,
                Ok(Err(why)) | Err(NotRun::Repo(why)) => return no(why),
                Err(NotRun::Folder(why)) => return no(why.to_string()),
            };
            // The chat's own `done` (Q339.9), once its line is in the piece log: its owner
            // record of the folder ends, and no other chat's. An abandon ends nothing. A record
            // that could not be ended is said, and the declaration stands.
            if code == 0
                && matches!(ask.work, GitWork::WorktreeDone { .. })
                && let Answer::No { why } = done(root, asker, &folder)
            {
                say(Say::Warn(why.into()));
            }
            code
        }
        // Answered before anything above was asked ([`claim`]), and never reaches here.
        GitWork::WorktreeClaim { .. } => unreachable!("a claim is answered before any check"),
        GitWork::RootUpdate {} => {
            // Placed at the root above, so its own folder is the root.
            let chat_dir = asker.cwd.as_deref().unwrap_or(root);
            let updated = crate::planegit::update_for_a_chat(root, chat_dir, &mut say);
            let request = crate::forge::request_words_of(root, root).request_noun();
            let said = updated.said(request);
            if let crate::planegit::Updated::Left(left) = &updated {
                needs = left
                    .needs_the_person()
                    .then_some(crate::state::Need::RootUpdateRefused);
                say(Say::Fail(said.into()));
                1
            } else {
                say(Say::Done(said.into()));
                0
            }
        }
        GitWork::RootSave {
            message,
            sign,
            no_push,
            pull,
        } => {
            // A save for a chat brings nothing of the remote's in: the chat's update does, as
            // judged for that chat. So `--pull` is refused before anything is staged.
            if *pull {
                // In a mode that saves through a pull request the update is the person's
                // (#3831), so the refusal also reaches their Inbox, as the update's does.
                let by_request = crate::planesave::Settings::read(root)
                    .plane
                    .mode
                    .value
                    .is_some_and(crate::planesave::Mode::opens_a_pr);
                if by_request {
                    needs = Some(crate::state::Need::RootUpdateRefused);
                    say(Say::Fail(SAVE_PULL_FOR_A_CHAT_BY_REQUEST.into()));
                } else {
                    say(Say::Fail(SAVE_PULL_FOR_A_CHAT.into()));
                }
                1
            } else {
                // The chat's own trailers, from the app's record of the chat that asked.
                let provenance = crate::provenance::Provenance::of_the_chat_the_app_commits_for(
                    root, asker.chat,
                );
                // The trailers are the app's to write: lines of the chat's message spelled as
                // one are left out.
                let message = message.as_deref().map(without_trailers);
                crate::planegit::save_keeping_out(
                    &crate::planegit::Request {
                        root,
                        message: message.as_deref(),
                        // Never signed for a chat ([`crate::planegit::SIGN_LEFT_FOR_A_CHAT`]).
                        sign: *sign,
                        no_push: *no_push,
                        cwd: asker.cwd.as_deref().unwrap_or(root),
                        provenance: provenance.as_ref(),
                        for_a_chat: true,
                    },
                    &unread_below(root, &asker.unreadable),
                    &mut say,
                )
            }
        }
        GitWork::CloneUpdate { repo, step } => {
            let sandboxed = match commit::sandboxed(root, asker) {
                Ok(sandboxed) => sandboxed,
                Err(why) => return no(why),
            };
            let reach = crate::pieceupdate::Reach {
                hosts: hosts.as_deref(),
                sandboxed_at: asker.cwd.as_deref().filter(|_| sandboxed),
                for_a_chat: true,
            };
            let at = crate::pieceupdate::CloneAt {
                root,
                ws: &ask.workspace,
                repo,
            };
            let held = git::isolation().unwrap_or_default();
            match in_a_checked_clone(root, &ask.workspace, repo, &held, || {
                crate::pieceupdate::update_clone(&at, step, &reach, &mut say)
            }) {
                Ok(code) => code,
                Err(why) => return no(why),
            }
        }
        GitWork::WorktreeAdd {
            repo,
            piece,
            branch,
        }
        | GitWork::WorktreeCut {
            repo,
            piece,
            branch,
            ..
        } => {
            // An ask with no base word is an older command's, which cut from the clone's HEAD.
            let base = match &ask.work {
                GitWork::WorktreeCut { base, .. } => base.as_deref(),
                _ => Some(crate::piececmd::HEAD),
            };
            // For a sandboxed chat (qw387): the cut is judged as the chat's own checkout of its
            // start would be.
            let sandboxed = match commit::sandboxed(root, asker) {
                Ok(sandboxed) => sandboxed,
                Err(why) => return no(why),
            };
            // **Every remote of the clone is fetched before a chat's cut**, `--base HEAD` too
            // (#8356): the remote-tracking branches a cut may start from are the app's own
            // fetch's, and a cut may not take a branch name a remote has, which only a fresh
            // fetch shows. Only where every fetch ran and succeeded is the cut's name one the
            // chat originated, and its claim says so. A sandboxed chat's cut from a remote base
            // still needs that base's remote, and is refused without it (qw387); any other
            // failed fetch cuts the folder all the same, with no such claim.
            let needs_base = sandboxed && base != Some(crate::piececmd::HEAD);
            let originated = match crate::worktree::clone_dir(root, &ask.workspace, repo) {
                Ok(clone) => match fetched_for_a_cut(
                    root,
                    &clone,
                    base.unwrap_or("HEAD"),
                    needs_base,
                    hosts.as_deref(),
                ) {
                    Ok(every) => every,
                    Err(why) => return no(format!("{why}. Nothing was cut")),
                },
                Err(_) => false,
            };
            let judged = |clone: &Path, start: &str, folder: &Path| {
                crate::cloneupdate::judged_cut(clone, start, folder, root, asker.cwd.as_deref())
                    .map_or(Ok(()), Err)
            };
            let vet: Option<crate::worktree::Vet<'_>> = sandboxed.then_some(&judged);
            let add = |say: &mut dyn FnMut(Say)| {
                let cut = if originated {
                    crate::piececmd::add_for_a_chat
                } else {
                    crate::piececmd::add
                };
                cut(
                    root,
                    &ask.workspace,
                    repo,
                    piece,
                    branch.as_deref(),
                    base,
                    vet,
                    hosts.as_deref(),
                    &who(asker),
                    now,
                    say,
                )
            };
            // The clone's git calls are given the git directory the check resolved, so the
            // worktree is cut from the repository that was checked (D-1335-9) — that very
            // directory, compared again before every call and once after (#1415).
            let code = match (git::isolation(), checked.first()) {
                (Some(held), Some((tree, found))) => cut_pinned(&held, tree, found, &mut say, add),
                _ => add(&mut say),
            };
            // Cut by git that read none of your config, so it ran no filter of yours (#1413):
            // a checkout whose .gitattributes asks for one, Git LFS above all, holds what is
            // stored, and the answer says so.
            if code == 0
                && let Ok(folder) = crate::worktree::path_for(root, &ask.workspace, repo, piece)
            {
                let at = folder
                    .strip_prefix(root)
                    .unwrap_or(&folder)
                    .display()
                    .to_string();
                for note in repocmd::unread::filter_notes(&folder, piece, &at) {
                    say(Say::Warn(note.into()));
                }
            }
            code
        }
    };
    Answered {
        answer: Answer::Said {
            lines: fitted(lines, SAID_AT_MOST),
            code,
        },
        needs,
        pushed: sent.filter(|_| code == 0),
    }
}

/// **Fetches every remote of the clone at `clone` before a chat's cut from `base`** (#8356), and
/// whether every one was fetched: no where the clone has no remote, its remotes could not be
/// listed, one has a name git could read as an option, or a fetch failed. Where `needs_base`,
/// the remote `base` follows is fetched first, and its failure is the refusal.
fn fetched_for_a_cut(
    root: &Path,
    clone: &Path,
    base: &str,
    needs_base: bool,
    hosts: Option<&[String]>,
) -> Result<bool, String> {
    let needed = needs_base
        .then(|| crate::pieceupdate::remote_of(clone, base))
        .flatten();
    if let Some(remote) = &needed {
        crate::repocmd::sync::fetch_remote(root, clone, remote, hosts)?;
    }
    let listed = match git::run(clone, &["remote"], git::READ) {
        Ok(listed) if listed.ok() => listed,
        _ => return Ok(false),
    };
    let remotes: Vec<&str> = listed
        .out
        .lines()
        .map(str::trim)
        .filter(|remote| !remote.is_empty())
        .collect();
    let mut every = !remotes.is_empty();
    for remote in remotes {
        if needed.as_deref() == Some(remote) {
            continue;
        }
        // The clone's config is one a chat may write: a name git would read as an option is
        // never handed to it, and nothing proved the cut's name free there.
        every &= !remote.starts_with('-')
            && crate::repocmd::sync::fetch_remote(root, clone, remote, hosts).is_ok();
    }
    Ok(every)
}

/// Runs `then` in the clone of `repo` in workspace `ws` **as a brokered git action is run**,
/// for work the app does there on its own account and not on a chat's ask (#1453): the
/// worktree it cuts for a persona chat a dispatch starts, and that worktree's removal.
///
/// The chat that will work there, or did, could have shaped the repository, so the two rules a
/// chat's own ask is held to hold here: every git call reads `isolation`'s configuration and
/// no global or system file, and a repository whose own config names a program is refused
/// before any git runs in it ([`runs_a_program`]), with the calls pinned to the git directory
/// that was checked. Nothing here reads an ask: which clone it is, is the app's to say.
pub fn in_a_checked_clone<T>(
    root: &Path,
    ws: &str,
    repo: &str,
    isolation: &git::Isolated,
    then: impl FnOnce() -> T,
) -> Result<T, String> {
    in_a_checked_clone_for(
        root,
        ws,
        repo,
        isolation,
        Reaches::Network { root: Some(root) },
        then,
    )
}

/// [`in_a_checked_clone`] for git that reaches `reaches`.
pub fn in_a_checked_clone_for<T>(
    root: &Path,
    ws: &str,
    repo: &str,
    isolation: &git::Isolated,
    reaches: Reaches<'_>,
    then: impl FnOnce() -> T,
) -> Result<T, String> {
    let isolation = &reaching(isolation, reaches);
    if !crate::contain::workspace_name_ok(ws) {
        return Err(format!(
            "'{}' cannot name a workspace",
            crate::shown::short(ws)
        ));
    }
    if !crate::contain::repo_name_ok(repo) {
        return Err(format!(
            "'{}' cannot name a repo",
            crate::shown::short(repo)
        ));
    }
    let clone = crate::repofolder::folder(root, ws, repo).map_err(|why| why.to_string())?;
    git::isolated(isolation, || {
        let found = checked_repo_for(&clone, reaches)?;
        Ok(git::isolated(
            &isolation.pinned_as(&clone, &found.git_dir, found.id),
            then,
        ))
    })
}

/// `isolation` as git that reaches `reaches` runs under: with every credential helper reset
/// where it reaches this machine alone (#8538).
fn reaching(isolation: &git::Isolated, reaches: Reaches<'_>) -> git::Isolated {
    match reaches {
        Reaches::Local => isolation.clone().without_credential_helpers(),
        Reaches::Network { .. } => isolation.clone(),
    }
}

/// Why [`in_a_checked_folder`] ran nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRun {
    /// The clone is not one the brokered route runs git in ([`in_a_checked_clone`]'s sentence).
    Repo(String),
    /// The branch's folder does not name the git directory the clone keeps for it.
    Folder(crate::worktree::pointer::NotItsFolder),
}

/// [`in_a_checked_clone`] for work that also runs git **in the folder of `piece`**, a branch
/// cut from that clone: what the folder holds, whether its branch is merged, its removal.
///
/// The folder is where a chat wrote, so which repository it belongs to is not read from it.
/// Its git directory is derived from the clone that was just checked and the piece's name, the
/// folder is checked to name exactly that directory
/// ([`crate::worktree::pointer::verified`]), and every call run in the folder is pinned to it
/// beside the clone's own pin (D-1453-27). A folder that names anything else is
/// [`NotRun::Folder`], and no git runs in it or for it. A folder that is not there has nothing
/// to check and gets no pin: no call can run in it.
pub fn in_a_checked_folder<T>(
    root: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    isolation: &git::Isolated,
    then: impl FnOnce() -> T,
) -> Result<T, NotRun> {
    in_a_checked_folder_for(
        root,
        (ws, repo, piece),
        isolation,
        Reaches::Network { root: Some(root) },
        then,
    )
}

/// [`in_a_checked_folder`] for git that reaches `reaches`: with [`Reaches::Local`], a clone's
/// own credential helpers are not refused, and every call is run with them reset.
pub fn in_a_checked_folder_for<T>(
    root: &Path,
    (ws, repo, piece): (&str, &str, &str),
    isolation: &git::Isolated,
    reaches: Reaches<'_>,
    then: impl FnOnce() -> T,
) -> Result<T, NotRun> {
    let isolation = &reaching(isolation, reaches);
    let folder = crate::worktree::path_for(root, ws, repo, piece)
        .map_err(|refusal| NotRun::Repo(refusal.to_string()))?;
    let clone = crate::repofolder::folder(root, ws, repo)
        .map_err(|refused| NotRun::Repo(refused.to_string()))?;
    git::isolated(isolation, || {
        let found = checked_repo_for(&clone, reaches).map_err(NotRun::Repo)?;
        let git_dir = found.git_dir;
        let mut held = isolation.pinned_as(&clone, &git_dir, found.id);
        if folder.symlink_metadata().is_ok() {
            let own = crate::worktree::pointer::verified(&git_dir, &folder, piece)
                .map_err(NotRun::Folder)?;
            held = held.pinned(&folder, &own);
        }
        Ok(git::isolated(&held, then))
    })
}

/// Whether `workspace` is one a chat standing at `cwd` already writes its ordinary files in:
/// the chat stands at the project root, which writes every workspace, or inside `workspace`
/// itself (D-3). Anything else is refused with a sentence.
pub fn bound(root: &Path, cwd: Option<&Path>, workspace: &str) -> Result<(), String> {
    let Some(cwd) = cwd else {
        return Err(
            "the app has no record of where this chat stands, so it will not write a workspace \
             for it"
                .to_owned(),
        );
    };
    match crate::active::workspace_of_tree(root, cwd) {
        Some(own) if own == workspace => Ok(()),
        Some(own) => Err(format!(
            "this chat works in workspace '{own}', so the app will not write workspace \
             '{workspace}' for it. Run the command from a chat in '{workspace}', or at the \
             project root"
        )),
        None if same_dir(root, cwd) => Ok(()),
        None => Err(format!(
            "this chat stands outside the project's workspaces, so the app will not write \
             workspace '{workspace}' for it. Run the command from a chat in '{workspace}', or \
             at the project root"
        )),
    }
}

/// Whether a chat standing at `cwd` may ask for the branch folder `<repo>/<piece>`'s own git
/// (qw387): it stands in that folder, or above branch folders in their workspace or the
/// project; never in another branch folder. As the brokered commit holds a chat to the folder
/// it stands in, or one below it.
pub fn at_or_above(root: &Path, cwd: Option<&Path>, repo: &str, piece: &str) -> Result<(), String> {
    let Some(cwd) = cwd else {
        return Err(
            "the app has no record of where this chat stands, so it will not run git for it"
                .to_owned(),
        );
    };
    match crate::worktree::locate(root, cwd) {
        Some(here) if here.repo != repo || here.piece != piece => Err(format!(
            "this chat stands in branch folder {} · {}, so the app will not run git in {repo} · \
             {piece} for it",
            here.repo, here.piece
        )),
        _ => Ok(()),
    }
}

/// Whether a chat standing at `cwd` may ask for the branch folder `<repo>/<piece>` to be
/// removed (#3879): [`at_or_above`], and never from inside that folder, which would go from
/// under the chat. A place that cannot be read is refused.
pub fn above(root: &Path, cwd: Option<&Path>, repo: &str, piece: &str) -> Result<(), String> {
    at_or_above(root, cwd, repo, piece)?;
    // A place that cannot be read is refused: whether it is the folder itself cannot be told.
    let Some(cwd) = cwd.filter(|cwd| std::fs::canonicalize(cwd).is_ok()) else {
        return Err(format!(
            "the app could not place where this chat stands, so it will not remove branch \
             folder {repo} · {piece} for it"
        ));
    };
    match crate::worktree::locate(root, cwd) {
        Some(_) => Err(format!(
            "this chat stands in branch folder {repo} · {piece}, so the app will not remove it \
             for it: removing it would take the folder this chat works in. The chat that cut \
             it, or any chat opened in the workspace's folder, removes it from there with \
             `purlis worktree remove {repo} {piece}` or the worktree_remove tool; or the \
             person, from the window: Remove folder {piece} in {repo}, in the palette"
        )),
        None => Ok(()),
    }
}

/// Whether a chat standing at `cwd` stands at the project root itself (#3831): the one chat
/// whose place the root's working tree is. Anything else, or a place that cannot be read, is
/// refused.
pub fn at_the_root(root: &Path, cwd: Option<&Path>) -> Result<(), String> {
    match cwd {
        Some(cwd) if same_dir(root, cwd) => Ok(()),
        _ => Err(
            "this chat does not stand at the project root, so the app will not update the \
             project for it: `purlis worktree update` in a workspace's clone or branch folder \
             updates that folder"
                .to_owned(),
        ),
    }
}

/// Whether a chat standing at `cwd` may have the app save the project at `root` for it: it
/// stands at the root or anywhere below it.
pub fn saved_from(root: &Path, cwd: Option<&Path>) -> Result<(), String> {
    let Some(cwd) = cwd else {
        return Err(
            "the app has no record of where this chat stands, so it will not save the project \
             for it"
                .to_owned(),
        );
    };
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if real(cwd).starts_with(real(root)) {
        Ok(())
    } else {
        Err(
            "this chat stands outside the project, so the app will not save it for it: run \
             `purlis save` from a chat in the project"
                .to_owned(),
        )
    }
}

/// The trailers the app writes on a commit it makes for a chat ([`crate::provenance`]), and the
/// one a harness adds: a line of a chat's message that starts with one of them, in any case, is
/// not the chat's to write.
const TRAILERS_THE_APP_WRITES: [&str; 5] = [
    "purlis-chat",
    "purlis-persona",
    "purlis-change",
    "co-authored-by",
    "assisted-by",
];

/// `message` without its lines spelled as a trailer the app writes ([`TRAILERS_THE_APP_WRITES`]):
/// the token before the first `:`, with any spaces or tabs around it, read the way git reads a
/// trailer's ([`crate::provenance`]) and in any case.
pub fn without_trailers(message: &str) -> String {
    message
        .lines()
        .filter(|line| {
            let Some((token, _)) = line.split_once(':') else {
                return true;
            };
            let token = token.trim();
            !TRAILERS_THE_APP_WRITES
                .iter()
                .any(|trailer| token.eq_ignore_ascii_case(trailer))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a chat's `purlis save --pull` is told: a save for a chat brings nothing in.
pub const SAVE_PULL_FOR_A_CHAT: &str = "Not saved: a save the app makes for a chat brings \
     nothing of the remote's in. Run `purlis worktree update` first, then `purlis save` without \
     --pull.";

/// [`SAVE_PULL_FOR_A_CHAT`] where the project saves through a pull request: a chat's own update
/// is refused there (#3831), so the way on is the person's Update in the window.
pub const SAVE_PULL_FOR_A_CHAT_BY_REQUEST: &str = "Not saved: a save the app makes for a chat \
     brings nothing of the remote's in, and this project saves through a pull request, so the \
     person brings it up to date. Ask them to use Update in the window, then run `purlis save` \
     without --pull.";

/// The paths below `root` of `unreadable`, relative to it with `/` between their parts: what a
/// save the app makes for a chat leaves unstaged. Each is held whole, whatever its reach.
pub fn unread_below(root: &Path, unreadable: &[crate::sandbox::Denial]) -> Vec<(String, bool)> {
    let real_root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut out: Vec<(String, bool)> = unreadable
        .iter()
        .filter(|denial| denial.access == crate::sandbox::Access::ReadWrite)
        .filter_map(|denial| {
            let below = denial
                .path
                .strip_prefix(root)
                .or_else(|_| denial.path.strip_prefix(&real_root))
                .ok()?;
            let parts: Vec<String> = below
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect();
            (!parts.is_empty()).then(|| (parts.join("/"), denial.any_case))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether a chat standing at `cwd` stands in clone `repo` of workspace `ws`, or above it: at
/// the project root or the workspace's own folder (#3831). A chat in a branch folder, or in
/// another folder of the workspace, is refused: the app updates the clone a chat works in.
pub fn at_or_above_clone(
    root: &Path,
    cwd: Option<&Path>,
    ws: &str,
    repo: &str,
) -> Result<(), String> {
    let Some(cwd) = cwd else {
        return Err(
            "the app has no record of where this chat stands, so it will not run git for it"
                .to_owned(),
        );
    };
    if let Some(here) = crate::worktree::locate(root, cwd) {
        return Err(format!(
            "this chat stands in branch folder {} · {}, so the app will not update clone {repo} \
             for it: `purlis worktree update` there brings that folder up instead",
            here.repo, here.piece
        ));
    }
    let unplaced = || {
        format!(
            "the app could not place where this chat stands in workspace '{}', so it will not \
             update clone {repo} for it",
            crate::shown::short(ws)
        )
    };
    let (Ok(project), Ok(workspace), Ok(here)) = (
        std::fs::canonicalize(root),
        std::fs::canonicalize(root.join("workspaces").join(ws)),
        std::fs::canonicalize(cwd),
    ) else {
        return Err(unplaced());
    };
    // At the project root: above every clone.
    if here == project {
        return Ok(());
    }
    let Ok(below) = here.strip_prefix(&workspace) else {
        return Err(format!(
            "this chat stands outside workspace '{}', so the app will not update clone {repo} \
             for it",
            crate::shown::short(ws)
        ));
    };
    match below.components().next() {
        // The workspace's own folder: above its clones.
        None => Ok(()),
        Some(first) if first.as_os_str() == repo => Ok(()),
        Some(first) => Err(format!(
            "this chat stands in {}, so the app will not update clone {repo} for it",
            crate::shown::short(&first.as_os_str().to_string_lossy())
        )),
    }
}

/// Whether a chat standing at `cwd` stands in the project at `root`: at its root, or in one of
/// its workspaces. Where a chat may ask for a workspace to be made (qw387).
pub fn in_the_project(root: &Path, cwd: Option<&Path>) -> Result<(), String> {
    let Some(cwd) = cwd else {
        return Err(
            "the app has no record of where this chat stands, so it will not make a workspace \
             for it"
                .to_owned(),
        );
    };
    if crate::active::workspace_of_tree(root, cwd).is_some() || same_dir(root, cwd) {
        Ok(())
    } else {
        Err(
            "this chat stands outside the project's workspaces, so the app will not make a \
             workspace for it. Run the command from a chat in the project"
                .to_owned(),
        )
    }
}

/// The hosts a clone made for `asker` may reach: its sandbox's egress where it runs sandboxed
/// (D-5), or `None`, no limit, where it does not — a shell tab, a chat a person started without
/// the sandbox, or a project where none is in force. A `charter.toml` that cannot be read
/// may turn it on, so it refuses rather than reading as no limit.
pub fn hosts(root: &Path, asker: &Asker) -> Result<Option<Vec<String>>, String> {
    if !asker.harnessed || asker.unsandboxed {
        return Ok(None);
    }
    sandboxed_hosts(root)
}

/// The hosts a chat started under the project's sandbox may reach, or `None` where no sandbox
/// is in force: [`hosts`] for a chat that carries no opt-out, as a dispatched persona chat
/// never does (#3903, [`crate::dispatchplace::cut`]).
pub fn sandboxed_hosts(root: &Path) -> Result<Option<Vec<String>>, String> {
    let plane = crate::sandbox::Plane::read(root);
    if plane.unreadable() {
        return Err(crate::sandbox::NotStarted::PlaneUnreadable.to_string());
    }
    // An administrator's policy holds a clone's egress as it holds the chat's (#1343).
    let locks = crate::sandbox::policy::Locks::of(root);
    Ok(plane
        .in_force(&locks)
        .map(|policy| crate::sandbox::hosts(&locks.presets(&policy.egress), &plane, &locks)))
}

/// Who the piece log credits: the chat, by the app's number for it and its stable id (#3901),
/// and its persona (D-4).
pub fn who(asker: &Asker) -> Who {
    Who::here(
        asker.config.as_deref(),
        Some(asker.chat.to_string()),
        asker.persona.clone(),
    )
    .for_chat(asker.id.clone())
}

/// The most an answer's lines may take as JSON, under the 64 KiB an asker reads one answer in
/// (`hookwire::Asking::ask`), with room for the rest of the line.
pub const SAID_AT_MOST: usize = 56 * 1024;

/// The longest one line is kept, in characters, when the lines would not fit whole.
const A_LINE_AT_MOST: usize = 2000;

/// `lines`, cut to fit `budget` bytes of JSON: whole when they fit; otherwise each line held to
/// [`A_LINE_AT_MOST`] characters, then the last ones dropped for one warning that says how many.
/// A clone of many repos whose git said a great deal still answers, rather than an answer too
/// long for the asker to read reading as no answer at all.
pub fn fitted(lines: Vec<Say>, budget: usize) -> Vec<Say> {
    let size = |lines: &[Say]| serde_json::to_vec(lines).map_or(usize::MAX, |json| json.len());
    if size(&lines) <= budget {
        return lines;
    }
    let mut kept: Vec<Say> = lines.into_iter().map(shortened).collect();
    let mut cut = 0;
    let note = |cut: usize| {
        Say::Warn(
            format!(
                "{} more {} cut here to fit the app's answer; the app's log has the run",
                cut,
                plural(cut, "line was", "lines were")
            )
            .into(),
        )
    };
    while !kept.is_empty() && size(&[kept.as_slice(), &[note(cut + 1)]].concat()) > budget {
        kept.pop();
        cut += 1;
    }
    if cut > 0 {
        kept.push(note(cut));
    }
    kept
}

fn shortened(line: Say) -> Say {
    let cut = |text: String| {
        if text.chars().count() <= A_LINE_AT_MOST {
            text
        } else {
            let mut short: String = text.chars().take(A_LINE_AT_MOST).collect();
            short.push_str(" …");
            short
        }
    };
    match line {
        Say::Info(text) => Say::Info(text.shortened(A_LINE_AT_MOST)),
        Say::Done(text) => Say::Done(text.shortened(A_LINE_AT_MOST)),
        Say::Warn(text) => Say::Warn(text.shortened(A_LINE_AT_MOST)),
        Say::Fail(text) => Say::Fail(text.shortened(A_LINE_AT_MOST)),
        Say::Plain(text) => Say::Plain(text.shortened(A_LINE_AT_MOST)),
        Say::Out(text) => Say::Out(cut(text)),
    }
}

/// What the git `work` runs reaches (#8538): a branch folder's rebase or merge gone on with or
/// put back fetches nothing, and reaches this machine alone; everything else may reach a network.
fn reaches_for<'a>(root: &'a Path, work: &GitWork) -> Reaches<'a> {
    match work {
        GitWork::WorktreeUpdate {
            step: crate::hookwire::UpdateStep::Continue | crate::hookwire::UpdateStep::Abort,
            ..
        } => Reaches::Local,
        _ => Reaches::Network { root: Some(root) },
    }
}

/// The repositories the work runs git in that are there before it starts: for a worktree,
/// the clone it is cut from; for a clone, every clone of the workspace, which a clone wires
/// (and an asked repo that is already cloned). A clone made by this call is new, and git
/// writes its config.
fn touched(root: &Path, ws: &str, work: &GitWork) -> Vec<PathBuf> {
    match work {
        GitWork::WorktreeAdd { repo, .. }
        | GitWork::WorktreeCut { repo, .. }
        | GitWork::WorktreeUpdate { repo, .. }
        | GitWork::WorktreePush { repo, .. }
        | GitWork::WorktreeRemove { repo, .. }
        | GitWork::WorktreeDone { repo, .. }
        | GitWork::WorktreeAbandon { repo, .. }
        | GitWork::CloneUpdate { repo, .. } => {
            if crate::contain::workspace_name_ok(ws) {
                // `piececmd::add` refuses a name `folder` refuses before git runs.
                crate::repofolder::folder(root, ws, repo)
                    .map(|clone| vec![clone])
                    .unwrap_or_default()
            } else {
                Vec::new()
            }
        }
        GitWork::Clone { .. } => crate::repos::clones(root, ws)
            .map(|found| found.repos.into_iter().map(|repo| repo.path).collect())
            .unwrap_or_default(),
        // Every clone of the workspace, or the one named.
        GitWork::WorktreePrune { repo, .. } => crate::repos::clones(root, ws)
            .map(|found| {
                found
                    .repos
                    .into_iter()
                    .filter(|clone| repo.as_deref().is_none_or(|named| clone.name == named))
                    .map(|clone| clone.path)
                    .collect()
            })
            .unwrap_or_default(),
        // The project itself, whose git the app runs for the chat.
        GitWork::RootUpdate {} | GitWork::RootSave { .. } => vec![root.to_path_buf()],
        // A workspace that is not there yet holds no clone; one that is there is refused.
        GitWork::Create { .. } => Vec::new(),
        // Runs no git.
        GitWork::WorktreeClaim { .. } => Vec::new(),
    }
}

/// **Whether a chat's plain git may `act` in the branch folder `at`** (#3931): the
/// one-live-writer check a brokered write makes ([`crate::piececlaim::take`]),
/// asked by the Bash guard of a chat that runs git itself, so plain git in a folder another
/// live chat holds is refused in the brokered refusal's words, and a chat that writes in a
/// folder no live chat holds takes it. An empty `Said` with exit 0 where it may.
///
/// **A shell tab is the person's own terminal** and is never held to a claim, nor takes one:
/// the person hands any folder over. A name that cannot be a workspace, a repo or a piece is
/// refused.
fn claim(
    root: &Path,
    asker: &Asker,
    at: &crate::worktree::Located,
    act: crate::hookwire::ClaimAct,
    git: crate::policy::decide::GitFacts,
    recordable: bool,
    now: jiff::Timestamp,
) -> Answer {
    let may = Answer::Said {
        lines: Vec::new(),
        code: 0,
    };
    if !asker.harnessed {
        return may;
    }
    if !crate::contain::workspace_name_ok(&at.workspace)
        || !crate::contain::repo_name_ok(&at.repo)
        || !crate::worktree::name::piece_name_ok(&at.piece)
    {
        return Answer::No {
            why: format!(
                "'{}' · '{}' · '{}' cannot name a branch folder",
                crate::shown::short(&at.workspace),
                crate::shown::short(&at.repo),
                crate::shown::short(&at.piece)
            ),
        };
    }
    // The project policy first (M75-25, #7034): its refusal is answered as the mutex's is, the
    // one code the guard refuses on, so a guard of any version refuses it. The mutex after it
    // holds in every mode.
    let cleared = match judged_folder(root, asker, at, act.act(), git) {
        Ok(cleared) => cleared,
        Err(why) => {
            return Answer::Said {
                lines: vec![Say::Fail(why.into())],
                code: crate::hookwire::CLAIM_HELD,
            };
        }
    };
    let live = asker.live.as_deref();
    match crate::piececlaim::take_telling(root, at, &who(asker), live, act.act(), now) {
        Ok(()) => {
            if recordable {
                cleared.record(root);
            }
            may
        }
        // The one answer the guard refuses on: another live chat holds the folder.
        Err(crate::piececlaim::Refusal::HeldByALiveChat(why)) => Answer::Said {
            lines: vec![Say::Fail(why.into())],
            code: crate::hookwire::CLAIM_HELD,
        },
        // And where purlis is removing the folder (R-128): the chat's sentence, naming it.
        Err(crate::piececlaim::Refusal::BeingRemoved(why)) => Answer::Said {
            lines: vec![Say::Fail(why.into())],
            code: crate::hookwire::BEING_REMOVED,
        },
        Err(crate::piececlaim::Refusal::Otherwise(why)) => Answer::No { why },
    }
}

/// **Whether `at` is a branch folder standing on disk**, cut from its workspace's clone (the
/// review of #8010, F1): a real directory at the place its names give, never a link, placed back
/// at those same names ([`crate::worktree::locate`]), whose `.git` names the clone's own git
/// folder. Read of files alone, with no git run, since a claim is asked inside the guard's wait.
fn a_branch_folder_there(root: &Path, at: &crate::worktree::Located) -> bool {
    let Ok(folder) = crate::worktree::path_for(root, &at.workspace, &at.repo, &at.piece) else {
        return false;
    };
    let real_dir = folder
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_dir());
    if !real_dir || crate::worktree::locate(root, &folder).as_ref() != Some(at) {
        return false;
    }
    let Ok(clone) = crate::repofolder::folder(root, &at.workspace, &at.repo) else {
        return false;
    };
    let dot_git = clone.join(".git");
    crate::worktree::is_own_git_dir(&dot_git)
        && std::fs::canonicalize(&dot_git)
            .is_ok_and(|own| crate::worktree::clone_git_dir_of(&folder) == Some(own))
}

/// **The chat's own `purlis worktree done` in the branch folder `at`** (Q339.9, the person's
/// ruling of 2026-11-28): the folder's owner record ends where it names this chat, and no other
/// chat's record is touched, so a chat that does not own the folder ends nothing. Asked once the
/// `done` line the app wrote for the chat (#8357) is in the piece log, which is never read for
/// this. An empty `Said` with exit 0 where nothing was the chat's or its record ended; a `No`
/// where the record could not be ended.
fn done(root: &Path, asker: &Asker, at: &crate::worktree::Located) -> Answer {
    let may = Answer::Said {
        lines: Vec::new(),
        code: 0,
    };
    let Some(id) = asker.id.as_deref().filter(|id| !id.is_empty()) else {
        return may;
    };
    if !crate::contain::workspace_name_ok(&at.workspace)
        || !crate::contain::repo_name_ok(&at.repo)
        || !crate::worktree::name::piece_name_ok(&at.piece)
    {
        return may;
    }
    let path = crate::policy::claimedfolder::folder_of(root, at);
    match crate::policy::owner::end_by_its_owner(root, &path, id) {
        Ok(_) => may,
        Err(why) => Answer::No {
            why: format!(
                "purlis could not end this chat's claim on {}'s branch folder '{}' ({why}), so \
                 it is still this chat's",
                crate::shown::readable(&at.repo, 60),
                crate::shown::readable(&at.piece, 60)
            ),
        },
    }
}

/// Why `repo`'s own configuration names a program git could run for this call, or nothing.
///
/// Read as git resolves it — following an include, and a `commondir` to wherever it points —
/// under the isolation this thread holds, so only the repository's own scopes are listed
/// (`local`, `worktree`). Refused: a content filter (`filter.*`, which a committed
/// `.gitattributes` turns on at checkout and at status), a diff or merge driver
/// (`diff.*.textconv`, `diff.*.command`, `diff.external`, `merge.*.driver`), a transport
/// program (`core.sshCommand`, `core.gitProxy`, `remote.*.uploadpack`, `remote.*.receivepack`,
/// `core.alternateRefsCommand`), any `include` or `includeIf`, a `credential` helper, and what
/// a later git or a commit could start (#1476): a trailer's command (`trailer.*.cmd`,
/// `trailer.*.command`) and a hook a configuration defines (`hook.*`). A signer is refused by
/// the brokered commit alone ([`names_a_signer`]), since nothing else starts one. An editor is
/// not among them: a brokered commit is given its message and never starts one. A configuration git cannot read is refused too:
/// it may say any of these.
///
/// The one helper let through is the one purlis's own git policy writes into every clone it
/// makes (`credential.helper = !gh auth git-credential`, or `glab`'s; [`crate::gitpolicy`]),
/// also as the real CLI's absolute path ([`is_the_policys_helper`]), which a network call
/// resets anyway and names its own in place of. Git that reaches this machine alone, a commit
/// above all, refuses no helper and runs none ([`checked_repo_for`], [`Reaches::Local`], #8538).
///
/// **Which repository is checked is git's answer, not the path's** (D-1335-8): git is asked,
/// under the same isolation, which git directory it uses at `repo`, and anything but
/// `<repo>/.git` is refused, as is a `repo` with no `.git` at all. A bare repository a chat made
/// in its workspace, or a directory with none that discovery would take past, is never the one
/// the action runs in. Every repository checked is a clone (a worktree is cut from its clone),
/// so a linked worktree's git directory is never the answer. Answers the git directory it
/// checked, for the action to be pinned to.
pub fn runs_a_program(repo: &Path) -> Result<PathBuf, String> {
    checked_repo(repo).map(|found| found.git_dir)
}

/// What [`checked_repo`] found: the git directory it checked, and which directory that was
/// ([`git::DirId`]), for the action to be pinned to (#1415).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub git_dir: PathBuf,
    pub id: Option<git::DirId>,
}

/// Runs `add` with every git call held to the git directory `found` checked for `tree`, that
/// very directory (#1415), and checks once more after it: an add during which the directory
/// was replaced says so and fails, whatever git answered.
fn cut_pinned(
    held: &git::Isolated,
    tree: &Path,
    found: &Checked,
    say: &mut dyn FnMut(Say),
    add: impl FnOnce(&mut dyn FnMut(Say)) -> u8,
) -> u8 {
    let pinned = held.pinned_as(tree, &found.git_dir, found.id);
    let code = git::isolated(&pinned, || add(&mut *say));
    if pinned.holds() {
        code
    } else {
        say(Say::Fail(REPLACED.into()));
        code.max(1)
    }
}

/// What a worktree add says when the clone's git directory was replaced while it ran.
const REPLACED: &str = "the clone's git directory was replaced while the app worked in it, so \
    what it made may be another repository's. Look at the clone before you use it";

/// [`runs_a_program`], answering the identity of the git directory too. **Pinned by
/// identity** (#1415): the directory at `<repo>/.git` is taken by its device and inode before
/// anything is asked of it, and a check that finds another directory there by the end refuses.
/// **A narrowing, not a closed race** (ADR 0067, noted 2026-10-09): git opens the path again
/// after each comparison, so a swap after one, or a rename away and back between two, gets
/// past it. The boundary stays the denial of `.git` writes.
pub fn checked_repo(repo: &Path) -> Result<Checked, String> {
    checked_repo_for(repo, Reaches::Network { root: None })
}

/// Where the git a check clears the way for reaches, which decides what a clone's own
/// `credential.helper` lines mean to it (#8538).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaches<'a> {
    /// This machine alone: a commit, or a rebase or merge going on or put back with no fetch.
    /// git asks no credential there, and every helper is reset on its command line besides
    /// ([`git::Isolated::without_credential_helpers`]), so a clone's helper lines are neither
    /// refused nor ever run.
    Local,
    /// A network, where git may ask a helper: only the policy's is let through
    /// ([`is_the_policys_helper`]). `root` is the project, whose folders a chat writes.
    Network { root: Option<&'a Path> },
}

/// [`checked_repo`] for git that reaches `reaches`.
pub fn checked_repo_for(repo: &Path, reaches: Reaches<'_>) -> Result<Checked, String> {
    let shown = repo.display();
    let not_a_clone = || {
        format!(
            "{shown} is not a clone with its own `.git`, so the app will not run git there for the \
             chat"
        )
    };
    // A real folder, never a link to one: where git keeps a clone is not for a chat to point.
    if !crate::worktree::is_own_git_dir(&repo.join(".git")) {
        return Err(not_a_clone());
    }
    let own = std::fs::canonicalize(repo.join(".git")).map_err(|_| not_a_clone())?;
    let id = git::DirId::of(&own);
    let resolved = git::run(repo, &["rev-parse", "--absolute-git-dir"], git::READ)
        .map_err(|e| e.to_string())?;
    let git_dir = std::fs::canonicalize(resolved.line()).map_err(|_| not_a_clone())?;
    if !resolved.ok() || git_dir != own {
        return Err(not_a_clone());
    }
    let listed = git::isolated(
        &git::isolation()
            .unwrap_or_default()
            .pinned_as(repo, &git_dir, id),
        || {
            git::run(
                repo,
                &["config", "--list", "--show-origin", "--show-scope", "-z"],
                git::READ,
            )
        },
    )
    .map_err(|e| e.to_string())?;
    if !listed.ok() {
        return Err(format!(
            "git could not read the configuration of {shown}, so the app will not run git there \
             for the chat: {}",
            listed.err.trim()
        ));
    }
    let mut fields = listed.out.split('\0');
    while let (Some(scope), Some(origin), Some(entry)) =
        (fields.next(), fields.next(), fields.next())
    {
        if scope == "command" {
            continue;
        }
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        if !names_a_program(key) {
            continue;
        }
        if is_a_credential_helper(key) {
            match reaches {
                // Reset on the command line, and never asked off the network.
                Reaches::Local => continue,
                Reaches::Network { root } if is_the_policys_helper(key, value, root) => continue,
                Reaches::Network { .. } => {
                    return Err(not_the_policys_helper(&shown, key, value, origin));
                }
            }
        }
        return Err(format!(
            "{shown} sets `{key}` ({origin}), which names a program git would run outside \
             the chat's sandbox, so the app will not run git there for the chat. Run the \
             command in your own terminal, or remove the key"
        ));
    }
    if git::DirId::of(&git_dir) != id {
        return Err(format!(
            "{shown}'s `.git` was replaced while the app checked it, so the app will not run git \
             there for the chat. Run the command again"
        ));
    }
    Ok(Checked { git_dir, id })
}

/// Whether config key `key` (as git lists it: section and name lowercased) names a program.
fn names_a_program(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let (section, rest) = key.split_once('.').unwrap_or((key.as_str(), ""));
    let name = rest.rsplit('.').next().unwrap_or(rest);
    let sub = rest.contains('.');
    match section {
        "filter" | "include" | "includeif" => true,
        "diff" => key == "diff.external" || (sub && matches!(name, "textconv" | "command")),
        "merge" => sub && name == "driver",
        "core" => matches!(name, "sshcommand" | "gitproxy" | "alternaterefscommand"),
        "remote" => sub && matches!(name, "uploadpack" | "receivepack" | "vcs"),
        // Commands the gc a commit can start runs (#1853).
        "gc" => !sub && name == "recentobjectshook",
        "credential" => name == "helper",
        // A trailer's command, which `commit --trailer` and `interpret-trailers` run.
        "trailer" => sub && matches!(name, "cmd" | "command"),
        // A hook a configuration defines, which a later git runs whatever the hooks folder is:
        // the whole section, its event as well as its command.
        "hook" => sub,
        _ => false,
    }
}

/// Whether config key `key` names a signer (`gpg.program`, `gpg.<format>.program`,
/// `gpg.ssh.defaultKeyCommand`). Only a commit could start one, so only the brokered commit
/// refuses it ([`commit`]): a repository that names a signer means its commits to be signed,
/// and a commit the app makes for a chat is never signed (#1476). A clone or a worktree add
/// starts no signer, so it is not refused there.
fn names_a_signer(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let Some(rest) = key.strip_prefix("gpg.") else {
        return false;
    };
    rest == "program"
        || rest == "ssh.defaultkeycommand"
        || rest
            .strip_suffix(".program")
            .is_some_and(|format| !format.is_empty() && !format.contains('.'))
}

/// Whether `key = value` is the credential helper purlis's git policy writes into a clone.
///
/// Besides the bare spelling purlis writes ([`crate::forge::is_policy_helper`]), the one the
/// forge CLI's own setup writes counts (`glab auth setup-git` writes
/// `!/opt/homebrew/bin/glab auth git-credential`, #8538): the CLI by its absolute path, where
/// that path is the very binary a network call is given ([`crate::forge::find_cli`]) and lies in
/// no folder a chat of the project at `root` can write ([`is_the_real_cli_helper`]).
fn is_the_policys_helper(key: &str, value: &str, root: Option<&Path>) -> bool {
    key.eq_ignore_ascii_case("credential.helper")
        && (crate::forge::is_policy_helper(value)
            || is_the_real_cli_helper(value, &crate::forge::find_cli, &chat_writable(root)))
}

/// Whether config key `key` (as git lists it) is a credential helper, for every URL or one.
fn is_a_credential_helper(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("credential.") && key.ends_with(".helper")
}

/// What a network operation is refused where a clone names a credential helper that is not the
/// policy's (#8538): the line, where it is, and to remove that line alone. The policy's own
/// helper stays, or the clone's network git has no credential.
fn not_the_policys_helper(
    shown: &std::path::Display<'_>,
    key: &str,
    value: &str,
    origin: &str,
) -> String {
    let (key, value, origin) = (
        crate::shown::readable(key, 200),
        crate::shown::readable(value, 300),
        crate::shown::readable(origin, 300),
    );
    format!(
        "{shown} has a credential helper that is not the one purlis's git policy writes: \
         `{key} = {value}` ({origin}). git would run it outside the chat's sandbox for this \
         command, which reaches the network, so the app will not run git there for the chat. \
         Remove only that line and keep the policy's own (`!gh auth git-credential` or \
         `!glab auth git-credential`): `git config --show-origin --get-all {key}` lists every \
         one. Or run the command in your own terminal"
    )
}

/// The folders a chat of the project at `root` may write, as far as a check with no chat's
/// sandbox in hand can tell: the temp folders, the project, and the folders the person granted
/// its chats. A helper in one is never the policy's.
fn chat_writable(root: Option<&Path>) -> Vec<PathBuf> {
    let mut writable = crate::sandbox::program::temp_roots(&[]);
    if let Some(root) = root {
        writable.push(root.to_path_buf());
        writable.extend(crate::sandbox::local::granted_writes(root));
    }
    writable
}

/// **Whether `value` is the forge CLI's own helper named by the CLI's absolute path** (#8538),
/// held strictly, since git runs it outside the chat's sandbox:
/// - exactly `!<path> auth git-credential`, the path bare (letters, digits and `/._+-@` alone,
///   so the shell reads it as one word) or in single quotes (as [`crate::forge::cli_helper_for`]
///   writes it), absolute, with no `.` or `..` in it;
/// - the path and the file it resolves to both named `gh` or `glab`, and that file the very one
///   `found` answers for that name: the binary the policy's own network call is given;
/// - the file owned as a program is ([`crate::sandbox::compile_cache::owned_as_a_program`]):
///   writable by nobody, or root's, in a folder only its owner may change;
/// - neither the path nor its file in any of `writable`.
fn is_the_real_cli_helper(
    value: &str,
    found: &dyn Fn(&str) -> Option<PathBuf>,
    writable: &[PathBuf],
) -> bool {
    let Some(named) = value
        .strip_prefix('!')
        .and_then(|rest| rest.strip_suffix(" auth git-credential"))
    else {
        return false;
    };
    let path = match named
        .strip_prefix('\'')
        .and_then(|quoted| quoted.strip_suffix('\''))
    {
        Some(quoted) if !quoted.contains('\'') && !quoted.chars().any(char::is_control) => quoted,
        Some(_) => return false,
        None if named.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '+' | '-' | '@')
        }) =>
        {
            named
        }
        None => return false,
    };
    let path = Path::new(path);
    let plain = path.components().all(|part| {
        matches!(
            part,
            std::path::Component::RootDir | std::path::Component::Normal(_)
        )
    });
    if !path.is_absolute() || !plain {
        return false;
    }
    let Some(cli) = crate::forge::KINDS
        .iter()
        .map(|kind| kind.cli())
        .find(|cli| path.file_name() == Some(std::ffi::OsStr::new(cli)))
    else {
        return false;
    };
    let (Ok(real), Some(Ok(policys))) = (
        path.canonicalize(),
        found(cli).map(|policys| policys.canonicalize()),
    ) else {
        return false;
    };
    let inside = |at: &Path| {
        writable.iter().any(|dir| {
            at.starts_with(dir) || dir.canonicalize().is_ok_and(|dir| at.starts_with(dir))
        })
    };
    real == policys
        && real.file_name() == Some(std::ffi::OsStr::new(cli))
        && real.is_file()
        && crate::sandbox::compile_cache::owned_as_a_program(&real)
        && !inside(path)
        && !inside(&real)
}

/// Whether two paths name one directory, links resolved.
fn same_dir(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(a) == real(b)
}

pub mod commit;

#[cfg(test)]
mod tests;
