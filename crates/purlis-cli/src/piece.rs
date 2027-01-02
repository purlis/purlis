// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter worktree` (alias `wt`) — the command line over [`purlis_core::piececmd`].
//!
//! Kept out of `main.rs` on purpose: that file is where every command's variant meets, and
//! this one adds a single line there.

use crate::clierror::CliError;
use clap::Subcommand;
use purlis_core::piececmd;
use purlis_core::pieces::{Declaration, Who};

use crate::Here;
use purlis_core::hookwire::GitWork;

#[derive(Subcommand)]
pub enum WorktreeCommand {
    /// Cut a piece: a worktree of <repo> on a new branch off its base, with the plane's layer
    /// wired into it and its claim recorded. The base is the branch the remote names its
    /// default (`main`, most often), brought up to the remote where nothing has it checked out.
    /// Exit 2 when the piece is already claimed, so a worker that lost a race knows to take the
    /// next name.
    Add {
        /// A repo cloned into the workspace.
        repo: String,
        /// The piece's name, which is also its directory and, by default, its branch.
        piece: String,
        /// Name the new branch something other than the piece.
        #[arg(long)]
        branch: Option<String>,
        /// The branch of the clone to cut from, recorded as the piece's base, or a
        /// remote-tracking branch (`origin/main`); `HEAD` for whatever the clone is on
        /// (default: the remote's default branch, else HEAD).
        #[arg(long, value_name = "BRANCH")]
        base: Option<String>,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
    /// Commit in the branch folder you are standing in. From a sandboxed chat, the app that
    /// started it stages what you name and commits it on that folder's branch, and the
    /// repository's own hooks are not run. From a chat with no sandbox or a terminal, your own
    /// git does the same, with its hooks and signing; `[plane] refuse_unsandboxed_commit`
    /// refuses that instead. It only commits: it never amends, resets, rebases, merges or
    /// pushes. The commit holds exactly the paths you name: anything else already staged in
    /// the folder stays staged and is not committed. `--all` commits every tracked change.
    Commit {
        /// The commit message. One that starts with `-` is the message too (#3927).
        #[arg(
            short = 'm',
            long = "message",
            value_name = "MESSAGE",
            allow_hyphen_values = true
        )]
        message: Option<String>,
        /// Stage every change to a file git already tracks. A new file must be named.
        #[arg(short = 'a', long = "all")]
        all: bool,
        /// Never done. Taken only so that it is refused in a sentence.
        #[arg(long, hide = true)]
        amend: bool,
        /// Paths to stage and commit, the only ones committed, relative to where you stand in the branch folder (or with `env -C
        /// <branch folder>`), or from a folder above it as `.worktrees/<repo>/<piece>/<path>`.
        #[arg(value_name = "PATH")]
        paths: Vec<String>,
    },
    /// Bring the branch folder you stand in up to its base: fetch, bring the base up to its
    /// remote, and rebase onto it; in a chat, a branch already on its remote with commits the
    /// base lacks has the base merged in instead, so nothing pushed is rewritten. Standing in a workspace's
    /// clone, bring the clone's branch up to the remote branch it follows: fetch, then
    /// fast-forward or rebase. At the project root,
    /// run the window's Update, which moves the project whole or not at all. Stops on a conflict
    /// and names the files: resolve them, then `--continue`, or `--abort` to put the branch
    /// back. Refused with uncommitted changes, or where it would overwrite a file on disk that
    /// is not committed. In a chat the app runs it.
    Update {
        /// The branch to bring in, or a remote-tracking branch (`origin/main`); a rebase carries
        /// only the piece's own commits (default: the one the piece was cut from). A branch
        /// folder's only.
        #[arg(long, value_name = "BRANCH", conflicts_with_all = ["go_on", "abort", "fetch_only"])]
        base: Option<String>,
        /// Merge the base into the branch instead of rebasing onto it: no commit is rewritten,
        /// so a plain push follows. A branch folder's only.
        #[arg(long, conflicts_with_all = ["go_on", "abort"])]
        merge: bool,
        /// With `--merge`: a conflicted `.png` under a `__screenshots__` folder takes the base's
        /// copy, since CI redraws those. Every other conflict still stops.
        #[arg(long, requires = "merge")]
        take_base_baselines: bool,
        /// Go on with the stopped rebase or merge: the files it named, once resolved, and every
        /// other tracked change in the folder are committed. Files git does not track are left
        /// out, and named.
        #[arg(long = "continue", conflicts_with = "abort")]
        go_on: bool,
        /// With `--continue` on a stopped merge: the merge commit's message. One that starts
        /// with `-` is the message too, as `commit -m`'s is.
        #[arg(
            short = 'm',
            long,
            requires = "go_on",
            conflicts_with = "message_file",
            allow_hyphen_values = true
        )]
        message: Option<String>,
        /// With `--continue` on a stopped merge: read the merge commit's message from this file.
        #[arg(short = 'F', long = "file", value_name = "FILE", requires = "go_on")]
        message_file: Option<std::path::PathBuf>,
        /// Put the branch back where it was before the rebase or merge.
        #[arg(long)]
        abort: bool,
        /// Fetch the remote and move nothing else, so `origin/<branch>` says what it has now,
        /// with or without uncommitted changes.
        #[arg(long, conflicts_with_all = ["go_on", "abort", "merge"])]
        fetch_only: bool,
    },
    /// Push the branch of the folder you stand in to its remote, under its own name, after
    /// purlis's scan of what it would publish. Where purlis's own `update` rewrote the branch,
    /// it goes over the remote's copy the update saw, also with commits added since (#3895).
    /// In a chat the app runs it.
    Push {
        /// Accepted and asks for nothing more: a plain push already goes over the remote's
        /// copy where purlis's own update rewrote the branch, and only then.
        #[arg(long)]
        force_with_lease: bool,
    },
    /// Record the branch a piece is on as the one it was cut for. A piece cut before purlis kept
    /// that note, on a branch whose name is not the folder's (`--branch`), has none, and the
    /// app's git then does not act on it for a chat. Run it once, from your own terminal or the
    /// window's shell tab, after checking the folder is on the right branch: refused where another
    /// folder has that branch, and in a chat.
    Adopt {
        repo: String,
        piece: String,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
    /// Declare the piece you are standing in finished. Run from inside it. In a chat the app
    /// declares it, and only for the chat that holds the folder, or where none does.
    Done,
    /// Declare the piece you are standing in given up, and why. Run from inside it. In a chat
    /// the app declares it, as it does `done`.
    Abandon {
        /// Why you stopped (required) — what whoever picks this up reads first. Taken as
        /// optional only so that a missing one is refused in a sentence, with exit 1.
        #[arg(value_name = "REASON")]
        reason: Option<String>,
    },
    /// The workspace's pieces as git has them, each with what it declared or how long it has
    /// been silent.
    List {
        /// Only this repo's pieces.
        repo: Option<String>,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
    /// What happened to the workspace's pieces, removed ones included — read from the log.
    History {
        /// Only this repo.
        repo: Option<String>,
        /// Only this piece.
        piece: Option<String>,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
    /// Give the branch of a task that has ended to another task that runs: from then on only that
    /// task pushes there, and it only adds to the branch. Only from a chat above both tasks, where
    /// the project lets chats give branches (Settings › Project › Policy). Start the other task on
    /// the branch first, with `--in worktree@<branch>`.
    Give {
        /// The branch folder of a task on that branch: its path, or `<repo>/<piece>`.
        folder: String,
        /// The chat it goes to, by its number or its id.
        #[arg(long, value_name = "CHAT")]
        to: String,
    },
    /// Remove a piece with `git worktree remove`. Refused, naming what would be lost, while
    /// it holds uncommitted changes or commits no other ref reaches, unless its branch landed
    /// by a squash merge, even if the base changed those files again since (the branch is then
    /// kept). In a chat, files git ignores refuse it too, except folders only the harness or a
    /// build writes, and links. A branch folder purlis cut for a task goes only once it is
    /// finished: its task has ended and nothing in it would be lost, and no other folder links
    /// into it. Otherwise it is discarded from that task's Changes tab. In a chat the app
    /// removes it, from a folder above it; `--force` there is the person's, from the window.
    Remove {
        repo: String,
        piece: String,
        /// Discard the uncommitted changes and unique commits the refusal named.
        #[arg(long)]
        force: bool,
        /// Also delete the piece's branch (`git branch -d`; `-D` with --force, or where it
        /// landed by a squash merge).
        #[arg(long)]
        delete_branch: bool,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
    /// Remove every finished branch folder of a workspace, task folders and plain ones: no
    /// uncommitted changes, every commit on its base or carried there by a squash merge, no
    /// ignored files but a build's folders and links, its task ended, no open chat holding it,
    /// and no other folder linking into it. A folder that links into another goes first. Each
    /// removed folder's local branch is deleted. Every folder kept is listed with why, and the
    /// folder you stand in is always kept. In a chat the app runs it.
    Prune {
        /// Only this repo's folders (default: every repo of the workspace).
        repo: Option<String>,
        /// List what would go and every folder kept, with why, and remove nothing.
        #[arg(long)]
        dry_run: bool,
        /// Keep the removed folders' branches.
        #[arg(long)]
        keep_branches: bool,
        /// Leave the removed folders for the purlis app to delete, and exit without waiting
        /// for their deletion. Where purlis's data folder was moved (`$PURLIS_DATA_HOME`),
        /// the app cannot find them, so they are deleted before it exits all the same.
        #[arg(long)]
        no_wait: bool,
        /// The workspace (default: the active one).
        #[arg(short = 'w', long = "workspace")]
        workspace: Option<String>,
    },
}

pub fn run(here: &Here, command: WorktreeCommand) -> Result<u8, CliError> {
    let root = here.plane.root().to_path_buf();
    let now = jiff::Timestamp::now();
    // In a chat, by its stable id too (#3901): its `done` or `abandon` hands over a branch
    // folder it holds, and another chat's lets nothing go.
    let who = Who::here(
        purlis_core::machine::config_root_if_there().as_deref(),
        here.ids.session.clone(),
        here.active_persona(None),
    )
    .for_chat(purlis_core::envvar::var(purlis_core::hookwire::CHAT_ID_ENV));
    let mut say = crate::speak;
    let code = match command {
        WorktreeCommand::Add {
            repo,
            piece,
            branch,
            base,
            workspace,
        } => {
            let ws = here.active_workspace(workspace.as_deref())?;
            // In a chat the app started, the app cuts it (#1335): a sandboxed chat may not
            // write the worktree's git files or the editor settings it checks out.
            let asked = crate::gitask::told(
                crate::gitask::forwarded(
                    &ws,
                    purlis_core::hookwire::GitWork::WorktreeCut {
                        repo: repo.clone(),
                        piece: piece.clone(),
                        branch: branch.clone(),
                        base: base.clone(),
                    },
                    crate::gitask::A_PIECE_UPDATE_TAKES_AT_MOST,
                ),
                &mut say,
            );
            match asked {
                Some(code) => code,
                None => piececmd::add(
                    &root,
                    &ws,
                    &repo,
                    &piece,
                    branch.as_deref(),
                    base.as_deref(),
                    None,
                    None,
                    &who,
                    now,
                    &mut say,
                ),
            }
        }
        WorktreeCommand::Commit {
            message,
            all,
            amend,
            paths,
        } => crate::gitask::commit(
            &crate::gitask::RunIn {
                root: &root,
                cwd: &here.cwd,
            },
            message,
            all,
            amend,
            paths,
            &mut say,
        ),
        WorktreeCommand::Update {
            base,
            merge,
            take_base_baselines,
            go_on,
            message,
            message_file,
            abort,
            fetch_only,
        } => {
            let message = match merge_message(message, message_file.as_deref()) {
                Ok(message) => message,
                Err(why) => {
                    say(purlis_core::repocmd::Say::Fail(why.into()));
                    return Ok(1);
                }
            };
            let step = match (go_on, abort, merge) {
                _ if fetch_only => purlis_core::hookwire::UpdateStep::FetchOnly,
                (true, _, _) => match message {
                    Some(message) => purlis_core::hookwire::UpdateStep::ContinueWith { message },
                    None => purlis_core::hookwire::UpdateStep::Continue,
                },
                (_, true, _) => purlis_core::hookwire::UpdateStep::Abort,
                (_, _, true) => purlis_core::hookwire::UpdateStep::Merge {
                    base,
                    take_base_baselines,
                },
                _ => purlis_core::hookwire::UpdateStep::Start { base },
            };
            update(here, &step, &who, &mut say)
        }
        WorktreeCommand::Push { force_with_lease } => standing_in(here, &mut say, |at, say| {
            let work = purlis_core::hookwire::GitWork::WorktreePush {
                repo: at.repo.clone(),
                piece: at.piece.clone(),
                lease: force_with_lease,
            };
            ran_by_the_app(at, work, say).unwrap_or_else(|| {
                if let Err(why) =
                    no_app_to_tell(&root, at, &who, purlis_core::piececlaim::Act::Push)
                {
                    say(purlis_core::repocmd::Say::Fail(why.into()));
                    return 1;
                }
                purlis_core::pieceupdate::push(
                    &piece_of(&root, at),
                    &purlis_core::pieceupdate::Reach::default(),
                    say,
                )
            })
        }),
        WorktreeCommand::Adopt {
            repo,
            piece,
            workspace,
        } => {
            let ws = here.active_workspace(workspace.as_deref())?;
            // What the folder is on is trusted once: only the person says so, in a terminal of
            // their own or the window's shell tab (#7694).
            if crate::session::run_by_a_chat_in(&purlis_core::envvar::var) {
                say(purlis_core::repocmd::Say::Fail(
                    format!(
                        "`purlis worktree adopt` records what {repo} \u{b7} {piece} is on as the \
                         branch it was cut for, so only you do: run it from your own terminal"
                    )
                    .into(),
                ));
                return Ok(1);
            }
            piececmd::adopt(&root, &ws, &repo, &piece, &mut say)
        }
        WorktreeCommand::Done => {
            let work = |at: &purlis_core::worktree::Located| GitWork::WorktreeDone {
                repo: at.repo.clone(),
                piece: at.piece.clone(),
            };
            declared_by_the_app(here, work, &mut say).unwrap_or_else(|| {
                piececmd::declare(&root, &here.cwd, Declaration::Done, &who, now, &mut say)
            })
        }
        WorktreeCommand::Abandon { reason } => {
            let reason = reason.unwrap_or_default();
            let work = |at: &purlis_core::worktree::Located| GitWork::WorktreeAbandon {
                repo: at.repo.clone(),
                piece: at.piece.clone(),
                reason: reason.clone(),
            };
            declared_by_the_app(here, work, &mut say).unwrap_or_else(|| {
                piececmd::declare(
                    &root,
                    &here.cwd,
                    Declaration::Abandoned { reason: &reason },
                    &who,
                    now,
                    &mut say,
                )
            })
        }
        WorktreeCommand::List { repo, workspace } => piececmd::list(
            &root,
            &here.active_workspace(workspace.as_deref())?,
            repo.as_deref(),
            now,
            &mut say,
        ),
        WorktreeCommand::History {
            repo,
            piece,
            workspace,
        } => piececmd::history(
            &root,
            &here.active_workspace(workspace.as_deref())?,
            repo.as_deref(),
            piece.as_deref(),
            &mut say,
        ),
        WorktreeCommand::Give { folder, to } => match crate::giving::give(folder, to) {
            Ok(said) => {
                say(purlis_core::repocmd::Say::Done(said.into()));
                0
            }
            Err(why) => {
                say(purlis_core::repocmd::Say::Fail(why.into()));
                1
            }
        },
        WorktreeCommand::Remove {
            repo,
            piece,
            force,
            delete_branch,
            workspace,
        } => {
            let ws = here.active_workspace(workspace.as_deref());
            // `--force` discards work, which stays the person's from any chat (#3879): refused
            // before anything is asked or run, naming the window.
            if force && crate::session::chat_number().is_some() {
                say(purlis_core::repocmd::Say::Fail(
                    crate::brokered::no_forced_piece_removal_in_a_chat(&repo, &piece).into(),
                ));
                return Ok(1);
            }
            // In a chat the app started, the app removes it where nothing would be lost
            // (#3879), as it commits and updates for the chat.
            if let Ok(ws) = &ws {
                let forwarded = crate::gitask::forwarded(
                    ws,
                    GitWork::WorktreeRemove {
                        repo: repo.clone(),
                        piece: piece.clone(),
                        delete_branch,
                    },
                    crate::gitask::A_WORKTREE_TAKES_AT_MOST,
                );
                // No app answered for this chat (#6995): refused all the same, and where the
                // sandbox holds the removal, with the sentence that names the way round.
                let no_app = matches!(&forwarded, crate::gitask::Forwarded::Refused(why)
                    if why.starts_with(purlis_core::hookwire::reach::NO_APP_ANSWERED));
                let target = purlis_core::worktree::path_for(&root, ws, &repo, &piece).ok();
                if no_app && crate::brokered::removal_held(&root, target.as_deref()) {
                    say(purlis_core::repocmd::Say::Fail(
                        crate::brokered::no_piece_removal_in_a_sandbox(&repo, &piece).into(),
                    ));
                    return Ok(1);
                }
                if let Some(code) = crate::gitask::told(forwarded, &mut say) {
                    return Ok(code);
                }
            }
            // No app took it. The person's terminal marks its removal first (B-11): the mark's
            // lock is taken and `marked` written before git is run, so a state that will not
            // take it refuses the removal, and a chat that hides its identity, and so looks like
            // the terminal, gains nothing by it. Its end is recorded once the removal is done.
            let marking = match (&ws, who.chat.is_none()) {
                (Ok(ws), true) => match purlis_core::prune::mark_removal_telling(
                    &root,
                    &purlis_core::sweep::Folder {
                        ws: ws.clone(),
                        repo: repo.clone(),
                        piece: piece.clone(),
                    },
                    delete_branch,
                    false,
                    &who,
                    now,
                ) {
                    Ok(marking) => marking,
                    // The removal the person asked for is happening already: told so, never
                    // refused (R-129).
                    Err(purlis_core::prune::NotMarked::AlreadyRemoving) => {
                        say(purlis_core::repocmd::Say::Plain(
                            purlis_core::sweep::ALREADY_REMOVING.into(),
                        ));
                        return Ok(0);
                    }
                    Err(purlis_core::prune::NotMarked::Refused(why)) => {
                        say(purlis_core::repocmd::Say::Fail(
                            purlis_core::prune::refused_for_records(&why).into(),
                        ));
                        return Ok(1);
                    }
                },
                _ => None,
            };
            // Never from a chat the app started under the sandbox (#1408, D-qw322-1), refused
            // before git is run, wherever the chat stands.
            let target = ws
                .as_deref()
                .ok()
                .and_then(|ws| purlis_core::worktree::path_for(&root, ws, &repo, &piece).ok());
            if crate::brokered::removal_held(&root, target.as_deref()) {
                say(purlis_core::repocmd::Say::Fail(
                    crate::brokered::no_piece_removal_in_a_sandbox(&repo, &piece).into(),
                ));
                if let Some(marking) = marking {
                    let _ = marking.ended(&root, false, now);
                }
                return Ok(1);
            }
            // One live writer per branch folder (#3901): a chat with no app to say whether a
            // folder's holder lives is refused one another chat holds; the person's own
            // terminal removes any. A removal ends the folder's claim.
            let ws = ws?;
            let at = purlis_core::worktree::Located {
                workspace: ws.clone(),
                repo: repo.clone(),
                piece: piece.clone(),
            };
            let judged = if crate::session::chat_number().is_some() {
                purlis_core::piececlaim::Judged::ByAChat(None)
            } else {
                purlis_core::piececlaim::Judged::ByThePerson
            };
            let a_chat = matches!(judged, purlis_core::piececlaim::Judged::ByAChat(_));
            let own = marking.as_ref().map(purlis_core::prune::Marking::id);
            let code =
                match purlis_core::piececlaim::removing(&root, &at, &who, judged, own, now, || {
                    // A chat's removal keeps what git ignores there (#3879); the person's own
                    // terminal removes as git does.
                    if a_chat
                        && let Some(why) = piececmd::ignored_would_go(&root, &ws, &repo, &piece)
                    {
                        say(purlis_core::repocmd::Say::Fail(why.into()));
                        return 1;
                    }
                    // A branch it deletes is kept under its mark's hidden ref (R-060).
                    let mut remove = || {
                        piececmd::remove(
                            &root,
                            &ws,
                            &repo,
                            &piece,
                            force,
                            delete_branch,
                            purlis_core::finished::Forge::asking(
                                &purlis_core::finished::merged::of_the_plane(
                                    &root,
                                    &ws,
                                    &purlis_core::forge::Caller::command(),
                                ),
                            ),
                            &mut say,
                        )
                    };
                    match &marking {
                        Some(marking) => marking.removing(now, remove).unwrap_or_else(|why| {
                            say(purlis_core::repocmd::Say::Fail(
                                format!(
                                    "this removal could not be recorded, so nothing was \
                                     removed: {why}"
                                )
                                .into(),
                            ));
                            1
                        }),
                        None => remove(),
                    }
                }) {
                    Ok(code) => code,
                    Err(why) => {
                        say(purlis_core::repocmd::Say::Fail(why.into()));
                        1
                    }
                };
            if let Some(marking) = marking
                && let Err(why) = marking.ended(&root, code == 0, now)
            {
                say(purlis_core::repocmd::Say::Warn(
                    format!("the end of this removal was not recorded: {why}").into(),
                ));
            }
            code
        }
        WorktreeCommand::Prune {
            repo,
            dry_run,
            keep_branches,
            no_wait,
            workspace,
        } => {
            let ws = here.active_workspace(workspace.as_deref())?;
            // In a chat the app started, the app prunes, by the route its removal takes (ADR
            // 0110): never forced, each folder held to its claim against the chats it has.
            // Its wait is on a silence: the app says it is alive as it reads each folder.
            let since = jiff::Timestamp::now();
            let forwarded = match crate::gitask::forwarded(
                &ws,
                GitWork::WorktreePrune {
                    repo: repo.clone(),
                    dry_run,
                    keep_branches,
                },
                crate::gitask::A_FOLDER_IS_JUDGED_WITHIN,
            ) {
                // Given up on: what was removed, said plainly, from the workspace's record of its
                // folders (#5439), with how the wait ended.
                crate::gitask::Forwarded::Unsure { cause, .. } => {
                    crate::gitask::Forwarded::Unsure {
                        said: crate::gitask::unsure_prune(
                            dry_run,
                            &cause,
                            &purlis_core::pieces::removed_since(&root, &ws, repo.as_deref(), since)
                                .into_iter()
                                .map(|(repo, piece)| format!("{repo} · {piece}"))
                                .collect::<Vec<_>>(),
                        ),
                        cause,
                    }
                }
                other => other,
            };
            let asked = crate::gitask::told(forwarded, &mut say);
            if let Some(code) = asked {
                return Ok(code);
            }
            // No app took it. Its records are written first (B-11): a state that cannot be
            // written refuses the prune before anything else is tried, so a chat that hides
            // its identity, and so looks like the person's terminal, gains nothing by it. A
            // chat's prune records nothing, and with no data home nothing is either (R-061,
            // R-135).
            let records =
                match purlis_core::prune::records_for(&root, who.chat.is_some(), dry_run, now) {
                    Ok(records) => records,
                    Err(why) => {
                        say(purlis_core::repocmd::Say::Fail(
                            purlis_core::prune::refused_for_records(&why).into(),
                        ));
                        return Ok(1);
                    }
                };
            // Never from a chat the app started under the sandbox, which cannot finish a
            // removal (#1408). A dry run removes nothing, and runs here.
            if !dry_run && crate::brokered::removal_held(&root, None) {
                say(purlis_core::repocmd::Say::Fail(
                    "a sandboxed chat does not remove branch folders without the purlis app, \
                     which did not answer, so nothing was removed. Run `purlis worktree prune \
                     --dry-run` to see what would go, or ask the person to run the prune from \
                     their own terminal"
                        .into(),
                ));
                return Ok(1);
            }
            // Without the app, which chats are open cannot be told: a folder a chat holds is
            // kept, in a chat and at the person's own terminal alike. The folder this command
            // stands in is kept too.
            let stands_in = purlis_core::worktree::locate(&root, &here.cwd).map(|at| {
                purlis_core::finished::Folder {
                    repo: at.repo,
                    piece: at.piece,
                }
            });
            purlis_core::prune::prune(
                &purlis_core::prune::Asked {
                    ws: &ws,
                    repo: repo.as_deref(),
                    dry_run,
                    keep_branches,
                    no_wait,
                    forge: purlis_core::finished::Forge::asking(
                        &purlis_core::finished::merged::of_the_plane(
                            &root,
                            &ws,
                            &purlis_core::forge::Caller::command(),
                        ),
                    ),
                    open: &purlis_core::prune::by_a_terminal,
                    records: &*records,
                },
                &purlis_core::prune::Asker {
                    who: &who,
                    live: None,
                    brokered: false,
                    stands_in: stands_in.as_ref(),
                },
                &root,
                now,
                &mut say,
            )
        }
    };
    Ok(code)
}

/// The folder `purlis worktree update` stands in (#3831): a branch folder, a workspace's clone
/// itself, or the project root.
enum Updated {
    Piece(purlis_core::worktree::Located),
    Clone { ws: String, repo: String },
    Root,
}

impl Updated {
    fn of(here: &Here) -> Option<Self> {
        let root = here.plane.root();
        if let Some(at) = purlis_core::worktree::locate(root, &here.cwd) {
            return Some(Self::Piece(at));
        }
        if let Some((ws, repo)) = purlis_core::worktree::locate_clone(root, &here.cwd) {
            return Some(Self::Clone { ws, repo });
        }
        let real = |path: &std::path::Path| std::fs::canonicalize(path).ok();
        (real(root).is_some() && real(root) == real(&here.cwd)).then_some(Self::Root)
    }

    /// The ask the app is handed for `step`, and the workspace it is in.
    fn work(&self, step: &purlis_core::hookwire::UpdateStep) -> (&str, GitWork) {
        match self {
            Self::Root => ("", GitWork::RootUpdate {}),
            Self::Piece(at) => (
                &at.workspace,
                GitWork::WorktreeUpdate {
                    repo: at.repo.clone(),
                    piece: at.piece.clone(),
                    step: step.clone(),
                },
            ),
            Self::Clone { ws, repo } => (
                ws,
                GitWork::CloneUpdate {
                    repo: repo.clone(),
                    step: step.clone(),
                },
            ),
        }
    }
}

/// What `update` says where it stands in no folder it updates.
const NOT_IN_A_FOLDER: &str = "not inside a branch folder or a workspace's clone, nor at the \
     project root: run `purlis worktree update` from the one to bring up to date (`purlis \
     worktree list` shows the branch folders)";

/// What the `worktree_update` tool says where the chat started in no folder it updates (#8356):
/// the tool runs where the chat started, so a folder the chat moved into since is named.
const NOT_IN_A_FOLDER_FOR_THE_TOOL: &str = "this chat started outside any branch folder or \
     workspace clone, and not at the project root, and this tool runs where the chat started: \
     name the branch folder with repo and piece (`purlis worktree list` shows them), or run \
     `purlis worktree update` inside it";

/// What `update` says of a step the project root does not take: its update moves the project
/// whole or puts it back, so nothing is left to go on with, and it has no base.
const AT_THE_ROOT: &str = "at the project root, `purlis worktree update` takes no `--base`, \
     `--merge`, `--continue` or `--abort`: the project is either updated whole or left exactly as it was";

/// Whether `step` is one the project root takes: a plain start.
fn root_takes(step: &purlis_core::hookwire::UpdateStep) -> bool {
    matches!(
        step,
        purlis_core::hookwire::UpdateStep::Start { base: None }
    )
}

/// The merge message `--continue` was given (#8364): `-m`'s, or `-F`'s file read, as git
/// commit takes them. `None` where neither was given; refused where it is blank.
fn merge_message(
    message: Option<String>,
    file: Option<&std::path::Path>,
) -> Result<Option<String>, String> {
    let message = match (message, file) {
        (Some(message), _) => message,
        (None, Some(file)) => std::fs::read_to_string(file).map_err(|why| {
            format!(
                "the merge message could not be read from {}: {why}. Nothing was committed",
                file.display()
            )
        })?,
        (None, None) => return Ok(None),
    };
    if message.trim().is_empty() {
        return Err("the merge message is empty. Nothing was committed".to_owned());
    }
    Ok(Some(message))
}

/// `purlis worktree update`: in a chat the app started, handed to the app; elsewhere, run here.
fn update(
    here: &Here,
    step: &purlis_core::hookwire::UpdateStep,
    who: &Who,
    say: &mut dyn FnMut(purlis_core::repocmd::Say),
) -> u8 {
    let Some(updated) = Updated::of(here) else {
        say(purlis_core::repocmd::Say::Fail(NOT_IN_A_FOLDER.into()));
        return 1;
    };
    if matches!(updated, Updated::Root) && !root_takes(step) {
        say(purlis_core::repocmd::Say::Fail(AT_THE_ROOT.into()));
        return 1;
    }
    let (ws, work) = updated.work(step);
    let asked = crate::gitask::told(
        crate::gitask::forwarded_hearing(
            ws,
            work,
            crate::gitask::A_PIECE_UPDATE_TAKES_AT_MOST,
            say,
        ),
        say,
    );
    if let Some(code) = asked {
        return code;
    }
    let root = here.plane.root();
    let reach = purlis_core::pieceupdate::Reach::default();
    match &updated {
        Updated::Piece(at) => {
            if let Err(why) = no_app_to_tell(root, at, who, purlis_core::piececlaim::Act::Update) {
                say(purlis_core::repocmd::Say::Fail(why.into()));
                return 1;
            }
            purlis_core::pieceupdate::update(&piece_of(root, at), step, &reach, say)
        }
        Updated::Clone { ws, repo } => purlis_core::pieceupdate::update_clone(
            &purlis_core::pieceupdate::CloneAt { root, ws, repo },
            step,
            &reach,
            say,
        ),
        // From a terminal, the person's own: the window's Update, as they would press it.
        Updated::Root => {
            let updated = purlis_core::planegit::update(root, say);
            let request = purlis_core::forge::request_words_of(root, root).request_noun();
            let said = updated.said(request);
            if matches!(updated, purlis_core::planegit::Updated::Left(_)) {
                say(purlis_core::repocmd::Say::Fail(said.into()));
                1
            } else {
                say(purlis_core::repocmd::Say::Done(said.into()));
                0
            }
        }
    }
}

/// The `worktree_update` tool (#3831): `purlis worktree update` where the chat stands, handed
/// to the app that started it, and answered with what it said. **Never run here**: the MCP
/// server runs outside the chat's sandbox, where the app's judging of the move would not be,
/// so with no app to take it nothing runs.
///
/// `folder` names a branch folder of the chat's workspace by its repo and piece (#8356): the
/// server stands where the chat started, so a chat that moved into a folder it cut from the
/// workspace names it, and the app judges it as it judges the chat's own update there.
pub fn update_by_the_app(
    here: &Here,
    folder: Option<(String, String)>,
    step: &purlis_core::hookwire::UpdateStep,
) -> Result<String, String> {
    let updated = match folder {
        Some((repo, piece)) => Updated::Piece(purlis_core::worktree::Located {
            workspace: here.active_workspace(None)?,
            repo,
            piece,
        }),
        None => Updated::of(here).ok_or_else(|| NOT_IN_A_FOLDER_FOR_THE_TOOL.to_owned())?,
    };
    if matches!(updated, Updated::Root) && !root_takes(step) {
        return Err(AT_THE_ROOT.to_owned());
    }
    let (ws, work) = updated.work(step);
    answered_by_the_app(
        crate::gitask::forwarded(ws, work, crate::gitask::A_PIECE_UPDATE_TAKES_AT_MOST),
        "no app took the update, so nothing was run: run `purlis worktree update` in the chat",
    )
}

/// The `worktree_remove` tool (#3879): `purlis worktree remove <repo> <piece>`, never forced,
/// for a branch folder of the chat's own workspace, handed to the app that started it and
/// answered with what it said. **Never run here**, for [`update_by_the_app`]'s reason.
pub fn remove_by_the_app(
    here: &Here,
    repo: &str,
    piece: &str,
    delete_branch: bool,
) -> Result<String, String> {
    let ws = here.active_workspace(None)?;
    answered_by_the_app(
        crate::gitask::forwarded(
            &ws,
            GitWork::WorktreeRemove {
                repo: repo.to_owned(),
                piece: piece.to_owned(),
                delete_branch,
            },
            crate::gitask::A_WORKTREE_TAKES_AT_MOST,
        ),
        "no app took the removal, so nothing was removed: run `purlis worktree remove \
         <repo> <piece>` in the chat",
    )
}

/// What a tool handed to the app answers: the lines it said, as text, an error where it failed
/// or refused, and `not_taken` where no app took it.
fn answered_by_the_app(
    forwarded: crate::gitask::Forwarded,
    not_taken: &str,
) -> Result<String, String> {
    use crate::gitask::Forwarded;
    use purlis_core::repocmd::Say;
    let (lines, code) = match forwarded {
        Forwarded::Said { lines, code } => (lines, code),
        Forwarded::Refused(why) | Forwarded::Unsure { said: why, .. } => return Err(why),
        Forwarded::NotTaken => return Err(not_taken.to_owned()),
    };
    let text = lines
        .iter()
        .map(|line| match line {
            Say::Info(t) | Say::Done(t) | Say::Warn(t) | Say::Fail(t) | Say::Plain(t) => {
                t.to_string()
            }
            Say::Out(t) => t.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    if code == 0 { Ok(text) } else { Err(text) }
}

/// Runs `then` for the branch folder this command stands in, or says there is none.
fn standing_in(
    here: &Here,
    say: &mut dyn FnMut(purlis_core::repocmd::Say),
    then: impl FnOnce(&purlis_core::worktree::Located, &mut dyn FnMut(purlis_core::repocmd::Say)) -> u8,
) -> u8 {
    match purlis_core::worktree::locate(here.plane.root(), &here.cwd) {
        Some(at) => then(&at, say),
        None => {
            say(purlis_core::repocmd::Say::Fail(
                "not inside a branch folder: run it from inside the piece (`purlis worktree list` \
                 shows where they are)"
                    .into(),
            ));
            1
        }
    }
}

/// **In a chat whose app took no ask**, a branch folder's claim is still held to (#3901): with
/// no app to say whether its holder lives, a folder another chat holds is refused, and the
/// holder writes on. Outside a chat it is the person's own terminal, which hands any folder
/// over, and nothing is asked.
fn no_app_to_tell(
    root: &std::path::Path,
    at: &purlis_core::worktree::Located,
    who: &Who,
    act: purlis_core::piececlaim::Act,
) -> Result<(), String> {
    if crate::session::chat_number().is_none() {
        return Ok(());
    }
    purlis_core::piececlaim::take(root, at, who, None, act, jiff::Timestamp::now())
}

/// **`done` and `abandon` in a chat the app started** (#8357): the declaration is handed to the
/// app, which writes the piece log a sandboxed chat may not, held to the folder's claim. `None`
/// where this stands in no branch folder, or no app took it, so it runs here as it always has.
fn declared_by_the_app(
    here: &Here,
    work: impl FnOnce(&purlis_core::worktree::Located) -> GitWork,
    say: &mut dyn FnMut(purlis_core::repocmd::Say),
) -> Option<u8> {
    let at = purlis_core::worktree::locate(here.plane.root(), &here.cwd)?;
    crate::gitask::told(
        crate::gitask::forwarded(
            &at.workspace,
            work(&at),
            crate::gitask::A_WORKTREE_TAKES_AT_MOST,
        ),
        say,
    )
}

/// The piece `at` names, in the project at `root`.
fn piece_of<'a>(
    root: &'a std::path::Path,
    at: &'a purlis_core::worktree::Located,
) -> purlis_core::pieceupdate::Piece<'a> {
    purlis_core::pieceupdate::Piece {
        root,
        ws: &at.workspace,
        repo: &at.repo,
        piece: &at.piece,
    }
}

/// In a chat the app started, `work` handed to the app and its answer printed; `None` where no
/// app took it, so it runs here.
fn ran_by_the_app(
    at: &purlis_core::worktree::Located,
    work: purlis_core::hookwire::GitWork,
    say: &mut dyn FnMut(purlis_core::repocmd::Say),
) -> Option<u8> {
    crate::gitask::told(
        crate::gitask::forwarded_hearing(
            &at.workspace,
            work,
            crate::gitask::A_PIECE_UPDATE_TAKES_AT_MOST,
            say,
        ),
        say,
    )
}
