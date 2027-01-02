// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Where a persona chat works: the asking chat's folder, another workspace, or a worktree of
//! its own on a branch of its own (#1453, spec #1434).
//!
//! A dispatch may say where with `--in`: `workspace:<name>` for another workspace of the
//! project, `worktree` for a new worktree of the repo the asking chat works in, or `here` for
//! the asking chat's folder. With none of them, the persona's own `dispatch-isolation:
//! worktree` is its default, and without that the chat works where the asking chat does. `here`
//! is how that folder is asked for of a persona that isolates (#9733).
//!
//! **A chat whose workspace holds its clones in subfolders** (#3903, from #3897 concern 4)
//! works in no repo itself, so `worktree` is cut from the workspace's one clone, and where it
//! holds several, `worktree:<repo>` names which. Such a worktree is cut as `purlis worktree
//! add` cuts one ([`Repo::from_default`]), and the task commits, updates and pushes it by the
//! same brokered `purlis worktree` words.
//!
//! **A branch that is there already** is named after an `@` (#10313): `worktree@<branch>`,
//! `worktree:<repo>@<branch>`, and either after `workspace:<name>:`. It is fetched from `origin`
//! and checked out in a worktree of the task's own, so a task can finish an open pull request.
//! Naming it gives no permission to push it: that stays the person's to allow (ADR 0128).
//!
//! **A branch of its own in another workspace** is both words at once (#1472):
//! `workspace:<name>:worktree`, or `workspace:<name>:worktree:<repo>`. And **a handoff**,
//! which takes no `--in` and names its workspace in its own command, reads its persona's
//! `dispatch-isolation` there ([`ground_of_a_handoff`]).
//!
//! # What the ask chooses, and what it never does
//!
//! **A word, and nothing else.** The ask says `worktree`, or a workspace's name, and at most
//! the name of a clone in the asking chat's own workspace (`worktree:<repo>`, #3903), and of a
//! branch its remote has already (#10313). It names no folder: there is no field to name one in. Which workspace a worktree is
//! cut in is the app's own record of where the asking chat stands ([`repo_of`]); what the
//! worktree's folder and branch are called is purlis's ([`piece_name`]), from the task's name
//! and the dispatch's own id, so two worktree tasks never share either; and a workspace is
//! looked up among the ones the project has, reached through no link ([`workspace_folder`]).
//!
//! # A worktree's life
//!
//! The app cuts it, never the chat, and by the brokered route
//! ([`crate::gitbroker::in_a_checked_clone`]): a sandboxed chat in a branch folder may not
//! write its clone's `.git` (the folder's own record there, `.git/worktrees/<name>`, on every
//! harness), and git run for it reads no configuration it could have shaped. The persona chat
//! starts in it and commits on its branch. **purlis merges nothing for it by itself, and no
//! chat can have purlis merge it.** The report names the branch from the dispatch's record, which
//! the app wrote.
//!
//! It goes one of three ways, and the first two are the person's own acts, from the window
//! (#1511). The person merges its branch into the branch it was cut from ([`merge_asked`],
//! [`merge`]): a fast-forward or nothing, of the commit they were shown, so a merge that does
//! not apply cleanly changes nothing and says why. The person discards its folder, after
//! being shown what goes with it ([`at_risk`], [`discard`]); its branch stays unless git finds
//! it merged, so no commit is lost by a discard (ADR 0072 §4: deleting a branch that holds
//! work is never purlis's act). Or purlis finds its branch merged and takes it away itself
//! ([`tidy`]): asked when its chat closes, when the project is opened and after the person's
//! merge, never on a timer, and only by git's safe removal, which leaves a folder holding
//! anything uncommitted exactly where it is.

use std::path::{Path, PathBuf};

use crate::chatpiece::{self, Cut};
use crate::dispatchrecord::{self, Record, Removed};
use crate::worktree::{self, git, name, standing};

/// `--in here`: the asking chat's folder, whatever the persona's default is (#9733).
pub const HERE: &str = "here";

/// `--in worktree`.
pub const WORKTREE: &str = "worktree";

/// What `--in` puts before a workspace's name.
pub const WORKSPACE: &str = "workspace:";

/// What `--in` puts before the name of the clone a worktree is cut from (#3903).
pub const WORKTREE_OF: &str = "worktree:";

/// What `--in` puts between a worktree's word and the branch it is to stand on (#10313).
pub const ON: char = '@';

/// The persona key that makes a worktree its chats' default place to work.
pub const ISOLATION_KEY: &str = "dispatch-isolation";

/// Where a dispatch asks to work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Where {
    /// The asking chat's own folder, said rather than left out (#9733): a persona's own
    /// default fills silence only, so this one is never moved to a branch.
    Here,
    /// Another workspace of the project, by name.
    Workspace(String),
    /// A new worktree of the repo the asking chat works in, or of the clone of its workspace
    /// named here (#3903): a clone's folder name, which [`asked`] held to a repo's name.
    Worktree(Option<String>),
    /// A new worktree of a repo of another workspace of the project (#1472): the workspace by
    /// name, and the clone where the dispatch names one.
    WorktreeThere {
        workspace: String,
        repo: Option<String>,
    },
    /// A new worktree on a branch the repo's remote has already (#10313), of the clone
    /// [`Where::Worktree`] or [`Where::WorktreeThere`] would be cut from.
    WorktreeOn {
        workspace: Option<String>,
        repo: Option<String>,
        branch: String,
    },
}

/// Why a persona chat is not started where it was asked to work. Each is a sentence the
/// asking chat reads ([`Refused::say`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// `--in` holds none of its words.
    Word(String),
    /// What follows `workspace:` cannot name a workspace.
    WorkspaceName(String),
    /// The project has no such workspace.
    NoWorkspace(String),
    /// The workspace's folder is reached through a link, or lands outside the project.
    WorkspaceElsewhere(String),
    /// The asking chat does not stand in a repo, so there is nothing to cut a worktree of.
    NotInARepo,
    /// What follows `worktree:` cannot name a repo's clone (#3903).
    RepoName(String),
    /// What follows `@` cannot name a branch (#10313).
    BranchName(String),
    /// The branch named is the one the remote names its default (#10313): work on it is not a
    /// task's to push.
    TheDefault { repo: String, branch: String },
    /// The asking chat's workspace holds several clones and the dispatch named none (#3903).
    WhichRepo {
        workspace: String,
        repos: Vec<String>,
    },
    /// The asking chat's workspace holds no clone by the name the dispatch gave (#3903).
    NoSuchRepo {
        workspace: String,
        repo: String,
        repos: Vec<String>,
    },
    /// A branch was asked for in the workspace the dispatch named (#1472), and that
    /// workspace does not say which repo's: it holds no clone, several and none was named, or
    /// none by the name given.
    NoRepoThere {
        workspace: String,
        named: Option<String>,
        repos: Vec<String>,
    },
    /// The worktree was not cut, and why, in the words of what refused it.
    Cut(String),
    /// The clone has a remote, and neither it nor what the clone last fetched of it says which
    /// branch is its default, so no branch was cut (#7870): a task is never started from the
    /// commit the clone happens to be on. `why` is what stopped each.
    NoRemoteDefault { repo: String, why: String },
    /// A chat nobody is at asked to start a chat in another workspace, and no grant that
    /// already stands covers the pair (D-1453-16).
    NobodyToAsk {
        workspace: String,
        /// The asking chat's persona; none for a chat on no persona.
        asking: Option<String>,
        /// The persona asked for; none for a chat on no persona dispatching to none.
        target: Option<String>,
    },
}

impl Refused {
    /// The sentence the asking chat reads: what was refused, and what to do instead.
    pub fn say(&self) -> String {
        match self {
            Self::Word(word) => format!(
                "--in is `{HERE}`, `{WORKTREE}`, `{WORKTREE_OF}<repo>` or `{WORKSPACE}<name>`, \
                 not '{}'. With `--in {HERE}` the new chat works in this chat's folder.",
                crate::shown::short(word)
            ),
            Self::BranchName(name) => format!(
                "'{}' cannot name a branch, so nothing is cut. `--in {WORKTREE}{ON}<branch>` \
                 names one the repo's remote has already, without `origin/`.",
                crate::shown::short(name)
            ),
            Self::TheDefault { repo, branch } => format!(
                "'{}' is the branch {}'s remote names its default, and no task is started on it. \
                 `--in {WORKTREE}` cuts a new branch from it.",
                crate::shown::short(branch),
                crate::shown::short(repo),
            ),
            Self::RepoName(name) => format!(
                "'{}' cannot name a repo, so nothing is cut. A repo is named by its clone's \
                 folder in the workspace, and by nothing else.",
                crate::shown::short(name)
            ),
            Self::WhichRepo { workspace, repos } => format!(
                "workspace '{}' holds more than one repo's clone ({}), so `--in {WORKTREE}` \
                 does not say which one to cut a branch from. Name one: `--in \
                 {WORKTREE_OF}<repo>`, \
                 such as `--in {WORKTREE_OF}{}`.",
                crate::shown::short(workspace),
                crate::taskchanges::listed(repos),
                repos.first().map_or("", String::as_str),
            ),
            Self::NoSuchRepo {
                workspace,
                repo,
                repos,
            } if repos.is_empty() => format!(
                "workspace '{}' holds no clone called '{}', nor any other repo's clone, so \
                 nothing is cut. Leave out `--in` and the new chat works in this chat's folder.",
                crate::shown::short(workspace),
                crate::shown::short(repo),
            ),
            Self::NoSuchRepo {
                workspace,
                repo,
                repos,
            } => format!(
                "workspace '{}' holds no clone called '{}', so nothing is cut. Its clones are \
                 {}: name one with `--in {WORKTREE_OF}<repo>`.",
                crate::shown::short(workspace),
                crate::shown::short(repo),
                crate::taskchanges::listed(repos),
            ),
            Self::WorkspaceName(name) => format!(
                "'{}' cannot name a workspace, so no chat is started there. A workspace is \
                 named by its folder under `workspaces/`, and by nothing else.",
                crate::shown::short(name)
            ),
            Self::NoWorkspace(name) => format!(
                "this project has no workspace '{}'. List the workspaces with `purlis \
                 workspace list`, then dispatch into one of them.",
                crate::shown::short(name)
            ),
            Self::WorkspaceElsewhere(name) => format!(
                "workspace '{}' is reached through a link, or does not land inside this \
                 project, so no chat is started there.",
                crate::shown::short(name)
            ),
            Self::NotInARepo => "a worktree is cut from the repo the asking chat works in, and \
                                 this chat works in no repo's clone: this folder is not a git \
                                 repository purlis cuts worktrees of. Dispatch it from a chat \
                                 that works in a repo, or leave out `--in worktree` and the new \
                                 chat works in this chat's folder."
                .to_owned(),
            Self::NoRepoThere {
                workspace,
                named,
                repos,
            } => {
                let ws = crate::shown::short(workspace);
                let form = format!("--in {WORKSPACE}{ws}:{WORKTREE_OF}<repo>");
                if repos.is_empty() {
                    format!(
                        "workspace '{ws}' holds no repo's clone, so no branch is cut there. \
                         Leave out `:{WORKTREE}` and the new chat works in that workspace's \
                         folder."
                    )
                } else if let Some(named) = named {
                    format!(
                        "workspace '{ws}' holds no clone called '{}', so nothing is cut. Its \
                         clones are {}: name one with `{form}`.",
                        crate::shown::short(named),
                        crate::taskchanges::listed(repos),
                    )
                } else {
                    format!(
                        "workspace '{ws}' holds more than one repo's clone ({}), so `:{WORKTREE}` \
                         does not say which one to cut a branch from. Name one: `{form}`.",
                        crate::taskchanges::listed(repos),
                    )
                }
            }
            // What refused it may be git's own words, on several lines and with no full
            // stop: said here as one line that ends in one.
            Self::Cut(why) => format!(
                "purlis could not cut a worktree for this task: {}.",
                why.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_end_matches('.')
            ),
            Self::NoRemoteDefault { repo, why } => format!(
                "purlis could not tell which branch {}'s remote names its default ({}), so it \
                 cut no branch for this task: it never starts one from the commit the clone is \
                 on. Check that the remote answers (`purlis sync` fetches it), then dispatch the \
                 task again.",
                crate::shown::short(repo),
                why.trim_end_matches('.')
            ),
            Self::NobodyToAsk {
                workspace,
                asking,
                target,
            } => {
                let workspace = crate::shown::short(workspace);
                let pair = match (asking, target) {
                    // Its own persona: no grant is ever kept for a persona's dispatch to
                    // itself, so there is none to point at and none to go and make.
                    (Some(asking), Some(target)) if asking == target => {
                        return format!(
                            "this chat runs with its harness's permission prompts off, so \
                             nobody is here to answer for it, and such a chat starts no chat \
                             as its own persona in another workspace ('{workspace}'): a \
                             chat's own persona needs no grant, so none can stand for it, \
                             and with nobody here that rule does not carry a chat into \
                             another workspace. The person can start it from this chat's menu. \
                             Leave out `--in` and the new chat works in this chat's folder."
                        );
                    }
                    (Some(asking), Some(target)) => format!(
                        "no grant that already stands lets {} chats dispatch to {}",
                        crate::shown::short(asking),
                        crate::shown::short(target)
                    ),
                    _ => "it runs as no persona, which no standing grant covers".to_owned(),
                };
                format!(
                    "this chat runs with its harness's permission prompts off, so nobody is \
                     here to answer for it, and such a chat starts a chat in another workspace \
                     ('{workspace}') only under a grant that already stands: {pair}. Only a \
                     person makes one, under {}: for themselves on this machine or for this \
                     project, in that workspace or in any. Until then, leave out `--in` and \
                     the new chat works in this chat's folder.",
                    crate::dispatchunattended::SETTINGS
                )
            }
        }
    }
}

impl Refused {
    /// The same refusal as the **person** reads it, where they chose the place in the window's
    /// "Ask <persona>…" dialog: of a branch of its own and its folder (ADR 0072 §4), and with
    /// no flag of a command in it.
    pub fn in_window(&self) -> String {
        match self {
            Self::Word(word) => format!(
                "'{}' is not a place a chat can be started in.",
                crate::shown::short(word)
            ),
            Self::WorkspaceName(name) => format!(
                "'{}' cannot name a workspace, so no chat was started there.",
                crate::shown::short(name)
            ),
            Self::NoWorkspace(name) => format!(
                "This project has no workspace '{}', so no chat was started there.",
                crate::shown::short(name)
            ),
            Self::WorkspaceElsewhere(name) => format!(
                "Workspace '{}' is reached through a link, or does not land inside this \
                 project, so no chat was started there.",
                crate::shown::short(name)
            ),
            Self::NotInARepo => "That chat works in no repo, so there is none to cut a branch \
                                 of its own from. Choose that chat's folder, or ask from a chat \
                                 that works in a repo."
                .to_owned(),
            Self::RepoName(name) => format!(
                "'{}' cannot name a repo, so no branch was cut.",
                crate::shown::short(name)
            ),
            Self::BranchName(name) => format!(
                "'{}' cannot name a branch, so no chat was started.",
                crate::shown::short(name)
            ),
            Self::TheDefault { repo, branch } => format!(
                "'{}' is {}'s default branch, so no chat was started on it.",
                crate::shown::short(branch),
                crate::shown::short(repo),
            ),
            Self::WhichRepo { repos, .. } => format!(
                "That chat's workspace holds more than one repo ({}), so there is no one repo \
                 to cut a branch of its own from. Ask from a chat that works in one of them, or \
                 choose that chat's folder.",
                crate::taskchanges::listed(repos),
            ),
            Self::NoSuchRepo { repo, .. } => format!(
                "That chat's workspace holds no repo called '{}', so no branch was cut.",
                crate::shown::short(repo)
            ),
            Self::NoRepoThere {
                workspace,
                named,
                repos,
            } => {
                let ws = crate::shown::short(workspace);
                if repos.is_empty() {
                    // Read before anything is asked too, under the dialog's tick.
                    format!("Workspace '{ws}' holds no repo, so no branch can be cut there.")
                } else if let Some(named) = named {
                    format!(
                        "Workspace '{ws}' holds no repo called '{}', only {}, so no branch was \
                         cut there.",
                        crate::shown::short(named),
                        crate::taskchanges::listed(repos),
                    )
                } else {
                    format!(
                        "Workspace '{ws}' holds more than one repo ({}), so no branch was cut \
                         there. Choose which repo to cut it from.",
                        crate::taskchanges::listed(repos),
                    )
                }
            }
            Self::Cut(why) => format!(
                "purlis could not cut a branch for this task: {}.",
                why.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim_end_matches('.')
            ),
            Self::NoRemoteDefault { repo, why } => format!(
                "purlis could not tell which branch {}'s remote names its default ({}), so no \
                 branch was cut. Check that the remote answers, then try again.",
                crate::shown::short(repo),
                why.trim_end_matches('.')
            ),
            // The person at a chat's tab is at it: this is never theirs to read.
            Self::NobodyToAsk { .. } => self.say(),
        }
    }
}

/// What `--in` asks for, or nothing where it was left out.
pub fn asked(raw: Option<&str>) -> Result<Option<Where>, Refused> {
    let Some(word) = raw.map(str::trim).filter(|word| !word.is_empty()) else {
        return Ok(None);
    };
    if word == HERE {
        return Ok(Some(Where::Here));
    }
    // Only a worktree's word takes a branch: any other `@` is left where it is, and refused
    // there.
    if let Some((place, branch)) = word.split_once(ON) {
        let on = match asked(Some(place)) {
            Ok(Some(Where::Worktree(repo))) => Some((None, repo)),
            Ok(Some(Where::WorktreeThere { workspace, repo })) => Some((Some(workspace), repo)),
            _ => None,
        };
        if let Some((workspace, repo)) = on {
            if !name::plain_branch(branch) {
                return Err(Refused::BranchName(branch.to_owned()));
            }
            return Ok(Some(Where::WorktreeOn {
                workspace,
                repo,
                branch: branch.to_owned(),
            }));
        }
    }
    if word == WORKTREE {
        return Ok(Some(Where::Worktree(None)));
    }
    if let Some(repo) = word.strip_prefix(WORKTREE_OF) {
        return Ok(Some(Where::Worktree(Some(clone_named(repo)?))));
    }
    let Some(named) = word.strip_prefix(WORKSPACE) else {
        return Err(Refused::Word(word.to_owned()));
    };
    // `workspace:<name>:worktree[:<repo>]` asks for a branch of its own there (#1472). Any
    // other `:` is left in the name, which no workspace's holds, and is refused as one.
    let there = named
        .split_once(':')
        .and_then(|(ws, rest)| match rest.strip_prefix(WORKTREE_OF) {
            Some(repo) => Some((ws, Some(repo))),
            None => (rest == WORKTREE).then_some((ws, None)),
        });
    let workspace = there.map_or(named, |(ws, _)| ws);
    if !crate::contain::workspace_name_ok(workspace) {
        return Err(Refused::WorkspaceName(workspace.to_owned()));
    }
    Ok(Some(match there {
        None => Where::Workspace(workspace.to_owned()),
        Some((_, repo)) => Where::WorktreeThere {
            workspace: workspace.to_owned(),
            repo: repo.map(clone_named).transpose()?,
        },
    }))
}

/// `repo` as a clone's folder name, as a workspace's clones are listed by ([`crate::repos`]):
/// never a path, and never purlis's own `.worktrees`.
fn clone_named(repo: &str) -> Result<String, Refused> {
    if !crate::contain::repo_name_ok(repo) || repo.starts_with('.') {
        return Err(Refused::RepoName(repo.to_owned()));
    }
    Ok(repo.to_owned())
}

/// Whether the definition of `persona`, with its chain applied, makes a worktree its chats'
/// default place to work (`dispatch-isolation: worktree`).
pub fn isolates(root: &Path, persona: &str) -> bool {
    crate::personagrant::resolve(root, persona).is_some_and(|resolved| {
        resolved
            .get(ISOLATION_KEY)
            .is_some_and(|value| crate::memstore::py_strip(value) == WORKTREE)
    })
}

/// The workspace `name` asks for, **by the name its own folder has**, and that folder, for a
/// chat to start in: a name that can be one, a folder that is there, and no link on the way to
/// it ([`worktree::confine::workspace_dir`]).
///
/// **The name answered is the directory's own entry, never the one asked.** On a volume that
/// folds case, `BETA` opens the folder `beta`; the limits, the record, the badge and where the
/// chat is filed are all looked up by name, so each would miss `beta`'s under `BETA`. So the
/// entry under `workspaces/` is read, and its name is the one used from here on.
pub fn workspace_folder(root: &Path, name: &str) -> Result<(String, PathBuf), Refused> {
    use worktree::confine::Outside;
    let refused = |outside: Outside, name: &str| match outside {
        Outside::NotAWorkspaceName(_) => Refused::WorkspaceName(name.to_owned()),
        Outside::NoWorkspace { .. } => Refused::NoWorkspace(name.to_owned()),
        Outside::NotInPlane { .. }
        | Outside::ThroughALink { .. }
        | Outside::WalksUp { .. }
        | Outside::NotInWorkspace { .. } => {
            // A folder that is simply not there reads as a link nowhere to the walk; said as
            // what it is.
            if root
                .join("workspaces")
                .join(name)
                .symlink_metadata()
                .is_err()
            {
                Refused::NoWorkspace(name.to_owned())
            } else {
                Refused::WorkspaceElsewhere(name.to_owned())
            }
        }
    };
    let folder =
        worktree::confine::workspace_dir(root, name).map_err(|outside| refused(outside, name))?;
    let own = own_entry(root, name).ok_or_else(|| Refused::NoWorkspace(name.to_owned()))?;
    if own == name {
        return Ok((own, folder));
    }
    // Asked again of the entry's own name, which is the one every later read uses.
    worktree::confine::workspace_dir(root, &own)
        .map(|folder| (own.clone(), folder))
        .map_err(|outside| refused(outside, &own))
}

/// The entry under `workspaces/` that `name` opens: `name` itself where a folder is called
/// exactly that, else the one entry that differs from it only in the case of its letters, on a
/// volume that folds case. `None` where the directory cannot be read or holds neither.
fn own_entry(root: &Path, name: &str) -> Option<String> {
    let entries: Vec<String> = std::fs::read_dir(root.join("workspaces"))
        .ok()?
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    if entries.iter().any(|entry| entry == name) {
        return Some(name.to_owned());
    }
    let mut folded = entries.into_iter().filter(|entry| {
        entry.eq_ignore_ascii_case(name) && crate::contain::workspace_name_ok(entry)
    });
    match (folded.next(), folded.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

/// A repo's clone in a workspace: what a worktree is cut from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    pub workspace: String,
    pub repo: String,
    /// The worktree of this repo the asking chat stands in, by its piece's name, where it
    /// stands in one (#1472): its task is cut from the branch that worktree is on. `None` for
    /// a chat standing in the clone itself.
    pub piece: Option<String>,
    /// Whether it is cut as `purlis worktree add` cuts one (#3903): from the branch the remote
    /// names its default, moved up to the clone's last sync of it; from its HEAD only where the
    /// clone has no remote, and refused where its remote does not say (#7870). Set where
    /// the asking chat does not stand in this clone: in its workspace's own folder, or in
    /// another clone of it. A chat that stands in the clone is cut from where it stands.
    pub from_default: bool,
    /// The branch its remote has already that the worktree is to stand on, where the dispatch
    /// named one (#10313): nothing is cut from anywhere then.
    pub on: Option<String>,
    /// **The branch `piece`'s worktree was on when its task began to wait for disk** (#8208),
    /// by [`stands_on`]: the task is cut from it though that worktree has gone since. `None` for a
    /// task cut at once, which reads the worktree itself.
    pub branch: Option<String>,
}

/// The repo a chat standing at `cwd` works in: the clone it stands in or below, or the clone
/// the worktree it stands in was cut from, in either layout ([`crate::repofolder`]), as
/// [`chatpiece::clone_at`] finds one; a chat at the project's root or outside the project works
/// in none.
///
/// **A chat in its workspace's own folder** (or a folder of it that is not purlis's) works in
/// the workspace's one clone, and `named` says which where it holds several (#3903). A chat in
/// one clone that names another clone of its workspace is cut from that one. Either is cut as
/// `purlis worktree add` cuts ([`Repo::from_default`]).
pub fn repo_of(root: &Path, cwd: Option<&Path>, named: Option<&str>) -> Result<Repo, Refused> {
    let cwd = cwd.ok_or(Refused::NotInARepo)?;
    match (stands_in(root, cwd), named) {
        (Ok(repo), None) => Ok(repo),
        (Ok(repo), Some(named)) if repo.repo == named => Ok(repo),
        (Ok(repo), Some(named)) => clone_of_workspace(root, &repo.workspace, Some(named)),
        (Err(refused), named) => match workspace_standing_in(root, cwd) {
            Some(workspace) => clone_of_workspace(root, &workspace, named),
            None => Err(refused),
        },
    }
}

/// The clone `cwd` stands in or below, or the one the worktree it stands in was cut from.
fn stands_in(root: &Path, cwd: &Path) -> Result<Repo, Refused> {
    if let Some(found) = worktree::locate(root, cwd) {
        return is_a_clone(
            root,
            Repo {
                workspace: found.workspace,
                repo: found.repo,
                piece: Some(found.piece),
                from_default: false,
                on: None,
                branch: None,
            },
        );
    }
    // A clone in either layout, as `chatpiece::clone_at` finds one: an old `<repo>` that a
    // `repos/<repo>` shadows is no clone, so a chat standing in it stands in its workspace.
    let found = crate::repofolder::locate(root, cwd).ok_or(Refused::NotInARepo)?;
    let the_repo = crate::repofolder::folder(root, &found.ws, &found.repo.name)
        .ok()
        .and_then(|folder| std::fs::canonicalize(folder).ok());
    if the_repo.is_none() || the_repo != std::fs::canonicalize(&found.repo.path).ok() {
        return Err(Refused::NotInARepo);
    }
    is_a_clone(
        root,
        Repo {
            workspace: found.ws,
            repo: found.repo.name,
            piece: None,
            from_default: false,
            on: None,
            branch: None,
        },
    )
}

/// The workspace whose own folder `cwd` is, or a folder of it that is not purlis's (no
/// `.worktrees`, no `.claude`): where a chat stands that works in the workspace and in no
/// clone of it.
fn workspace_standing_in(root: &Path, cwd: &Path) -> Option<String> {
    let (ws, rest) = under_workspaces(root, cwd)?;
    let purlis_s = rest.first().is_some_and(|first| first.starts_with('.'));
    (crate::contain::workspace_name_ok(&ws) && !purlis_s).then_some(ws)
}

/// `cwd` as the workspace it is under and the names below that workspace's folder.
fn under_workspaces(root: &Path, cwd: &Path) -> Option<(String, Vec<String>)> {
    let here = std::fs::canonicalize(cwd).ok()?;
    let workspaces = std::fs::canonicalize(root.join("workspaces")).ok()?;
    let rest = here.strip_prefix(&workspaces).ok()?;
    let mut parts = rest
        .components()
        .map(|part| part.as_os_str().to_str().map(str::to_owned));
    let ws = parts.next()??;
    let below = parts.collect::<Option<Vec<_>>>()?;
    Some((ws, below))
}

/// The clone of workspace `ws` a worktree is cut from: the one `named`, or its only one
/// (#3903). Its clones are the ones [`crate::repos::clones`] lists: the folders under
/// `repos/` or directly under the workspace that hold a `.git` of their own and are reached
/// through no link, as `purlis worktree add` finds a clone.
fn clone_of_workspace(root: &Path, ws: &str, named: Option<&str>) -> Result<Repo, Refused> {
    let repos = clones_in(root, ws)?;
    let chosen = match (named, repos.as_slice()) {
        (Some(named), _) if repos.iter().any(|repo| repo == named) => named.to_owned(),
        (Some(named), _) => {
            return Err(Refused::NoSuchRepo {
                workspace: ws.to_owned(),
                repo: named.to_owned(),
                repos,
            });
        }
        (None, [one]) => one.clone(),
        (None, []) => return Err(Refused::NotInARepo),
        (None, _) => {
            return Err(Refused::WhichRepo {
                workspace: ws.to_owned(),
                repos,
            });
        }
    };
    is_a_clone(
        root,
        Repo {
            workspace: ws.to_owned(),
            repo: chosen,
            piece: None,
            from_default: true,
            on: None,
            branch: None,
        },
    )
}

/// The clones of workspace `ws` a worktree can be cut from, by their folders' names.
fn clones_in(root: &Path, ws: &str) -> Result<Vec<String>, Refused> {
    Ok(crate::repos::clones(root, ws)
        .map_err(|_| Refused::NotInARepo)?
        .repos
        .into_iter()
        .map(|clone| clone.name)
        .filter(|name| crate::contain::repo_name_ok(name) && name != worktree::DIR_NAME)
        .collect())
}

/// **What can be said of a branch of its own before one is asked for** (#9733, #3912): what the
/// window's "Ask <persona>…" dialog draws its choice from, so the window reads no folder
/// itself. Read as [`ground`] reads a place, and cuts nothing. What git itself refuses is still
/// said at the cut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchThere {
    /// The clones a branch can be cut from. With two or more, the dialog asks which.
    pub repos: Vec<String>,
    /// The clone the asking chat itself stands in, whose branch is cut from where it stands.
    pub stands_in: Option<String>,
    /// Why no branch can be cut there. Several clones is no refusal: one of them is named.
    pub refused: Option<Refused>,
}

/// [`BranchThere`] for a chat standing at `cwd`: what `worktree` and `worktree:<repo>` come to.
pub fn branch_here(root: &Path, cwd: Option<&Path>) -> BranchThere {
    let standing = cwd.and_then(|cwd| stands_in(root, cwd).ok());
    let workspace = standing.as_ref().map_or_else(
        || cwd.and_then(|cwd| workspace_standing_in(root, cwd)),
        |repo| Some(repo.workspace.clone()),
    );
    BranchThere {
        repos: workspace
            .and_then(|ws| clones_in(root, &ws).ok())
            .unwrap_or_default(),
        stands_in: standing.map(|repo| repo.repo),
        refused: repo_of(root, cwd, None)
            .err()
            .filter(|refused| !matches!(refused, Refused::WhichRepo { .. })),
    }
}

/// [`BranchThere`] in workspace `ws`, which the person may name, for a chat standing at `cwd`:
/// what `workspace:<ws>:worktree` and `workspace:<ws>:worktree:<repo>` come to (#9727).
pub fn branch_there(root: &Path, ws: &str, cwd: Option<&Path>) -> BranchThere {
    let found = repo_there(root, ws, cwd, None);
    BranchThere {
        repos: clones_in(root, ws).unwrap_or_default(),
        stands_in: cwd
            .and_then(|cwd| stands_in(root, cwd).ok())
            .filter(|repo| repo.workspace == ws)
            .map(|repo| repo.repo),
        // Several clones is no refusal: one of them is named.
        refused: found.err().filter(
            |refused| !matches!(refused, Refused::NoRepoThere { repos, .. } if !repos.is_empty()),
        ),
    }
}

/// `repo` where its names can be a workspace's and a repo's and its clone holds a `.git`.
fn is_a_clone(root: &Path, repo: Repo) -> Result<Repo, Refused> {
    let named = crate::contain::workspace_name_ok(&repo.workspace)
        && crate::contain::repo_name_ok(&repo.repo)
        && repo.repo != worktree::DIR_NAME;
    let there = named
        && crate::repofolder::folder(root, &repo.workspace, &repo.repo)
            .is_ok_and(|clone| clone.join(".git").symlink_metadata().is_ok());
    if there {
        Ok(repo)
    } else {
        Err(Refused::NotInARepo)
    }
}

/// How many characters of a dispatch's id end its worktree's name: forty bits of the id's
/// random half, which no two dispatches of a project are expected to share.
const ID_TAIL: usize = 8;

/// What a task's name becomes where nothing of it can be part of a branch's name.
const UNNAMED: &str = "task";

/// **The name of a worktree task's folder and of its branch**: the task's name as a branch
/// name can carry it ([`name::slug`]), then the end of the dispatch's own id. `id` is the
/// dispatch record's ULID ([`dispatchrecord::mint`]).
///
/// purlis's own, whole: nothing a chat sends is read as a path or a branch here. A task's name
/// is a chat's word, and the slug keeps of it only letters, digits, `.`, `_` and `-`, so a
/// name holding `/` or `..` names a folder beside its siblings and nowhere else. The id's tail
/// is what makes two tasks called the same two folders and two branches.
pub fn piece_name(task: &str, id: &str) -> String {
    let tail = id_tail(id);
    let said = name::slug(task).unwrap_or_else(|| UNNAMED.to_owned());
    let named = format!("{said}-{tail}");
    // A task called `aux.rs fix` slugs to a name whose stem before its first dot is a device
    // on Windows, which the cut refuses. The task is not refused for what it was called: its
    // folder is named for the dispatch alone.
    if crate::contain::mintable(&named).is_ok() {
        named
    } else {
        format!("{UNNAMED}-{tail}")
    }
}

/// The end of a dispatch's id as its worktree's name carries it: its last [`ID_TAIL`]
/// characters, lowercased.
fn id_tail(id: &str) -> String {
    id.chars()
        .rev()
        .take(ID_TAIL)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Where a persona chat is to work, resolved against the project: every question that needs
/// no git, asked before anything is decided or cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ground {
    /// The asking chat's own folder.
    Asker {
        /// Set where the persona's own default was a worktree and none could be cut without
        /// being asked more: the default gives way, and the asking chat is told why.
        gave_way: Option<GaveWay>,
    },
    /// Another workspace's folder.
    Workspace { name: String, folder: PathBuf },
    /// A new worktree of this repo.
    Worktree(Repo),
}

/// Why a persona's default worktree gave way to the folder the chat would work in anyway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GaveWay {
    /// There is no repo to cut one from.
    NoRepo,
    /// The workspace holds these clones, and nothing says which of them (#9734).
    SeveralRepos(Vec<String>),
}

impl From<Refused> for GaveWay {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::WhichRepo { repos, .. } => Self::SeveralRepos(repos),
            Refused::NoRepoThere {
                named: None, repos, ..
            } if !repos.is_empty() => Self::SeveralRepos(repos),
            _ => Self::NoRepo,
        }
    }
}

impl Ground {
    /// The workspace the chat will work in, where that is not simply the asking chat's.
    pub fn workspace(&self) -> Option<&str> {
        match self {
            Self::Asker { .. } => None,
            Self::Workspace { name, .. } => Some(name),
            Self::Worktree(repo) => Some(&repo.workspace),
        }
    }
}

/// Where the dispatch `asked` for, to `persona`, from a chat standing at `cwd`, comes to.
///
/// **What the dispatch names wins; the persona's default only fills its silence.** `here` is
/// the asking chat's folder for a persona that isolates too (#9733). A worktree
/// the dispatch asked for and that cannot be cut is a refusal. A worktree that is only the
/// persona's default, for an asking chat that works in no one repo, gives way to the asking
/// chat's folder: a default that refused every dispatch from a chat outside a repo would be a
/// persona nobody at the project's root could reach.
pub fn ground(
    root: &Path,
    asked: Option<Where>,
    persona: Option<&str>,
    cwd: Option<&Path>,
) -> Result<Ground, Refused> {
    match asked {
        Some(Where::Here) => Ok(Ground::Asker { gave_way: None }),
        Some(Where::Workspace(asked)) => {
            let (name, folder) = workspace_folder(root, &asked)?;
            Ok(Ground::Workspace { name, folder })
        }
        Some(Where::Worktree(named)) => repo_of(root, cwd, named.as_deref()).map(Ground::Worktree),
        Some(Where::WorktreeThere { workspace, repo }) => {
            let (name, _) = workspace_folder(root, &workspace)?;
            repo_there(root, &name, cwd, repo.as_deref()).map(Ground::Worktree)
        }
        Some(Where::WorktreeOn {
            workspace,
            repo,
            branch,
        }) => {
            let found = match workspace {
                None => repo_of(root, cwd, repo.as_deref())?,
                Some(workspace) => {
                    let (name, _) = workspace_folder(root, &workspace)?;
                    repo_there(root, &name, cwd, repo.as_deref())?
                }
            };
            Ok(Ground::Worktree(Repo {
                on: Some(branch),
                ..found
            }))
        }
        None if persona.is_some_and(|persona| isolates(root, persona)) => {
            Ok(match repo_of(root, cwd, None) {
                Ok(repo) => Ground::Worktree(repo),
                Err(refused) => Ground::Asker {
                    gave_way: Some(refused.into()),
                },
            })
        }
        None => Ok(Ground::Asker { gave_way: None }),
    }
}

/// The clone of workspace `ws`, which the dispatch named, that a branch is cut from (#1472):
/// the one the asking chat stands in where that is a clone of `ws`, so it is cut from where
/// that chat stands, else the one `named`, or the workspace's only one, cut as `purlis
/// worktree add` cuts.
fn repo_there(
    root: &Path,
    ws: &str,
    cwd: Option<&Path>,
    named: Option<&str>,
) -> Result<Repo, Refused> {
    let standing = cwd
        .and_then(|cwd| stands_in(root, cwd).ok())
        .filter(|repo| repo.workspace == ws && named.is_none_or(|named| named == repo.repo));
    if let Some(repo) = standing {
        return Ok(repo);
    }
    let there = |named: Option<&str>, repos| Refused::NoRepoThere {
        workspace: ws.to_owned(),
        named: named.map(str::to_owned),
        repos,
    };
    clone_of_workspace(root, ws, named).map_err(|refused| match refused {
        Refused::WhichRepo { repos, .. } => there(None, repos),
        Refused::NoSuchRepo { repo, repos, .. } => there(Some(&repo), repos),
        Refused::NotInARepo => there(named, Vec::new()),
        other => other,
    })
}

/// **Where a handoff into workspace `ws` works** (#1472), for `persona`, from a chat standing
/// at `cwd`. A handoff says where its work goes by the workspace its own command names, and
/// takes no `--in`. So its persona's `dispatch-isolation: worktree` speaks for the rest: its
/// chat gets a branch of its own of that workspace's repo. Where the workspace does not say
/// which repo (it holds no clone, several, or is not made yet), the default gives way to the
/// workspace's folder, and the asking chat is told ([`handoff_fell_back_note`]).
pub fn ground_of_a_handoff(
    root: &Path,
    ws: &str,
    persona: Option<&str>,
    cwd: Option<&Path>,
) -> Ground {
    if !persona.is_some_and(|persona| isolates(root, persona)) {
        return Ground::Asker { gave_way: None };
    }
    workspace_folder(root, ws)
        .and_then(|(name, _)| repo_there(root, &name, cwd, None))
        .map_or_else(
            |refused| Ground::Asker {
                gave_way: Some(refused.into()),
            },
            Ground::Worktree,
        )
}

/// What the asking chat is told where a handoff's persona default gave way.
pub fn handoff_fell_back_note(persona: &str, ws: &str) -> String {
    format!(
        "persona '{}' works in a worktree of its own by default, and workspace '{}' holds no \
         one repo to cut one from, so the new chat works in the workspace's folder",
        crate::shown::short(persona),
        crate::shown::short(ws)
    )
}

/// `message`, a first message purlis stamped, with `line` as one more line of purlis's own
/// above the blank line that ends them: whole, on one line, every hidden character marked.
pub fn under_the_stamp(message: &str, line: &str) -> String {
    let line = crate::shown::one_line(line, crate::shown::NO_CLIP);
    message.replacen("\n\n", &format!("\n⟨{line}⟩\n\n"), 1)
}

/// What the asking chat is told where the persona's default worktree gave way, and, where the
/// workspace holds several repos, how to name the one to cut it from (#9734).
pub fn fell_back_note(persona: &str, why: &GaveWay) -> String {
    let persona = crate::shown::short(persona);
    match why {
        GaveWay::NoRepo => format!(
            "persona '{persona}' works in a worktree of its own by default, and this chat works \
             in no repo to cut one from, so the new chat works in this chat's folder"
        ),
        GaveWay::SeveralRepos(repos) => format!(
            "persona '{persona}' works in a worktree of its own by default, and this chat's \
             workspace holds more than one repo ({}), so the new chat works in this chat's \
             folder. `--in {WORKTREE_OF}<repo>` names the one to cut a worktree from",
            crate::taskchanges::listed(repos)
        ),
    }
}

/// Cuts the worktree of the task named `task`, dispatch `id`, off `repo`'s clone: purlis's
/// own name for the folder and the branch ([`piece_name`]), used exactly or refused, by the
/// brokered route. Where the dispatch named a branch the remote has already ([`Repo::on`]), the
/// folder alone is purlis's to name, and it stands on that branch.
///
/// **Never the next free name.** A folder or a branch already there under that name is a
/// refusal ([`worktree::Refusal::BranchTaken`], or git's own for the folder): the name holds
/// this dispatch's id, so something already carrying it is not a coincidence to step around.
pub fn cut(
    root: &Path,
    repo: &Repo,
    task: &str,
    id: &str,
    isolation: &git::Isolated,
) -> Result<Cut, Refused> {
    cut_freeing(root, repo, task, id, isolation, &worktree::frees_none)
}

/// [`cut`], where `frees` may take the folder that has the branch the dispatch named off it
/// ([`crate::forge::branchfree`]).
pub fn cut_freeing(
    root: &Path,
    repo: &Repo,
    task: &str,
    id: &str,
    isolation: &git::Isolated,
    frees: worktree::Frees<'_>,
) -> Result<Cut, Refused> {
    let piece = piece_name(task, id);
    // Asked before git is: `git worktree add` into a folder that is there and empty succeeds,
    // and a folder purlis did not make is not one it starts a chat in.
    let taken = worktree::path_for(root, &repo.workspace, &repo.repo, &piece)
        .map_err(|refusal| Refused::Cut(refusal.in_window()))?;
    if taken.symlink_metadata().is_ok() {
        return Err(Refused::Cut(format!(
            "something is already at the folder '{piece}' would take in {}, and purlis did \
             not put it there. Dispatch the task again: its worktree is named for the \
             dispatch, so the next one has another name.",
            repo.repo
        )));
    }
    // Cut on the asking chat's behalf, from a branch a chat can move: judged as that chat's
    // own checkout of it would be (qw387).
    let judged = |clone: &Path, start: &str, folder: &Path| {
        crate::cloneupdate::judged_cut(clone, start, folder, root, None).map_or(Ok(()), Err)
    };
    // The remote is asked over the task's own egress, never on the app's account (#3903).
    let hosts = if repo.from_default || repo.on.is_some() {
        crate::gitbroker::sandboxed_hosts(root).map_err(Refused::Cut)?
    } else {
        None
    };
    let refused = |refusal: worktree::Refusal| Refused::Cut(refusal.in_window());
    crate::gitbroker::in_a_checked_clone(root, &repo.workspace, &repo.repo, isolation, || {
        let (ws, name) = (&repo.workspace, &repo.repo);
        if repo.on.is_none() && !repo.from_default {
            let from = start_of(root, repo);
            return chatpiece::cut_vetted(root, ws, name, &piece, from.as_ref(), &judged)
                .map_err(refused);
        }
        // **As `purlis worktree add` cuts** (#3903): the same base, the same call. The remote is
        // asked before the clone's cut lock is taken, so a slow answer holds up no other cut.
        let clone = worktree::clone_dir(root, ws, name).map_err(refused)?;
        let has_origin = has_origin(&clone).map_err(|why| {
            Refused::Cut(format!(
                "purlis could not read whether {name} has a remote ({why}), so it cut no branch \
                 for this task"
            ))
        })?;
        if !has_origin && let Some(branch) = &repo.on {
            return Err(Refused::Cut(format!(
                "{name} has no remote `origin` to fetch {} from",
                crate::shown::short(branch)
            )));
        }
        if !has_origin {
            // A clone with no remote has no default to read: its own commit is all there is,
            // and that is said, never silent.
            return chatpiece::cut_vetted(root, ws, name, &piece, None, &judged)
                .map(|mut cut| {
                    cut.notes
                        .push(worktree::Note::FromHead { repo: name.clone() });
                    cut
                })
                .map_err(refused);
        }
        // **Never the clone's HEAD where it has a remote** (#7870): a clone left on someone's
        // branch, or weeks behind, is not where a task starts. The remote's default, fetched
        // now, or as last fetched, saying how long ago; refused, saying why, where neither is.
        let base = worktree::fresh::dispatch_base(root, &clone, "origin", hosts.as_deref())
            .map_err(|why| Refused::NoRemoteDefault {
                repo: name.clone(),
                why,
            })?;
        if let Some(branch) = &repo.on {
            if *branch == base.branch {
                return Err(Refused::TheDefault {
                    repo: name.clone(),
                    branch: branch.clone(),
                });
            }
            worktree::fresh::fetch_named(root, &clone, "origin", branch, hosts.as_deref())
                .map_err(Refused::Cut)?;
            let on = ("origin", branch.as_str());
            return chatpiece::cut_on(root, ws, name, &piece, on, &base.branch, (&judged, frees))
                .map(|mut cut| {
                    cut.notes
                        .extend(base.notes.into_iter().map(worktree::Note::Fresh));
                    cut
                })
                .map_err(refused);
        }
        chatpiece::cut_based(root, ws, name, &piece, &base.branch, &judged)
            .map(|(mut cut, fresh)| {
                cut.notes.extend(
                    base.notes
                        .into_iter()
                        .chain(fresh.notes)
                        .map(worktree::Note::Fresh),
                );
                cut
            })
            .map_err(refused)
    })
    .map_err(Refused::Cut)?
}

/// Whether the clone at `clone` names a remote `origin`, the one a dispatch asks for its
/// default branch (#7870). **Fails closed**: git that cannot read the clone's config is not "no
/// remote", which would cut the task from the clone's HEAD, but the reason the cut is refused.
fn has_origin(clone: &Path) -> Result<bool, String> {
    let read = git::run(clone, &["config", "--get", "remote.origin.url"], git::READ)
        .map_err(|why| why.to_string())?;
    match read.code {
        Some(0) => Ok(!read.line().trim().is_empty()),
        // `git config --get` says a key it does not have with 1, and nothing else.
        Some(1) if read.err.trim().is_empty() => Ok(false),
        _ => Err(format!(
            "git could not read its config: {}",
            read.err.lines().next().unwrap_or("").trim()
        )),
    }
}

/// **Where a task's worktree is cut from** (#1472): the branch the asking chat's own worktree
/// is on, where it stands in one of this repo, so the task sees that chat's commits. Read from
/// the clone's `git worktree list` (git's registry, by the piece's name), never from the
/// folder the chat writes. A worktree on no branch, one whose folder is gone, or none at all:
/// `None`, and the task is cut from the clone's HEAD as before. A repo the asking chat does
/// not stand in is cut as `purlis worktree add` cuts instead ([`cut`], #3903).
///
/// **A task that waited for disk is cut from the branch it was to be cut from** ([`Repo::branch`],
/// #8208), where its asking chat's worktree has gone meanwhile: never quietly from HEAD, which
/// lacks that chat's commits. A branch that has gone too fails the cut, which says so.
fn start_of(root: &Path, repo: &Repo) -> Option<worktree::Start> {
    let piece = repo.piece.as_deref()?;
    let stands = worktree::list(root, &repo.workspace, &repo.repo)
        .ok()
        .and_then(|listed| {
            listed
                .into_iter()
                .find(|listed| listed.piece == piece && listed.prunable.is_none())
        })
        .and_then(|found| {
            Some(worktree::Start {
                branch: found.branch?,
                tree: Some(found.path),
                at: None,
            })
        });
    stands.or_else(|| {
        Some(worktree::Start {
            branch: repo.branch.clone()?,
            tree: None,
            at: None,
        })
    })
}

/// **The branch a task of `repo` would be cut from now**, where its asking chat stands in a
/// worktree of it: what [`Repo::branch`] keeps while the task waits for disk (#8208).
/// Read as the cut reads it, in a clone checked first; `None` where it could not be.
pub fn stands_on(root: &Path, repo: &Repo, isolation: &git::Isolated) -> Option<String> {
    repo.piece.as_ref()?;
    crate::gitbroker::in_a_checked_clone(root, &repo.workspace, &repo.repo, isolation, || {
        start_of(root, repo).map(|start| start.branch)
    })
    .ok()
    .flatten()
}

/// Takes back a worktree whose chat did not start, by the route it was cut
/// ([`chatpiece::undo`]): git's safe removal, so anything that did land in it stays.
pub fn take_back(
    root: &Path,
    cut: &Cut,
    isolation: &git::Isolated,
) -> Result<chatpiece::Undone, String> {
    let (ws, repo, piece) = (&cut.workspace, &cut.repo, &cut.piece);
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        chatpiece::undo(root, cut)
    })
    .map_err(|not_run| NotDone::from(not_run).in_window(repo))?
    .map_err(|refusal| refusal.in_window())
}

/// Whether a chat a dispatch starts in the project at `root` starts sandboxed: the project's
/// sandbox is in force under this machine's policy. A persona chat never carries an opt-out
/// ([`crate::dispatchgrant::grants_for_a_dispatched_chat`]), so the project's answer is its.
pub fn starts_sandboxed(root: &Path) -> bool {
    crate::sandbox::Plane::read(root)
        .in_force(&crate::sandbox::policy::Locks::of(root))
        .is_some()
}

/// The command a sandboxed chat commits with in a worktree, where its own `git commit` is
/// refused (#1055): the app commits for it.
pub const COMMITS_WITH: &str = "purlis worktree commit";

/// The commands a sandboxed task brings its branch up to its base and pushes it with, which the
/// app runs for it (#3831, #3903): its worktree is a branch folder like any other.
pub const UPDATES_WITH: &str = "purlis worktree update";

/// See [`UPDATES_WITH`].
pub const PUSHES_WITH: &str = "purlis worktree push";

/// Who merges a task's own branch, as both chats are told (#1511, V100-67): a chat may ask for
/// a merge, and only the person performs one, from the window.
pub const MERGED_BY: &str = "only the person merges it, from the task's Changes in the window (a \
                             chat may ask them to)";

/// Who merges a handoff's own branch, as both chats are told (#1472): [`MERGED_BY`]'s rule,
/// naming where a handoff's row is, since it is no task.
pub const MERGED_BY_OF_A_HANDOFF: &str = "only the person merges it, from Changes on this \
                                          handoff's row in the window (a chat may ask them to)";

/// What the persona chat is told under its stamp: where it works, and that purlis merges
/// nothing for it and only the person does.
///
/// **Where it starts `sandboxed` it is told how it commits** (#1453 review, M3; #1055): a
/// worktree's git data is in its repo's `.git`, outside the folder a sandboxed chat may write,
/// so its own `git commit` is refused and the app commits for it. Telling it only to commit
/// would send it into a refusal it cannot act on.
pub fn told_the_chat(repo: &str, piece: &str, sandboxed: bool) -> String {
    told_of_its_branch(
        "this task",
        &format!("your report names the branch, and {MERGED_BY}"),
        repo,
        piece,
        sandboxed,
    )
}

/// [`told_the_chat`] for a task on a branch that was there already ([`Repo::on`], #10313): not
/// its alone, and one whose first push the person may be asked about, or that `waits_for_a_give`: it is
/// another chat's until that is given to this one ([`crate::forge::branchfree::waits_for_a_give`]).
pub fn told_on_a_branch(
    repo: &str,
    branch: &str,
    sandboxed: bool,
    waits_for_a_give: bool,
) -> String {
    let commits = if sandboxed {
        format!(
            "This chat is sandboxed, so `git add` and `git commit` are refused here: commit with \
             `{COMMITS_WITH} -m \"<message>\" --all` (or paths in place of `--all`; a new file \
             must be named). `{UPDATES_WITH} --merge` fetches the branch it is based on and \
             merges that in, rewriting nothing; before it, that branch may not be here. \
             `{PUSHES_WITH}` pushes it"
        )
    } else {
        "Commit your work on it".to_owned()
    };
    let pushes = if waits_for_a_give {
        "This chat can't push it until the branch is given to it; purlis says so here when it is"
    } else {
        "The person is asked before this chat first pushes it"
    };
    format!(
        "you work in a worktree of {repo} that purlis made for this task, on the branch \
         `{branch}`, which was there already: others may use it, so never rewrite what is \
         pushed. {commits}. {pushes}. Nothing is \
         merged for you: your report names the branch, and {MERGED_BY}"
    )
}

/// [`told_the_chat`] for a handed-off chat (#1472), which owes no report to name its branch.
pub fn told_the_handed_off_chat(repo: &str, piece: &str, sandboxed: bool) -> String {
    told_of_its_branch(
        "this handoff",
        MERGED_BY_OF_A_HANDOFF,
        repo,
        piece,
        sandboxed,
    )
}

fn told_of_its_branch(
    cut_for: &str,
    merged: &str,
    repo: &str,
    piece: &str,
    sandboxed: bool,
) -> String {
    if sandboxed {
        return format!(
            "you work in a worktree of {repo} that purlis cut for {cut_for}, on the branch \
             `{piece}`, which is yours alone. This chat is sandboxed, and a worktree's git \
             data is outside the folder it may write, so `git add` and `git commit` are \
             refused here: commit your work with `{COMMITS_WITH} -m \"<message>\" --all` (or \
             paths in place of `--all`; a new file must be named). It only commits. \
             `{UPDATES_WITH}` brings the branch up to its base and `{PUSHES_WITH}` pushes it, \
             and the app runs both for you too. Nothing is merged for you: {merged}"
        );
    }
    format!(
        "you work in a worktree of {repo} that purlis cut for {cut_for}, on the branch \
         `{piece}`, which is yours alone. Commit your work on it. Nothing is merged for you: \
         {merged}"
    )
}

/// What a persona chat started in another workspace than its asker's is told under its stamp
/// (D-1453-28). The stamp says who asked and where **that** chat works; this says where
/// **this** one does, so neither workspace is taken for the other. `asker` is the asking
/// chat's workspace, or none for one at the project's root.
pub fn told_of_its_workspace(name: &str, asker: Option<&str>) -> String {
    let name = crate::shown::short(name);
    let asked_from = match asker {
        Some(asker) => format!("workspace '{}'", crate::shown::short(asker)),
        None => "the project's root".to_owned(),
    };
    format!(
        "you work in workspace '{name}': its folder, its todos, its memory and its session \
         records are the ones you use. The chat that asked works in {asked_from}, and your \
         report goes to it there"
    )
}

/// What the asking chat is told of where the new chat works, after "It works". `sandboxed` is
/// whether the new chat starts sandboxed, which decides what a worktree task can leave behind
/// ([`told_the_chat`]).
pub fn said_to_the_asker(ground: &Ground, cut: Option<&Cut>, sandboxed: bool) -> String {
    match (ground, cut) {
        (_, Some(cut)) => {
            let from = match &cut.base {
                worktree::Base::Branch(base) => base.clone(),
                worktree::Base::Detached(sha) => format!("commit {}", &sha[..sha.len().min(12)]),
            };
            let leaves = if sandboxed {
                format!(
                    "It is sandboxed, so it commits there with `{COMMITS_WITH}`, which the \
                     app runs for it. Nothing is merged for it: its report names the branch, \
                     and {MERGED_BY}"
                )
            } else {
                format!("Nothing is merged for it: its report names the branch, and {MERGED_BY}")
            };
            let cut_from = if cut.was.there_before() {
                "which was there already".to_owned()
            } else {
                format!("cut from {from}")
            };
            format!(
                "in a worktree of its own, on the branch `{}` in {}, {cut_from}. {leaves}",
                cut.branch, cut.repo
            )
        }
        (Ground::Workspace { name, .. }, None) => format!(
            "in workspace '{name}', with that workspace's todos, memory and session records"
        ),
        (Ground::Asker { .. } | Ground::Worktree(_), None) => "in this chat's folder".to_owned(),
    }
}

/// What the chat that handed off is told of the branch purlis cut for the new chat (#1472),
/// after "It works".
pub fn said_of_a_handoffs_branch(cut: &Cut) -> String {
    format!(
        "in a worktree of its own, on the branch `{}` in {}. Nothing is merged for it: {}",
        cut.branch, cut.repo, MERGED_BY_OF_A_HANDOFF
    )
}

/// **Why a chat nobody is at may not start a chat in another workspace** (D-1453-16), or
/// `None` where it may: a grant that already stands, the person's on this machine or the
/// project's acknowledged one, names the pair **and covers `workspace`, the one the new chat
/// is to work in** (#1505): it holds in any workspace, or it is limited to that one. A grant
/// limited to the asking chat's own workspace, or to any third, does not carry a chat across.
/// A grant made for one chat does not count;
/// **neither does "any persona"** (#1503: where nobody is there to see it, a chat crosses into
/// another workspace as another persona only under a grant that names the two), and neither
/// does the rule that a chat's own persona needs none: with nobody to see it, a chat
/// confined to one workspace is not let into another on that rule alone.
///
/// **So its own persona never crosses unattended.** No grant is kept for a persona's dispatch
/// to itself ([`crate::dispatchgrant::Pair::new`]), so none can stand for that pair, and a
/// pair of one persona is refused here whatever `grants` holds. The person starts such a chat
/// from the asking chat's tab.
pub fn nobody_to_ask(
    asking: Option<&str>,
    target: Option<&str>,
    grants: &crate::dispatchgrant::InForce,
    workspace: &str,
) -> Option<Refused> {
    use crate::sandbox::grant::Level;
    let stands = target.is_some_and(|target| {
        asking != Some(target)
            && matches!(
                grants.named_level_in(asking, target, Some(workspace)),
                Some(Level::You | Level::Project)
            )
    });
    (!stands).then(|| Refused::NobodyToAsk {
        workspace: workspace.to_owned(),
        asking: asking.map(str::to_owned),
        target: target.map(str::to_owned),
    })
}

// ---------------------------------------------------------------------------------------
// a worktree's end
// ---------------------------------------------------------------------------------------

/// A dispatch's worktree, as its record names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    pub workspace: String,
    pub repo: String,
    pub piece: String,
    /// The branch purlis cut it on, or the one its task named.
    pub branch: Option<String>,
    /// Whether that branch was there before the task ([`dispatchrecord::Worktree::there_before`]):
    /// purlis neither merges nor deletes it.
    pub there_before: bool,
}

impl Tree {
    /// The worktree `record` names, where it names one whose names can be a workspace's, a
    /// repo's and a piece's: a record is a file on the disk, and its names are about to be
    /// joined into a path.
    ///
    /// **And only the worktree purlis cut for that dispatch.** Its folder's name ends with the
    /// end of the record's own id and its branch is that name ([`piece_name`]), or is one the
    /// record says was there before the task, which named it (#10313). So a record that names
    /// another branch folder of the clone, a writing chat's or one cut by hand, is no tree purlis
    /// looks at or offers to discard.
    pub fn of(record: &Record) -> Option<Self> {
        let tree = record.place.worktree.as_ref()?;
        let workspace = record.place.workspace.as_deref()?;
        let named = crate::contain::workspace_name_ok(workspace)
            && crate::contain::repo_name_ok(&tree.repo)
            && name::piece_name_ok(&tree.piece)
            && tree.piece.ends_with(&format!("-{}", id_tail(&record.id)))
            && tree.branch.as_deref().is_some_and(|branch| {
                if tree.there_before {
                    name::branch_name_ok(branch).is_ok()
                } else {
                    branch == tree.piece
                }
            });
        named.then(|| Self {
            workspace: workspace.to_owned(),
            repo: tree.repo.clone(),
            piece: tree.piece.clone(),
            branch: tree.branch.clone(),
            there_before: tree.there_before,
        })
    }

    /// Its folder in the project at `root`.
    pub fn folder(&self, root: &Path) -> Option<PathBuf> {
        worktree::path_for(root, &self.workspace, &self.repo, &self.piece).ok()
    }

    /// Whether its folder is still there. A read of the folder, and no git.
    pub fn there(&self, root: &Path) -> bool {
        self.folder(root)
            .is_some_and(|path| path.symlink_metadata().is_ok())
    }

    /// Whether a chat standing at `cwd` stands in it.
    pub fn holds(&self, root: &Path, cwd: &Path) -> bool {
        self.folder(root).is_some_and(|folder| {
            let real = |path: &Path| std::fs::canonicalize(path).unwrap_or(path.to_path_buf());
            real(cwd).starts_with(real(&folder))
        })
    }
}

/// Whether `record` names the branch folder `piece` of `repo` in `workspace` as its worktree,
/// by the names on the record alone. A record whose names [`Tree::of`] would not accept still
/// names its folder here. A record file that does not parse as a record is no record at all
/// ([`dispatchrecord::list`] skips it), so it names nothing here; [`held_in_folder`] holds the
/// folder its text names.
pub fn names_folder(record: &Record, workspace: &str, repo: &str, piece: &str) -> bool {
    record.place.workspace.as_deref() == Some(workspace)
        && record
            .place
            .worktree
            .as_ref()
            .is_some_and(|tree| tree.repo == repo && tree.piece == piece)
}

/// **The dispatch whose worktree is the branch folder `piece` of `repo` in `workspace`**, where
/// a record of the project at `root` names it (#1534). What keeps the explorer's own Merge and
/// Remove off a task's folder: those are the person's acts on any branch folder, and a task's
/// is merged or discarded from its Changes tab, where [`merge`] and [`discard`] hold their
/// guards (the shown commit, the task ended, the brokered route, only the branch purlis cut).
/// A record that does not read names nothing here: [`held_in_folder`] is the reading that
/// fails closed on one.
pub fn task_in_folder(root: &Path, workspace: &str, repo: &str, piece: &str) -> Option<Record> {
    dispatchrecord::list(root)
        .into_iter()
        .find(|record| names_folder(record, workspace, repo, piece))
}

/// What stands in a branch folder, as far as the project's dispatch store can tell (#1534).
#[derive(Debug, Clone, PartialEq)]
pub enum InFolder {
    /// A record names it as its worktree: the folder is that task's ([`task_in_folder`]).
    Task(Box<Record>),
    /// A file of the store, named as record `id`, that does not read as a record and whose
    /// text names the folder ([`dispatchrecord::unread`]). It may be a task's, so it is held as
    /// one: a guard fails closed on it.
    Unread(String),
}

/// **What holds the branch folder `piece` of `repo` in `workspace`**, where anything in the
/// dispatch store of the project at `root` does: the task a record names it for, or else a
/// record that does not read but whose text names the workspace, the repo and the folder,
/// each as a JSON string, or names the workspace and the repo and was cut off before it names
/// a folder ([`cut_before_the_piece`]). [`task_in_folder`] skips the second; a guard that must
/// fail closed reads this.
///
/// **The names are matched without regard to ASCII case**: they are typed at a terminal, and
/// on a file system that folds case (macOS's, by default) `Check-1` names the folder `check-1`
/// is, which git then removes. A folder of another case only on a file system that does not
/// fold it is held too: a guard that fails closed holds a little more, never less.
pub fn held_in_folder(root: &Path, workspace: &str, repo: &str, piece: &str) -> Option<InFolder> {
    if let Some(record) = dispatchrecord::list(root)
        .into_iter()
        .find(|record| holds_folder(record, workspace, repo, piece))
    {
        return Some(InFolder::Task(Box::new(record)));
    }
    dispatchrecord::unread(root)
        .into_iter()
        .find(|(_, text)| text_names_folder(text, workspace, repo, piece))
        .map(|(id, _)| InFolder::Unread(id))
}

/// [`names_folder`], without regard to ASCII case ([`held_in_folder`]).
fn holds_folder(record: &Record, workspace: &str, repo: &str, piece: &str) -> bool {
    let same = |one: &str, other: &str| one.eq_ignore_ascii_case(other);
    record
        .place
        .workspace
        .as_deref()
        .is_some_and(|ws| same(ws, workspace))
        && record
            .place
            .worktree
            .as_ref()
            .is_some_and(|tree| same(&tree.repo, repo) && same(&tree.piece, piece))
}

/// Whether `text`, a file that does not read as a record, may be of a task in the folder
/// ([`held_in_folder`]).
fn text_names_folder(text: &str, workspace: &str, repo: &str, piece: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let named = |name: &str| {
        serde_json::to_string(&name.to_ascii_lowercase())
            .is_ok_and(|quoted| text.contains(quoted.as_str()))
    };
    named(workspace) && named(repo) && (named(piece) || cut_before_the_piece(&text))
}

/// **The tasks of a project that have not ended**, from one read of its dispatch store: what
/// keeps a folder's build outputs ([`crate::sweep::ended`]). [`held_in_folder`] answers for one
/// folder, and with the newest task there alone; an older one may still run.
#[derive(Debug, Default)]
pub struct TasksAtWork {
    running: Vec<Record>,
    /// What does not read as a record: it may be a running task's.
    unread: Vec<String>,
}

impl TasksAtWork {
    /// Those of the project at `root`; `None` where its store could not be read whole.
    pub fn read(root: &Path) -> Option<Self> {
        let (mut running, unread) = dispatchrecord::all_or_none(root)?;
        running.retain(Record::running);
        Some(Self { running, unread })
    }

    /// Whether one of them is in the branch folder, or may be.
    pub fn may_be_in(&self, workspace: &str, repo: &str, piece: &str) -> bool {
        self.running
            .iter()
            .any(|record| holds_folder(record, workspace, repo, piece))
            || self
                .unread
                .iter()
                .any(|text| text_names_folder(text, workspace, repo, piece))
    }
}

/// Whether `text`, a record file that does not read, **was cut off before it names its
/// worktree's folder** (#1534): it is not JSON at all, the mark of a write cut short, and its
/// `"piece"` key is missing or its value runs to the end of the text unclosed. Such a record
/// may be the task of any folder of the repo it names, so [`held_in_folder`] holds every one:
/// a guard that fails closed holds a little more, never less. A record cut off before it names
/// the repo is not held this way: from what is left, a task in a branch folder cannot be told
/// from one in a plain folder, and holding every folder of the workspace for either would keep
/// the person off their own.
fn cut_before_the_piece(text: &str) -> bool {
    if serde_json::from_str::<serde_json::Value>(text).is_ok() {
        return false;
    }
    // The last `"piece"` that is a key: one a colon follows, or the end of the text. The same
    // word as a value (a task named "piece") is not the key, and must not hide a missing one.
    const KEY: &str = "\"piece\"";
    let Some(rest) = text.rmatch_indices(KEY).find_map(|(at, _)| {
        let rest = text[at + KEY.len()..].trim_start();
        (rest.is_empty() || rest.starts_with(':')).then_some(rest)
    }) else {
        return true;
    };
    let Some(rest) = rest.strip_prefix(':') else {
        return true;
    };
    let Some(value) = rest.trim_start().strip_prefix('"') else {
        return rest.trim().is_empty();
    };
    let mut escaped = false;
    for c in value.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return false,
            _ => {}
        }
    }
    true
}

/// **What keeps `purlis worktree remove` off a branch folder purlis cut for a task** (#1534,
/// as ADR 0110 amends it), from a terminal or a chat, where `None` lets the removal go on.
///
/// **A finished task folder goes without `--force`**: its task has ended and nothing in it
/// would be lost ([`crate::finished::as_it_stands`]), so `--delete-branch` goes with it too.
/// Any other folder [`held_in_folder`] finds is refused, `--force` or not, saying why it is not
/// finished, and the person is sent to the task's Changes tab, where [`discard`] holds the
/// guards a task's folder needs.
///
/// The explorer's two exceptions hold here too: a folder already gone (only git's stale
/// registration is left, and nothing in it to lose), and the folder of a task that has ended
/// in a repo the brokered route runs no git in (`no_discard_there`, asked only then): Discard
/// is refused there and its sentence sends the person to a Remove of their own. The second
/// does not take `--delete-branch`: the branch can hold commits that exist nowhere else. The
/// first does (#5439): with its folder gone, the removal reads the branch alone and deletes it
/// only where that loses nothing ([`crate::piececmd::remove`]).
#[allow(clippy::too_many_arguments)]
pub fn kept_from_removal(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    force: bool,
    delete_branch: bool,
    no_discard_there: impl FnOnce() -> bool,
    forge: crate::finished::Forge<'_>,
) -> Option<String> {
    let (held, goes) = holding(root, workspace, repo, piece, no_discard_there)?;
    match held {
        InFolder::Unread(id) if !goes || delete_branch => {
            Some(unread_holds(root, &id, piece, "run this again", false))
        }
        InFolder::Unread(_) => None,
        InFolder::Task(record) => {
            let task = record
                .task
                .clone()
                .unwrap_or(record.worker.chat.name.clone());
            let tab = "Changes tab in the purlis window";
            match finished_for_its_task(root, workspace, repo, piece, &record, force, forge) {
                Some(Ok(_)) => return None,
                Some(Err(why)) if !goes => return Some(not_finished(&task, piece, &why, tab)),
                _ => {}
            }
            if !goes {
                return Some(left_to(&task, piece, false, tab));
            }
            // Its folder already gone (#5439): the removal reads its branch alone, and deletes
            // it only where that loses nothing ([`crate::piececmd::remove`]).
            // Read by the names its record gives it, workspace, repo and folder, as git keeps
            // them: a name typed in another case finds no folder on a file system that does not
            // fold case.
            let own_ws = record.place.workspace.as_deref().unwrap_or(workspace);
            let (own_repo, own_piece) = record
                .place
                .worktree
                .as_ref()
                .map_or((repo, piece), |tree| {
                    (tree.repo.as_str(), tree.piece.as_str())
                });
            if worktree::path_for(root, own_ws, own_repo, own_piece)
                .is_ok_and(|folder| folder.symlink_metadata().is_err())
            {
                return None;
            }
            delete_branch.then(|| {
                format!(
                    "'{}' is the branch purlis cut for the task '{}', so --delete-branch is \
                     refused for it: that branch can hold commits nothing else has. Run this \
                     again without --delete-branch to remove the folder and keep the branch. \
                     Nothing was removed.",
                    crate::shown::short(piece),
                    crate::shown::short(&task)
                )
            })
        }
    }
}

/// **Whether `piece`, the folder purlis cut for `record`'s task, is finished** (ADR 0110), for
/// a removal not forced: `Ok` where its task has ended and nothing in it would be lost, else
/// why not, as a clause. `None` for a forced removal, or a folder that is not there: the
/// guard's other rules answer those.
fn finished_for_its_task(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    record: &Record,
    force: bool,
    forge: crate::finished::Forge<'_>,
) -> Option<Result<crate::finished::Commits, String>> {
    let there = worktree::path_for(root, workspace, repo, piece)
        .is_ok_and(|folder| folder.symlink_metadata().is_ok());
    if force || !there {
        return None;
    }
    if record.running() {
        return Some(Err("its task has not ended".to_owned()));
    }
    Some(
        crate::finished::as_it_stands(root, workspace, repo, piece, forge).map_err(|why| why.why()),
    )
}

/// What a removal says of `piece`, the folder purlis cut for the task `task`, that is not
/// finished, `why` saying what keeps it, and where the person discards it instead.
fn not_finished(task: &str, piece: &str, why: &str, tab: &str) -> String {
    let (task, piece) = (crate::shown::short(task), crate::shown::short(piece));
    format!(
        "'{piece}' is the branch purlis cut for the task '{task}', and it is not finished: \
         {why}. Discard it from that task's {tab}, which shows what would go with it: Review \
         changes, on its row in the chats list or on the Dispatches tab. Nothing was removed."
    )
}

/// **What keeps the explorer's own Merge (`merging`) or Remove off a branch folder purlis cut
/// for a task** (#1534, as ADR 0110 amends it), in the window's words, where `None` lets the
/// act go on: the same reading as [`kept_from_removal`], so the window and `purlis worktree
/// remove` cannot drift. A finished task folder is removed without `force`. Any other folder
/// [`held_in_folder`] finds is refused, `force` or not, and the person is sent to the task's
/// Changes tab; one held by a record that does not read is refused naming that record, so the
/// person can see what keeps it.
///
/// A Merge is never let through. A Remove is, in the two cases [`kept_from_removal`] lets one
/// through: a folder already gone, and an ended task's folder in a repo the brokered route
/// runs no git in (`no_discard_there`, asked only then). The window never deletes a branch.
#[allow(clippy::too_many_arguments)]
pub fn kept_from_the_explorer(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    merging: bool,
    force: bool,
    no_discard_there: impl FnOnce() -> bool,
    forge: crate::finished::Forge<'_>,
) -> Option<String> {
    let at = worktree::Located {
        workspace: workspace.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    explorer_reads(root, &at, merging, force, no_discard_there, forge).err()
}

/// What [`kept_from_the_explorer`] reads of `piece`, where it does not keep it.
enum ExplorerRead {
    /// A task's folder that is finished, and how its commits stand.
    Finished(crate::finished::Commits),
    /// A folder the dispatch store does not hold: git's guard and the finished test say.
    NotATask,
    /// A task's folder a removal goes on with all the same ([`holding`]).
    Goes,
}

fn explorer_reads(
    root: &Path,
    at: &worktree::Located,
    merging: bool,
    force: bool,
    no_discard_there: impl FnOnce() -> bool,
    forge: crate::finished::Forge<'_>,
) -> Result<ExplorerRead, String> {
    let (workspace, repo, piece) = (&*at.workspace, &*at.repo, &*at.piece);
    let held = if merging {
        held_in_folder(root, workspace, repo, piece).map(|held| (held, false))
    } else {
        holding(root, workspace, repo, piece, no_discard_there)
    };
    let Some((held, goes)) = held else {
        return Ok(ExplorerRead::NotATask);
    };
    if let InFolder::Task(record) = &held
        && !merging
    {
        let task = record
            .task
            .clone()
            .unwrap_or(record.worker.chat.name.clone());
        match finished_for_its_task(root, workspace, repo, piece, record, force, forge) {
            Some(Ok(commits)) => return Ok(ExplorerRead::Finished(commits)),
            Some(Err(why)) if !goes => {
                return Err(not_finished(&task, piece, &why, "Changes tab"));
            }
            _ => {}
        }
    }
    if goes {
        return Ok(ExplorerRead::Goes);
    }
    Err(match held {
        InFolder::Unread(id) => unread_holds(root, &id, piece, "try again", merging),
        InFolder::Task(record) => left_to_its_task(
            &record.task.unwrap_or(record.worker.chat.name),
            piece,
            merging,
        ),
    })
}

/// **What the explorer's Remove is handed by the app**: who is open, as the app's sweeper reads
/// it, git's isolation for the run, and the time it is pressed at.
pub struct ExplorerRemove<'a> {
    /// Who is open: the chats that hold a folder or stand in it, read before the mark and
    /// again after it ([`crate::sweep::Asked::open`]).
    pub open: &'a (dyn Fn() -> OpenChats + Sync),
    pub isolation: &'a git::Isolated,
    pub now: jiff::Timestamp,
    /// **Where its removed entry is handed to be deleted** (A4.2, D28.34): the app's deleting
    /// queue; `None` deletes it in this process, under the core's lock.
    pub queue: Option<&'a dyn crate::sweep::Later>,
}

/// **The explorer's Remove of `piece`** (#5476, ADR 0110 as amended 2026-11-28): what
/// [`kept_from_the_explorer`] keeps is refused in its words.
///
/// **Without `force` it takes the removal's steps** (A2.4, R-133, #8005, #8020; design §3.4):
/// [`crate::sweep::run`] as the person's Remove, `Mode::You { judge: Judge::Finished }`, of
/// this one folder, with `BranchPolicy::KeepAll` until X1 retires the explorer: the claim and
/// who is open (`asked.open`) checked and the mark taken under the claims lock, judged again
/// in place before anything moves, its Removed line written and its branch kept. A folder that
/// is not finished, an ignored file that is not a build's included, is refused, never asked,
/// and stays with every file in it. A folder already gone is only git's record, cleared as
/// before.
///
/// With `force`, the person's Discard after a refusal they were shown, it is removed as git
/// removes it, as before: Discard comes onto the steps with its own ticket (B2).
#[allow(clippy::too_many_arguments)]
pub fn remove_from_the_explorer(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    force: bool,
    no_discard_there: impl FnOnce() -> bool,
    forge: crate::finished::Forge<'_>,
    asked: &ExplorerRemove<'_>,
) -> Result<(), String> {
    // Through this machine's trash where removals go through it (A4.2, R-622): the folder
    // moves first, then its entry is handed to the app's queue.
    crate::sweep::here::with_trash(root, asked.queue, |trash| {
        remove_from_the_explorer_through(
            root,
            workspace,
            repo,
            piece,
            force,
            no_discard_there,
            forge,
            asked,
            trash,
        )
    })
}

/// [`remove_from_the_explorer`], its steps through `trash` where one is given (A3b.2): a step
/// 10 that fails reads "purlis could not remove it: {why}." (J-2), and a folder set aside reads
/// design §7.1's sentence with its path (B-2). [`remove_from_the_explorer`] gives this
/// machine's (A4.2's switch, B-12).
#[allow(clippy::too_many_arguments)]
pub fn remove_from_the_explorer_through(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    force: bool,
    no_discard_there: impl FnOnce() -> bool,
    forge: crate::finished::Forge<'_>,
    asked: &ExplorerRemove<'_>,
    trash: Option<&crate::sweep::TrashPath<'_>>,
) -> Result<(), String> {
    let at = worktree::Located {
        workspace: workspace.to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    let read = explorer_reads(root, &at, false, force, no_discard_there, forge)?;
    let there = worktree::path_for(root, workspace, repo, piece)
        .is_ok_and(|folder| folder.symlink_metadata().is_ok());
    if !force && there {
        return removed_by_the_steps(root, &at, forge, asked, trash);
    }
    let commits = match read {
        ExplorerRead::Finished(commits) => Some(commits),
        // A plain folder goes past git's guard only where nothing else keeps it: a chat that
        // holds it (asked as a terminal asks, with no word of which chats are open) or a
        // folder that links into it leaves it to git's guard, as before.
        ExplorerRead::NotATask if !force => {
            if crate::piececlaim::held_open(root, &at, None, None).is_some() {
                None
            } else {
                crate::finished::as_it_stands(root, workspace, repo, piece, forge).ok()
            }
        }
        ExplorerRead::NotATask | ExplorerRead::Goes => None,
    };
    let removed = match commits {
        Some(commits) if !commits.git_sees_it_safe() => {
            worktree::remove_keeping_branch(root, workspace, repo, piece)
        }
        _ => worktree::remove(root, workspace, repo, piece, force, false),
    };
    removed.map(|_| ()).map_err(|refusal| refusal.in_window())
}

/// **The explorer's Remove of `at` by the removal's steps** (A2.4, R-133): one person's
/// Remove, of this folder alone, through [`crate::sweep::run`], its branch kept. `Ok` where
/// it went; else why it stays, in the window's words: what keeps it, or what the run said
/// failed. Records that cannot be written refuse it, and nothing is removed (B-11).
fn removed_by_the_steps(
    root: &Path,
    at: &worktree::Located,
    forge: crate::finished::Forge<'_>,
    asked: &ExplorerRemove<'_>,
    trash: Option<&crate::sweep::TrashPath<'_>>,
) -> Result<(), String> {
    use crate::sweep;
    let records = crate::prune::records_for(root, false, false, asked.now)
        .map_err(|why| crate::prune::refused_for_records(&why))?;
    let who = crate::pieces::Who::here(None, None, None);
    let ask = |_: &str, repo: &str, branch: &str| forge.ask(repo, branch);
    let limits = sweep::Limits::default();
    let mut failed = Vec::new();
    let swept = sweep::run(
        root,
        &sweep::Asked {
            scope: sweep::Scope::Folders(vec![sweep::Folder {
                ws: at.workspace.clone(),
                repo: at.repo.clone(),
                piece: at.piece.clone(),
            }]),
            mode: sweep::Mode::You {
                judge: sweep::Judge::Finished,
            },
            // The explorer's Remove keeps the branch until X1 retires it (D0.13, D18.1).
            branches: sweep::BranchPolicy::KeepAll,
            open: asked.open,
            asker: sweep::Asker {
                who: &who,
                live: None,
                brokered: false,
                stands_in: None,
            },
            who: &who,
            isolation: asked.isolation,
            forge: crate::finished::Forges::asking(&ask),
            records: &*records,
            limits: &limits,
            trigger: sweep::Trigger::You,
            sizes: None,
            mounts: None,
            agreed: None,
            trash,
        },
        asked.now,
        &mut |line| {
            if let crate::repocmd::Say::Fail(said) = line {
                failed.push(said.to_string());
            }
        },
    );
    the_window_says(at, &swept, &failed, trash.is_some(), |folder| {
        sweep::folder_stands(root, folder)
    })
}

/// **What the explorer's Remove says of `at`, from its run**: `Ok` where it went; else, in the
/// window's words, why it stays, or how it stands where the run stopped part way. `failed` is
/// what the run said failed, its last line the one said; `through_trash` whether the run had
/// the trash path; `stands` whether a folder is at its place (`None` where that cannot be
/// told).
fn the_window_says(
    at: &worktree::Located,
    swept: &crate::sweep::Swept,
    failed: &[String],
    through_trash: bool,
    stands: impl Fn(&crate::sweep::Folder) -> Option<bool>,
) -> Result<(), String> {
    use crate::sweep;
    let piece = crate::shown::short(&at.piece);
    if !swept.removed.is_empty() {
        return Ok(());
    }
    if let Some((_, kept)) = swept.kept.first() {
        return Err(format!(
            "'{piece}' was kept: {}. Nothing was removed.",
            kept.why()
        ));
    }
    // Set aside (B-2): design §7.1's sentence, with where the folder is.
    if let Some((_, sweep::Removal::SetAside { why, path })) = swept.proposed.first() {
        return Err(sweep::said::set_aside(why, path));
    }
    if let Some((_, sweep::Removal::Held { by })) = swept.proposed.first() {
        return Err(format!(
            "'{piece}' was kept: an open chat holds it ({by}). Close that chat or let it finish, \
             then remove the folder again. Nothing was removed."
        ));
    }
    // Each line the run failed on names its folder first, as prune says it: the window's
    // sentence names it once.
    let named = format!("{} · {}: ", at.repo, at.piece);
    let why = failed.last().map(|said| {
        said.strip_prefix(&named)
            .unwrap_or(said)
            .trim_end_matches('.')
            .to_owned()
    });
    let Some((folder, failure)) = swept.failed.first() else {
        return Err(format!(
            "'{piece}' was kept: {}. Nothing was removed.",
            why.as_deref()
                .unwrap_or("the removal stopped before it took the folder. Try again")
        ));
    };
    // Step 10 refused through the trash (J-2): the folder is where it was, and the failure's
    // short form says why. Production's own failures at `Moved` keep their sentence below.
    if through_trash && failure.step == sweep::StepKind::Moved && stands(folder) == Some(true) {
        return Err(sweep::said::could_not_remove(&failure.why.short()));
    }
    let why = why.unwrap_or_else(|| "the removal stopped".to_owned());
    // Only a stop at the branch or removed line, written once the folder went, says it is gone.
    // At any other step, the mark's and git's included, it is where it stands, and a step not
    // known here is judged so too: a folder that cannot be read is never said to be kept or gone.
    let gone = match failure.step {
        sweep::StepKind::Branch | sweep::StepKind::Removed => Some(true),
        _ => stands(folder).map(|there| !there),
    };
    Err(match gone {
        Some(false) => format!("'{piece}' was kept: {why}. Nothing was removed."),
        Some(true) => format!(
            "'{piece}' was removed, but purlis could not finish recording it: {why}. It \
             finishes the record the next time it runs."
        ),
        None => format!(
            "purlis cannot tell whether '{piece}' was removed: {why}. It checks again the next \
             time it runs."
        ),
    })
}

/// What [`held_in_folder`] finds in `piece`, and whether a removal of it goes on all the same:
/// its folder is already gone, or it is an ended task's in a repo the brokered route runs no
/// git in (`no_discard_there`, asked only for such a task).
fn holding(
    root: &Path,
    workspace: &str,
    repo: &str,
    piece: &str,
    no_discard_there: impl FnOnce() -> bool,
) -> Option<(InFolder, bool)> {
    let held = held_in_folder(root, workspace, repo, piece)?;
    let there = worktree::path_for(root, workspace, repo, piece)
        .is_ok_and(|folder| folder.symlink_metadata().is_ok());
    let goes = match &held {
        InFolder::Task(record) => !there || (!record.running() && no_discard_there()),
        InFolder::Unread(_) => !there,
    };
    Some((held, goes))
}

/// The sentence for `piece`, held by record `id`, which does not read: which file holds it, and
/// how the person lets it go, `again` being how they then retry.
fn unread_holds(root: &Path, id: &str, piece: &str, again: &str, merging: bool) -> String {
    let file = dispatchrecord::dir(root).join(format!("{id}.json"));
    let file = file.strip_prefix(root).unwrap_or(&file);
    format!(
        "'{}' is named by a dispatch record purlis cannot read ({}), so it is kept as a task's \
         folder. If no task works there, move that file out of its folder and {again}. Nothing \
         was {}.",
        crate::shown::short(piece),
        crate::shown::short(&file.to_string_lossy()),
        if merging { "merged" } else { "removed" }
    )
}

/// What the explorer's own Merge (`merging`) or Remove says of `piece`, the branch folder
/// purlis cut for the task `task`: that it is the task's, and where the person merges or
/// discards it instead. One line, in the window's words.
pub fn left_to_its_task(task: &str, piece: &str, merging: bool) -> String {
    left_to(task, piece, merging, "Changes tab")
}

/// [`left_to_its_task`], naming the task's tab as `tab`.
fn left_to(task: &str, piece: &str, merging: bool, tab: &str) -> String {
    let (task, piece) = (crate::shown::short(task), crate::shown::short(piece));
    let (act, shows, done) = if merging {
        ("Merge", "what would land", "merged")
    } else {
        ("Discard", "what would go with it", "removed")
    };
    format!(
        "'{piece}' is the branch purlis cut for the task '{task}'. {act} it from that task's \
         {tab}, which shows {shows} and waits until the task has ended: Review changes, on \
         its row in the chats list or on the Dispatches tab. Nothing was {done}."
    )
}

/// How a dispatch's worktree stands, for the row that lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Its folder is there and nothing has merged it: listed, with Discard.
    Kept,
    /// purlis found its branch merged and took it away.
    Merged,
    /// purlis found its branch merged and took its folder away; git kept the branch.
    MergedBranchKept,
    /// The person discarded its folder.
    Discarded,
    /// Its folder is gone, and not by either of those: removed from the explorer or by hand.
    Gone,
}

impl Standing {
    /// The word a row and a list say.
    pub fn word(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Merged => "merged",
            Self::MergedBranchKept => "merged-branch-kept",
            Self::Discarded => "discarded",
            Self::Gone => "gone",
        }
    }
}

impl Standing {
    /// What a chat's list of its tasks says of the branch (`purlis dispatch list`).
    pub fn said(self) -> &'static str {
        match self {
            Self::Kept => "its worktree is kept",
            Self::Merged => "merged, and its worktree removed",
            Self::MergedBranchKept => "merged, its worktree removed and the branch kept",
            Self::Discarded => "its worktree was discarded",
            Self::Gone => "its worktree was removed",
        }
    }
}

/// How the worktree of `record` stands, or `None` for a dispatch that had none.
pub fn standing(root: &Path, record: &Record) -> Option<Standing> {
    let recorded = record.place.worktree.as_ref()?;
    Some(match &recorded.removed {
        Some(Removed::Merged) => Standing::Merged,
        Some(Removed::MergedBranchKept) => Standing::MergedBranchKept,
        Some(Removed::Discarded) => Standing::Discarded,
        // Its folder went, by a way this build has no word for: it is gone.
        // (A request merged into another base is not merged into the branch it was cut from.)
        Some(
            Removed::PutAway
            | Removed::ClosedBranchKept
            | Removed::MergedElsewhere
            | Removed::Unknown(_),
        ) => Standing::Gone,
        None if Tree::of(record).is_some_and(|tree| tree.there(root)) => Standing::Kept,
        None => Standing::Gone,
    })
}

/// Why git was not run in a worktree's repo, or what it refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotDone {
    /// The brokered route will not run git in the repo at all: its own git settings name a
    /// program ([`crate::gitbroker::runs_a_program`]). The broker's sentence, for the log.
    Repo(String),
    /// git ran and refused, in the window's words.
    Git(String),
    /// What the folder holds is not what the person was shown, read again in the same call
    /// as the removal and just before it ([`discard_as_shown`]). Nothing was removed.
    Changed,
}

/// What the person is told where a discard found the folder changed since they were asked.
pub const CHANGED_SINCE_ASKED: &str = "What that branch's folder holds has changed since you \
     were asked, so nothing was removed. Press Discard again to see what would be lost now.";

impl From<crate::gitbroker::NotRun> for NotDone {
    fn from(not_run: crate::gitbroker::NotRun) -> Self {
        match not_run {
            crate::gitbroker::NotRun::Repo(why) => Self::Repo(why),
            crate::gitbroker::NotRun::Folder(not_its) => Self::Git(not_its.in_window()),
        }
    }
}

impl NotDone {
    /// The sentence the person reads in the window, of the branch's folder in `repo`. The
    /// broker's own sentence names a command to run and a path, which is for a chat at a
    /// command line: the window says what stands in the way and the way out it has.
    pub fn in_window(&self, repo: &str) -> String {
        match self {
            Self::Repo(_) => format!(
                "purlis will not run git in {repo} for this: the repo's own git settings name \
                 a program, which git would run outside any sandbox. Remove the folder from \
                 your own terminal instead, or take that setting out of the repo."
            ),
            Self::Git(why) => why.clone(),
            Self::Changed => CHANGED_SINCE_ASKED.to_owned(),
        }
    }
}

/// `risk` without the paths that are purlis's own in `folder`: the layer it writes into a
/// chat's folder and hides through the repo's exclude file ([`crate::guest::hidden_by_purlis`]).
/// What is left under `ignored` is the task's.
fn without_purlis_own(folder: &Path, mut risk: standing::AtRisk) -> standing::AtRisk {
    let hidden = crate::guest::hidden_by_purlis(folder);
    if let Some(ignored) = risk.ignored.as_mut() {
        ignored.retain(|path| !crate::guest::is_purlis_own(&hidden, path));
    }
    risk
}

/// What discarding `tree`'s folder would take with it, read under the brokered route's rules
/// and nothing removed: every uncommitted file by its own path, and every ignored path that is
/// not purlis's own layer. `Ok(None)` for a folder that is not there.
pub fn at_risk(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
) -> Result<Option<standing::AtRisk>, NotDone> {
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    // What is purlis's own there is read through the folder too, so inside the same check.
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        standing::at_risk(root, ws, repo, piece).map(|read| {
            read.map(|risk| match tree.folder(root) {
                Some(folder) => without_purlis_own(&folder, risk),
                None => risk,
            })
        })
    })?
    .map_err(|refusal| NotDone::Git(refusal.in_window()))
}

/// The most entries of a folder [`sealed`] walks. A folder holding more is not discarded by
/// purlis ([`NotSealed::TooMany`]): past them a later write would not be seen, and the walk goes
/// by name, so a large `node_modules/` or `.venv/` is reached before `src/`.
pub const MOST_SEALED: usize = 100_000;

/// Why [`sealed`] has no fingerprint of a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSealed {
    /// The folder, or something in it, could not be read: a link, a folder that is gone, an
    /// entry that could not be opened while it was read.
    Unread,
    /// An entry listed in the folder was gone by the time it was read (#1472): something is
    /// still writing there (a watcher, a build, a server left running). Not a folder purlis
    /// cannot read, and said as what it is.
    Vanished,
    /// It holds more than [`MOST_SEALED`] entries.
    TooMany,
}

/// **What the folder at `folder` holds now, as one fingerprint** (#1472): every entry below it,
/// by its path, its kind, its size, the time it was last written, the time it last changed and
/// its inode, read without following a link, and a link by what it points at. The folder's own
/// `.git` pointer is not read: it is git's, and names the clone.
///
/// What a discard compares besides the paths git lists, so that **a listed file written again,
/// a file added inside a folder git ignores whole, and anything done inside a nested
/// repository** each read as a change. Contents are not hashed: the change time and the inode
/// are the kernel's, which no ordinary tool sets back as `touch -r` or `cp -p` sets the written
/// time, so a rewrite that keeps a file's size and written time still reads as one.
///
/// **It fails closed.** Each path git lists in `changes` (`git status --porcelain` lines) and
/// every nested repository among them are read first and whole, whatever the cap; then the
/// whole folder is walked, and a folder of more than [`MOST_SEALED`] entries is
/// [`NotSealed::TooMany`], never a fingerprint of part of it.
pub fn sealed(folder: &Path, changes: &[String]) -> Result<String, NotSealed> {
    sealed_at_most(folder, changes, MOST_SEALED)
}

/// [`sealed`], with the walk of the whole folder capped at `most` entries.
fn sealed_at_most(folder: &Path, changes: &[String], most: usize) -> Result<String, NotSealed> {
    use sha2::Digest;
    let top = folder.symlink_metadata().map_err(|_| NotSealed::Unread)?;
    if !top.is_dir() {
        return Err(NotSealed::Unread);
    }
    let mut digest = sha2::Sha256::new();
    // What git lists, first: each path as it stands now (a deleted one as absent).
    for line in changes {
        for path in porcelain_paths(line) {
            let path = inside(&path).ok_or(NotSealed::Unread)?;
            digest.update(b"listed\0");
            stamp(&mut digest, folder, &path, true)?;
        }
    }
    // Every nested repository whole, its history too.
    for nested in nested_repositories(changes) {
        let path = inside(&nested).ok_or(NotSealed::Unread)?;
        digest.update(b"nested\0");
        walk(&mut digest, folder, &path, None)?;
    }
    digest.update(b"folder\0");
    walk(&mut digest, folder, Path::new(""), Some(most))?;
    Ok(crate::extension::hex(&digest.finalize()))
}

/// `path`, a path git printed, as one inside the folder: relative, and climbing nowhere.
fn inside(path: &str) -> Option<PathBuf> {
    let path = Path::new(path.trim_end_matches('/'));
    path.components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
        .then(|| path.to_path_buf())
}

/// Hashes the entry at `folder/path`: its path, then what it is. Whether it is a folder. A
/// missing entry is said as absent where `absent_ok`, and is otherwise one that could not be
/// read.
fn stamp(
    digest: &mut sha2::Sha256,
    folder: &Path,
    path: &Path,
    absent_ok: bool,
) -> Result<bool, NotSealed> {
    use sha2::Digest;
    digest.update(path.as_os_str().as_encoded_bytes());
    digest.update(b"\0");
    let meta = match folder.join(path).symlink_metadata() {
        Ok(meta) => meta,
        Err(err) if absent_ok && err.kind() == std::io::ErrorKind::NotFound => {
            digest.update(b"-\0");
            return Ok(false);
        }
        Err(err) => return Err(vanished_or_unread(&err)),
    };
    let kind = meta.file_type();
    let is_dir = kind.is_dir();
    if kind.is_symlink() {
        let to = std::fs::read_link(folder.join(path)).map_err(|err| vanished_or_unread(&err))?;
        digest.update(b"l");
        digest.update(to.as_os_str().as_encoded_bytes());
    } else if is_dir {
        digest.update(b"d");
    } else {
        let written = meta
            .modified()
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_nanos());
        digest.update(format!("f{}:{written}", meta.len()).as_bytes());
    }
    // The kernel's own: when it last changed, and which inode it is.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        digest.update(format!(":{}.{}:{}", meta.ctime(), meta.ctime_nsec(), meta.ino()).as_bytes());
    }
    digest.update(b"\0");
    Ok(is_dir)
}

/// Hashes every entry below `folder/from`, in the order of their names, a folder's own entries
/// before the folders in it. At most `most` entries, else [`NotSealed::TooMany`]. The folder's
/// own `.git` pointer is left out.
fn walk(
    digest: &mut sha2::Sha256,
    folder: &Path,
    from: &Path,
    most: Option<usize>,
) -> Result<(), NotSealed> {
    let mut read = 0usize;
    let mut stack = vec![from.to_path_buf()];
    while let Some(below) = stack.pop() {
        let mut names: Vec<std::ffi::OsString> = std::fs::read_dir(folder.join(&below))
            .map_err(|err| vanished_or_unread(&err))?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<Result<_, _>>()
            .map_err(|_| NotSealed::Unread)?;
        names.sort();
        let mut folders = Vec::new();
        for name in names {
            if below.as_os_str().is_empty() && name == ".git" {
                continue;
            }
            if most.is_some_and(|most| read == most) {
                return Err(NotSealed::TooMany);
            }
            read += 1;
            let path = below.join(&name);
            if stamp(digest, folder, &path, false)? {
                folders.push(path);
            }
        }
        stack.extend(folders.into_iter().rev());
    }
    Ok(())
}

/// What a read that failed with `err` says of the folder: an entry that is not there any more
/// was removed while purlis read it ([`NotSealed::Vanished`]); anything else could not be read.
/// The folder's own top is asked about before the walk, so a folder that is gone whole is
/// [`NotSealed::Unread`] there.
fn vanished_or_unread(err: &std::io::Error) -> NotSealed {
    if err.kind() == std::io::ErrorKind::NotFound {
        NotSealed::Vanished
    } else {
        NotSealed::Unread
    }
}

/// The paths of one `git status --porcelain` line: its path, or both sides of a rename
/// (`R  old -> new`), each as the file is called, git's quoting taken off ([`unquoted`]).
pub fn porcelain_paths(line: &str) -> Vec<String> {
    let Some(rest) = line.get(3..) else {
        return Vec::new();
    };
    let sides: Vec<&str> = if rest.starts_with('"') {
        match rest.find("\" -> ") {
            Some(end) => vec![&rest[..=end], &rest[end + 5..]],
            None => vec![rest],
        }
    } else {
        rest.splitn(2, " -> ").collect()
    };
    sides.into_iter().map(unquoted).collect()
}

/// A path as git prints it, its C-style quotes taken off where it has them (`"a b/"` is
/// `a b/`, `"caf\303\251"` is `café`).
pub fn unquoted(path: &str) -> String {
    let Some(inner) = path
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return path.to_owned();
    };
    let mut bytes = Vec::with_capacity(inner.len());
    let mut chars = inner.bytes().peekable();
    while let Some(byte) = chars.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'a') => bytes.push(0x07),
            Some(b'b') => bytes.push(0x08),
            Some(b'f') => bytes.push(0x0c),
            Some(b'v') => bytes.push(0x0b),
            Some(digit @ b'0'..=b'7') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    match chars.peek() {
                        Some(next @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(next - b'0');
                            chars.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(u8::try_from(value).unwrap_or(u8::MAX));
            }
            Some(other) => bytes.push(other),
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The uncommitted paths of `changes`, as `git status --porcelain` prints them, that are
/// **repositories of their own** made inside the folder, as the folder is called (git's quotes
/// taken off): git lists every other new file by its own path, and a nested repository as one
/// folder (`?? vendor/lib/`), whose files and history all go with it (#1472).
pub fn nested_repositories(changes: &[String]) -> Vec<String> {
    changes
        .iter()
        .filter(|line| line.starts_with("?? "))
        .flat_map(|line| porcelain_paths(line))
        .filter(|path| path.ends_with('/'))
        .collect()
}

/// What a discard did to the branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discarded {
    /// git found the branch merged, and it went with its folder.
    BranchGone,
    /// The branch stays: it holds a commit git does not find merged, or the folder was on none.
    BranchKept,
}

/// **Discards `tree`'s folder, whatever is in it.** The person's own act, from the window,
/// after [`at_risk`] put what goes with it in front of them: this is the forced removal of a
/// folder, and nothing else in purlis calls it.
///
/// **The branch purlis cut loses no commit by it.** That branch is deleted only where git
/// finds it merged ([`standing::drop_if_merged`]), or where it landed by its files, as a squash
/// merge leaves it ([`standing::drop_carried`], ADR 0110); one that holds work stays, an
/// ordinary branch of the repo. Commits made in the folder on no branch at all are the one thing a
/// discard does lose, and [`at_risk`] names them. A branch that was there before the task stays,
/// merged or not (#10313).
pub fn discard(root: &Path, tree: &Tree, isolation: &git::Isolated) -> Result<Discarded, NotDone> {
    discard_as_shown(root, tree, isolation, |_, _| true)
}

/// [`discard`], **where the folder still holds what the person was shown**: what would go is
/// read again, with its fingerprint ([`sealed`]), inside the same brokered call as the removal
/// and just before git runs it, and `as_shown` is asked whether it is what they agreed to. Where
/// it is not, or cannot be read, nothing is removed ([`NotDone::Changed`]).
///
/// **What it does not cover** (#1472): the fingerprint is read entry by entry, so a write to an
/// entry after the walk read it is not seen, through the rest of the walk, the one git call
/// that names the folder's branch, and git's own removal of the folder.
pub fn discard_as_shown(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
    as_shown: impl FnOnce(&standing::AtRisk, &str) -> bool,
) -> Result<Discarded, NotDone> {
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        let folder = tree.folder(root).ok_or(NotDone::Changed)?;
        let risk = standing::at_risk(root, ws, repo, piece)
            .map_err(|refusal| NotDone::Git(refusal.in_window()))?
            .map(|risk| without_purlis_own(&folder, risk))
            .ok_or(NotDone::Changed)?;
        let changes = risk.changes.as_deref().ok_or(NotDone::Changed)?;
        let seal = sealed(&folder, changes).map_err(|_| NotDone::Changed)?;
        if !as_shown(&risk, &seal) {
            return Err(NotDone::Changed);
        }
        // Read before the judge, so a commit made after it keeps the branch (#8048).
        let tip = tree
            .branch
            .as_deref()
            .and_then(|branch| standing::tip(root, ws, repo, branch));
        // Read while its folder is there, which the reading needs (ADR 0110).
        let carried = tree.branch.as_deref().is_some_and(|branch| {
            matches!(
                standing::landed(root, ws, repo, piece, branch),
                standing::Landed::Carried { .. }
            )
        });
        worktree::remove(root, &tree.workspace, &tree.repo, &tree.piece, true, false)
            .map_err(|refusal| NotDone::Git(refusal.in_window()))
            .map(|_| {
                let its_own = tree.branch.as_deref().filter(|_| !tree.there_before);
                let gone = its_own.is_some_and(|branch| {
                    standing::drop_if_merged(root, &tree.workspace, &tree.repo, branch)
                        || (carried
                            && tip.as_deref().is_some_and(|tip| {
                                standing::drop_at(root, &tree.workspace, &tree.repo, branch, tip)
                            }))
                });
                if gone {
                    Discarded::BranchGone
                } else {
                    Discarded::BranchKept
                }
            })
    })?
}

// ---------------------------------------------------------------------------------------
// a branch whose folder is gone
// ---------------------------------------------------------------------------------------

/// How a task's branch whose folder is gone stands against the branch it was cut from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftIn {
    /// Every commit of it is in that branch.
    Merged,
    /// Not its commits, but every file it changed reads there as it has it: squashed, rebased
    /// or picked in ([`standing::Landed::Carried`]).
    Squashed,
    /// It holds work that branch does not.
    NotMerged,
}

impl LeftIn {
    /// The word the window is handed.
    pub fn word(self) -> &'static str {
        match self {
            Self::Merged => "merged",
            Self::Squashed => "squashed",
            Self::NotMerged => "not-merged",
        }
    }
}

/// **A task's own branch whose folder is gone**, as its repo has it now (#1472): discarded,
/// removed from the explorer or by hand, or taken away merged while git kept the branch. The
/// branch stays an ordinary branch of the repo, and this is what is said of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchLeft {
    /// The commit it is at, by its full id.
    pub tip: String,
    /// The branch it was cut from, as the clone recorded it; `None` where none was recorded,
    /// and then it is measured against the branch the clone is on.
    pub base: Option<String>,
    /// How it stands against that branch: what the row's word for it says too.
    pub landed: LeftIn,
    /// How many of its commits that branch does not hold.
    pub ahead: u32,
    /// Whether the clone has it checked out: git deletes no such branch.
    pub checked_out: bool,
    /// Whether purlis may delete it: every commit of it is on the branch it was cut from, as
    /// recorded (the clone's HEAD only where none is recorded, D9.1), and the clone is not on
    /// it. The one case purlis offers to.
    pub deletable: bool,
}

/// Why a task's branch was not deleted. Nothing was changed by any of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotDeleted {
    /// Git was not run in the repo, or would not answer ([`NotDone`]).
    Route(NotDone),
    /// Its folder is there again: Discard is how it goes.
    FolderThere,
    /// The branch was there before the task, so it is not purlis's to delete (#10313).
    NotCut,
    /// The branch is not there any more.
    Gone,
    /// The branch is not at the commit the person was shown.
    Moved,
    /// The clone has the branch checked out.
    CheckedOut,
    /// The branch the clone is on does not hold every commit of it.
    NotMerged,
    /// git refused, in its own words: the log keeps them, and the window never shows them,
    /// since they can name a path or carry git's own `-D` advice (#1102).
    Git(String),
    /// Tidying the folder's record away first was refused, in the window's words.
    Tidy(String),
}

impl NotDeleted {
    /// The sentence the person reads in the window, of the task's `branch` in `repo`.
    pub fn in_window(&self, repo: &str, branch: &str) -> String {
        let branch = crate::shown::short(branch);
        match self {
            Self::Route(NotDone::Repo(_)) => format!(
                "purlis will not run git in {repo} for this: the repo's own git settings name a \
                 program, which git would run outside any sandbox. Delete '{branch}' in your own \
                 terminal if you mean to. Nothing was deleted."
            ),
            Self::Route(not_done) => not_done.in_window(repo),
            Self::FolderThere => format!(
                "The folder of '{branch}' is there, so purlis does not delete its branch: \
                 Discard the folder from the task's Changes tab instead. Nothing was deleted."
            ),
            Self::NotCut => format!(
                "'{branch}' was there before this task, so purlis does not delete it. Delete it \
                 in your own terminal if you mean to. Nothing was deleted."
            ),
            Self::Gone => {
                format!("'{branch}' is no longer in {repo}, so there is nothing to delete.")
            }
            Self::Moved => format!(
                "'{branch}' has a commit you were not shown. Look at it again before you delete \
                 it. Nothing was deleted."
            ),
            Self::CheckedOut => format!(
                "{repo} is on '{branch}' now, and git deletes no branch a repo is on. Switch \
                 {repo} to another branch first. Nothing was deleted."
            ),
            Self::NotMerged => format!(
                "The branch {repo} is on does not hold every commit of '{branch}', so purlis \
                 keeps it: deleting a branch that holds work is never purlis's act. Nothing was \
                 deleted."
            ),
            Self::Git(_) => format!(
                "git would not delete '{branch}' in {repo}, so nothing was deleted. Delete it in \
                 your own terminal to see git's reason."
            ),
            // purlis's own tidy step refused, before git was asked anything (#1720).
            Self::Tidy(why) => format!(
                "purlis did not delete '{branch}', because tidying away its folder's record \
                 first was refused: {}. Nothing was deleted.",
                crate::shown::short(why.trim().trim_end_matches('.'))
            ),
        }
    }
}

/// What a git call that must answer answered, its first line, or `None`.
fn answered(dir: &Path, args: &[&str]) -> Option<String> {
    git::run(dir, args, git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.line().trim().to_owned())
}

/// Whether `ancestor` is in `of`, by git's answer, or `None` where git did not answer.
fn is_in(dir: &Path, ancestor: &str, of: &str) -> Option<bool> {
    match git::run(
        dir,
        &["merge-base", "--is-ancestor", ancestor, of],
        git::READ,
    ) {
        Ok(seen) if seen.ok() => Some(true),
        Ok(seen) if seen.code == Some(1) => Some(false),
        _ => None,
    }
}

/// How `branch` stands in the clone at `clone`, read with the brokered route's pins in force:
/// `Ok(None)` where it is not there. Measured against the branch it was cut from, as the clone
/// recorded it ([`worktree::recorded_base`]), and where none was recorded against the branch
/// the clone is on.
fn left_in(clone: &Path, branch: &str) -> Result<Option<BranchLeft>, NotDone> {
    let unread = || NotDone::Git(format!("purlis could not read the branch '{branch}'."));
    let named = name::as_ref(branch);
    let Some(tip) = answered(
        clone,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{named}^{{commit}}"),
        ],
    )
    .filter(|tip| !tip.is_empty()) else {
        return Ok(None);
    };
    let on = answered(clone, &["symbolic-ref", "--quiet", "HEAD"]);
    let checked_out = on.as_deref() == Some(named.as_str());
    // The recorded base alone where one is (D9.1); the clone's HEAD only where none is. One
    // that cannot be read is no reading at all.
    let base = match worktree::recorded_base_of(clone, branch) {
        worktree::RecordedBase::Base(base) => Some(base),
        worktree::RecordedBase::None => None,
        worktree::RecordedBase::Unread => {
            return Err(NotDone::Git(format!(
                "purlis could not read which branch '{branch}' was cut from."
            )));
        }
    };
    let against = match base.as_deref() {
        None => "HEAD".to_owned(),
        // A base the clone has no ref of is no reading at all.
        Some(base) => worktree::base_ref(clone, base).ok_or_else(unread)?,
    };
    let landed = if is_in(clone, &named, &against).ok_or_else(unread)? {
        LeftIn::Merged
    } else if base
        .as_deref()
        .is_some_and(|base| standing::carried_in(clone, branch, base) == Some(true))
    {
        LeftIn::Squashed
    } else {
        LeftIn::NotMerged
    };
    let ahead = answered(
        clone,
        &["rev-list", "--count", &format!("{against}..{named}")],
    )
    .and_then(|count| count.parse().ok())
    .ok_or_else(unread)?;
    Ok(Some(BranchLeft {
        tip,
        base,
        landed,
        ahead,
        checked_out,
        deletable: landed == LeftIn::Merged && !checked_out,
    }))
}

/// **What is left of `tree`'s branch where its folder is gone**, read under the brokered
/// route's rules and nothing changed: `Ok(None)` where its folder is there (Discard is the
/// act for that), it names no branch, or the branch is gone too.
pub fn branch_left(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
) -> Result<Option<BranchLeft>, NotDone> {
    let Some(branch) = tree.branch.as_deref() else {
        return Ok(None);
    };
    if tree.there(root) || name::branch_name_ok(branch).is_err() {
        return Ok(None);
    }
    let clone = crate::repofolder::folder(root, &tree.workspace, &tree.repo)
        .map_err(|refused| NotDone::Repo(refused.to_string()))?;
    crate::gitbroker::in_a_checked_clone(root, &tree.workspace, &tree.repo, isolation, || {
        let left = left_in(&clone, branch)?;
        Ok(left.map(|left| BranchLeft {
            deletable: left.deletable && !tree.there_before,
            ..left
        }))
    })
    .map_err(NotDone::Repo)?
}

/// **Deletes `tree`'s branch, whose folder is gone, where git finds it merged and it is still
/// at `seen`**, the commit the person was shown. The person's own act, from the window, and
/// nothing else in purlis calls it. Only where git finds it merged, then by the one delete
/// function at `seen`, which keeps its commit under a hidden ref: a branch that holds work
/// stays (ADR 0072 §4), whatever the window asked.
///
/// Every question is asked again inside the pinned call, the folder's absence too. git's record
/// of the gone folder is cleared first, and only where git itself finds that folder gone
/// ([`worktree::clear_gone`]): nothing at that path is ever removed. A refusal of git's is said
/// in git's words, never as "not merged".
pub fn delete_left_branch(
    root: &Path,
    tree: &Tree,
    seen: &str,
    isolation: &git::Isolated,
) -> Result<(), NotDeleted> {
    let branch = tree.branch.as_deref().ok_or(NotDeleted::Gone)?;
    if tree.there_before {
        return Err(NotDeleted::NotCut);
    }
    if tree.there(root) {
        return Err(NotDeleted::FolderThere);
    }
    if name::branch_name_ok(branch).is_err() {
        return Err(NotDeleted::Gone);
    }
    let clone = crate::repofolder::folder(root, &tree.workspace, &tree.repo)
        .map_err(|refused| NotDeleted::Route(NotDone::Repo(refused.to_string())))?;
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    crate::gitbroker::in_a_checked_clone(root, ws, repo, isolation, || {
        if tree.there(root) {
            return Err(NotDeleted::FolderThere);
        }
        let left = left_in(&clone, branch)
            .map_err(NotDeleted::Route)?
            .ok_or(NotDeleted::Gone)?;
        if left.tip != seen {
            return Err(NotDeleted::Moved);
        }
        if left.checked_out {
            return Err(NotDeleted::CheckedOut);
        }
        if !left.deletable {
            return Err(NotDeleted::NotMerged);
        }
        worktree::clear_gone(root, ws, repo, piece)
            .map_err(|refusal| NotDeleted::Tidy(refusal.in_window()))?;
        // By the one delete function (design §3.1), at the tip the person was shown.
        let id = standing::removal_id()
            .ok_or_else(|| NotDeleted::Git("no id could be made for its hidden ref".to_owned()))?;
        match standing::drop_in_clone(&clone, branch, seen, id, &mut standing::patiently()) {
            standing::Dropped::Deleted => Ok(()),
            standing::Dropped::Gone => Err(NotDeleted::Gone),
            standing::Dropped::Pending => Err(NotDeleted::Git(
                "git's lock on the branch is held, so it was not deleted yet".to_owned(),
            )),
            standing::Dropped::Kept(said) => {
                // The words stay in the log, where the person who reads them has the terminal.
                tracing::warn!(
                    "purlis: the branch {} in {repo} was not deleted: {said}",
                    crate::shown::short(branch)
                );
                Err(NotDeleted::Git(said))
            }
        }
    })
    .map_err(|why| NotDeleted::Route(NotDone::Repo(why)))?
}

// ---------------------------------------------------------------------------------------
// the person's merge
// ---------------------------------------------------------------------------------------

/// What a merge of a task's own branch would land, read before the person is asked and
/// handed back with their answer: **what is merged is the commit they were shown, or nothing
/// is.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeAsk {
    /// The branch purlis cut for the task, which its folder is still on.
    pub branch: String,
    /// The commit that branch is at, by its full id.
    pub tip: String,
    /// The uncommitted paths in its folder, as git prints them. A merge is refused while
    /// there are any, and the question says so before it is asked.
    pub uncommitted: Vec<String>,
}

/// Why a task's branch was not merged. Nothing was changed by any of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotMerged {
    /// Git was not run in the repo, or would not answer ([`NotDone`]).
    Route(NotDone),
    /// The branch's folder is not there.
    Gone,
    /// The branch was there before the task, so landing it is not purlis's act (#10313).
    NotCut,
    /// The folder is no longer on the branch purlis cut for the task: on another, or on none.
    OffItsBranch { on: Option<String> },
    /// The branch is not at the commit the person was shown.
    Moved,
    /// git would not say what the folder holds.
    Unread,
    /// The merge itself was refused, in the window's words: the folder or the repo holds
    /// uncommitted changes, the repo is not on the branch the task's was cut from, or that
    /// branch has moved on and the task's no longer fast-forwards into it.
    Refused(String),
}

impl NotMerged {
    /// The sentence the person reads in the window, of the task's `branch` in `repo`.
    pub fn in_window(&self, repo: &str, branch: &str) -> String {
        let branch = crate::shown::short(branch);
        match self {
            // A discard's sentence points at the explorer's Remove: a merge has its own.
            Self::Route(NotDone::Repo(_)) => format!(
                "purlis will not run git in {repo} for a merge: the repo's own git settings name \
                 a program, which git would run outside any sandbox. Merge it in your own \
                 terminal, or take that setting out of the repo. Nothing was merged."
            ),
            Self::Route(not_done) => not_done.in_window(repo),
            Self::Gone => format!(
                "The folder of '{branch}' is gone, so purlis has nothing to merge from. \
                 Nothing was merged."
            ),
            Self::NotCut => format!(
                "'{branch}' was there before this task, so purlis does not merge it here. Push \
                 it and merge its pull request, or merge it in your own terminal. Nothing was \
                 merged."
            ),
            Self::OffItsBranch { on: Some(on) } => format!(
                "That folder is on '{}' now, not on '{branch}', the branch purlis cut for the \
                 task. purlis merges only the branch it cut. Nothing was merged.",
                crate::shown::short(on)
            ),
            Self::OffItsBranch { on: None } => format!(
                "That folder is on no branch now, not on '{branch}', the branch purlis cut for \
                 the task. purlis merges only the branch it cut. Nothing was merged."
            ),
            Self::Moved => format!(
                "'{branch}' has a commit you were not shown, so nothing was merged. Press \
                 Merge again to see what would land now."
            ),
            Self::Unread => format!(
                "purlis could not read what the folder of '{branch}' holds, so it will not \
                 merge it. Nothing was merged."
            ),
            Self::Refused(why) => why.clone(),
        }
    }
}

/// What the folder of `tree` holds that a merge reads, with the brokered route's pins already
/// in force: the branch it is on, which must be the one purlis cut, that branch's commit and
/// what is not committed.
fn read_for_merge(root: &Path, tree: &Tree, folder: &Path) -> Result<MergeAsk, NotMerged> {
    let cut = tree
        .branch
        .as_deref()
        .ok_or(NotMerged::OffItsBranch { on: None })?;
    let risk = standing::at_risk(root, &tree.workspace, &tree.repo, &tree.piece)
        .map_err(|refusal| NotMerged::Route(NotDone::Git(refusal.in_window())))?
        .ok_or(NotMerged::Gone)?;
    if risk.branch.as_deref() != Some(cut) {
        return Err(NotMerged::OffItsBranch { on: risk.branch });
    }
    let tip = git::run(
        folder,
        &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"],
        git::READ,
    )
    .ok()
    .filter(git::Run::ok)
    .map(|run| run.line().to_owned())
    .filter(|tip| !tip.is_empty())
    .ok_or(NotMerged::Unread)?;
    Ok(MergeAsk {
        branch: cut.to_owned(),
        tip,
        uncommitted: risk.changes.ok_or(NotMerged::Unread)?,
    })
}

/// The folder of `tree`, where it is there and its branch is purlis's to merge.
fn folder_there(root: &Path, tree: &Tree) -> Result<PathBuf, NotMerged> {
    if tree.there_before {
        return Err(NotMerged::NotCut);
    }
    tree.folder(root)
        .filter(|folder| folder.symlink_metadata().is_ok())
        .ok_or(NotMerged::Gone)
}

/// What merging `tree`'s branch would land, read under the brokered route's rules and nothing
/// changed: the question the window asks before the person merges.
pub fn merge_asked(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
) -> Result<MergeAsk, NotMerged> {
    let folder = folder_there(root, tree)?;
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        read_for_merge(root, tree, &folder)
    })
    .map_err(|not_run| NotMerged::Route(NotDone::from(not_run)))?
}

/// **Merges `tree`'s branch into the branch it was cut from**, where that branch is still at
/// `seen`, the commit the person was shown. The person's own act, from the window, and
/// nothing else in purlis calls it: no line a chat sends reaches it.
///
/// **A fast-forward or nothing** ([`worktree::merge`]): never a forced merge, never a merge
/// commit purlis writes, never a conflict left in a folder. A branch that does not apply
/// cleanly, a folder or a repo holding uncommitted changes, a repo that is not on the branch
/// the task's was cut from: each is a refusal that names its reason, and changes nothing.
///
/// **Only the branch purlis cut.** The folder is where a chat wrote, and a chat can switch it
/// to another branch: one that is on anything else is refused before git merges anything. By
/// the brokered route, so git reads no configuration the task could have shaped and runs no
/// hook of the repo's.
///
/// **What lands is `seen` itself** ([`worktree::merge_at`]), never what the branch points at
/// by the time git runs: a commit made on the branch after the person was shown it is not
/// taken with it.
pub fn merge(
    root: &Path,
    tree: &Tree,
    seen: &str,
    isolation: &git::Isolated,
) -> Result<worktree::Merged, NotMerged> {
    let folder = folder_there(root, tree)?;
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        let now = read_for_merge(root, tree, &folder)?;
        if now.tip != seen {
            return Err(NotMerged::Moved);
        }
        worktree::merge_at(root, ws, repo, piece, Some(seen)).map_err(|refusal| match refusal {
            // The shared sentence says the folder was left, which is a removal's word.
            worktree::Refusal::DirtUnknown { piece } => NotMerged::Refused(format!(
                "purlis could not tell whether '{piece}' holds uncommitted changes, so it did \
                 not merge it. Nothing was merged."
            )),
            other => NotMerged::Refused(other.in_window()),
        })
    })
    .map_err(|not_run| NotMerged::Route(NotDone::from(not_run)))?
}

/// What a look at a finished worktree did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tidied {
    /// Its folder was finished and its branch on its base: `git branch -d` deleted the branch,
    /// and the folder and the branch are gone.
    Removed,
    /// Its folder was finished and is gone, and its branch stays: `git branch -d` would not
    /// delete it, as it was carried, inside a request's head, or on a base the clone is not on.
    FolderRemoved,
    /// The folder stays: it is not finished, its task still runs, an open chat stands in it or
    /// holds it by its claim, or what would say otherwise could not be read.
    Kept,
}

/// **Takes `tree` away where its folder is finished** (ADR 0110, amended 2026-11-28), by the
/// one test every cleanup reads ([`crate::finished::own`] and the links into it,
/// [`crate::finished::linking_into`]), and only then:
///
/// - the folder is still on the branch purlis cut; and
/// - it is finished by its files, commits and links: nothing uncommitted, every commit on its
///   base, carried there, found in its history or inside a request's head the forge names
///   (`forges`), no ignored path but what a build or the harness writes and purlis's own layer,
///   and no other folder links into it; and
/// - the folder holds no git state of its own ([`standing::OwnGit`], #1472): a ref only it has,
///   its own `config.worktree`, a commit only its HEAD's reflog holds. git deletes them with
///   the folder, and nothing else counts them.
///
/// A folder on its base goes with its branch where `git branch -d` deletes it, unless the branch
/// was there before the task (#10313). Any other goes
/// and its branch stays: git does not find it merged, and `purlis worktree prune` deletes it
/// later where that loses nothing. Its task's end and the chats that hold it are the caller's
/// to read ([`tidy_recorded`], [`tidy_all`]).
///
/// Anything else leaves it exactly as it is, listed with Discard, where the person is shown
/// what is in it. A branch nothing was committed on is on its base, so a task that left nothing
/// at all leaves no folder behind once its chat is closed.
pub fn tidy(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
) -> Tidied {
    let links = links_of(root, &tree.workspace, isolation);
    tidy_linked(root, tree, isolation, forges, &links)
}

/// Every link between the branch folders of `ws` ([`crate::finished::links`]), read as the
/// project's own git reads, outside any one folder's check: each folder is read in its own.
fn links_of(root: &Path, ws: &str, isolation: &git::Isolated) -> crate::finished::Links {
    git::isolated(isolation, || crate::finished::links(root, ws))
}

/// [`tidy`], with the links of `tree`'s workspace already read: [`tidy_all`] reads them once
/// for each workspace, not once for each folder. A link made after that read is missed: a
/// folder another starts linking into after it is judged as though nothing did (#8004).
fn tidy_linked(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
    links: &crate::finished::Links,
) -> Tidied {
    tidy_linked_why(root, tree, isolation, forges, links).unwrap_or(Tidied::Kept)
}

/// [`tidy_linked`], saying why a folder is kept: each reason once, or none where there is no
/// folder of a branch to look at.
fn tidy_linked_why(
    root: &Path,
    tree: &Tree,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
    links: &crate::finished::Links,
) -> Result<Tidied, Vec<dispatchrecord::Kept>> {
    use dispatchrecord::Kept;
    // A folder that could not be read may link into this one.
    let Ok(links) = links else {
        return Err(vec![Kept::Unread]);
    };
    let Some(branch) = tree.branch.as_deref() else {
        return Err(Vec::new());
    };
    if tree.folder(root).is_none() {
        return Err(Vec::new());
    }
    let (ws, repo, piece) = (&tree.workspace, &tree.repo, &tree.piece);
    let ask = |repo: &str, branch: &str| forges.ask(ws, repo, branch);
    let forge = crate::finished::Forge::asking(&ask);
    crate::gitbroker::in_a_checked_folder(root, ws, repo, piece, isolation, || {
        // A folder its chat switched to another branch is not the branch purlis cut.
        let listed = worktree::list(root, ws, repo).map_err(|why| why.to_string());
        let on_its_branch = listed.as_ref().is_ok_and(|found| {
            found
                .iter()
                .any(|p| &p.piece == piece && p.branch.as_deref() == Some(branch))
        });
        if !on_its_branch {
            return Err(vec![Kept::OtherBranch]);
        }
        let commits = match crate::finished::own(
            root,
            ws,
            repo,
            piece,
            listed.as_deref().map_err(String::as_str),
            forge,
        ) {
            Ok(commits) => commits,
            Err(not) => {
                let mut why = Vec::new();
                kept_for(&not, &mut why);
                return Err(why);
            }
        };
        let folder = crate::finished::Folder {
            repo: repo.clone(),
            piece: piece.clone(),
        };
        if !crate::finished::linking_into(links, &folder).is_empty() {
            return Err(vec![Kept::LinkedInto]);
        }
        // Nor git state of the folder's own (#1472): a ref only it has, its own settings, a
        // commit only its HEAD's history holds. The person is asked, by Discard.
        let own_kept = standing::at_risk(root, ws, repo, piece)
            .ok()
            .flatten()
            .is_none_or(|risk| risk.own.as_ref().is_none_or(|own| !own.is_empty()));
        if own_kept {
            return Err(vec![Kept::OwnGitState]);
        }
        let removed = if commits.git_sees_it_safe() && !tree.there_before {
            worktree::remove(root, ws, repo, piece, false, true)
        } else {
            worktree::remove_keeping_branch(root, ws, repo, piece)
        };
        match removed {
            Ok(removed) if removed.branch_deleted => Ok(Tidied::Removed),
            Ok(_) => Ok(Tidied::FolderRemoved),
            Err(worktree::Refusal::BeingRemoved { .. }) => Err(vec![Kept::BeingRemoved]),
            Err(_) => Err(vec![Kept::Unread]),
        }
    })
    .unwrap_or_else(|_| Err(vec![Kept::Unread]))
}

/// **The chats open as a tidy looks**: what a finished folder is still held by. What cannot be
/// read of them keeps a folder (fail closed): a tidy takes a folder only where every chat open
/// is known not to hold it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenChats {
    /// Each live chat a branch folder's claim is judged against
    /// ([`crate::piececlaim::held_open`]), by its id. `None` where no app said which chats are
    /// open: a claimed folder is then kept.
    pub live: Option<Vec<crate::piececlaim::Live>>,
    /// The folder each open chat stands in, its working directory: a folder holding one of
    /// these is kept, whatever the chat's claim says, an ended chat's still open included.
    pub stand_at: Vec<PathBuf>,
    /// Whether an open chat has no id, so that no claim could be matched to it: a folder a claim
    /// names whose chat is not open by its id is then kept, as that chat may be the claim's
    /// (#8867). It holds a folder it stands in through `stand_at`, as any chat does.
    pub unnamed: bool,
    /// Whether who is open is not known yet: whoever runs the chats has not answered, or its
    /// answer could not be read (R-069, D0.17): every folder is then kept.
    pub unknown: bool,
    /// Why the session host's answer is not known, where it is the host's that is not (H1.1,
    /// R-630): `None` while who is open is known, and while the window, not the host, does not
    /// know it yet. The host's next answer clears it.
    pub unknown_why: Option<HostUnknown>,
}

/// **Why the session host did not say who is open** (H1.1, R-630, D24.12): each reads
/// [`OpenChats::unknown`], so every folder is kept, and none stops the sweeper's thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostUnknown {
    /// It did not answer within `sweep::Limits.host_answer_within`.
    NotAnswered,
    /// The link to it is gone, or closed during the call: the host restarted, or the project
    /// is not held on a link to it yet.
    LinkLost,
    /// It is older than the call and refused it as a command it does not know.
    HostTooOld,
}

impl OpenChats {
    /// No chat open: nothing holds a folder but its files, commits and links.
    pub fn nobody() -> Self {
        Self {
            live: Some(Vec::new()),
            stand_at: Vec::new(),
            unnamed: false,
            unknown: false,
            unknown_why: None,
        }
    }

    /// Whether an open chat stands in the folder of `tree`, or holds it by its claim, or what
    /// would say so cannot be read.
    fn holds(&self, root: &Path, tree: &Tree) -> bool {
        let at = worktree::Located {
            workspace: tree.workspace.clone(),
            repo: tree.repo.clone(),
            piece: tree.piece.clone(),
        };
        // The one reading every cleanup asks (R-026).
        crate::finished::held::held(root, &at, tree.folder(root).as_deref(), self, None).is_some()
    }
}

/// [`tidy`] for the dispatch `record`, and its record marked where the worktree went. Only for
/// a dispatch that has ended, and a folder no chat `open` stands in or holds: a running or a
/// live chat's folder is never taken (decision #7992).
pub fn tidy_recorded(
    root: &Path,
    record: &Record,
    open: &OpenChats,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
) -> Tidied {
    tidy_recorded_with(root, record, open, isolation, forges, &mut |ws| {
        links_of(root, ws, isolation)
    })
}

/// [`tidy_recorded`], reading the links of a workspace by `links`.
fn tidy_recorded_with(
    root: &Path,
    record: &Record,
    open: &OpenChats,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
    links: &mut dyn FnMut(&str) -> crate::finished::Links,
) -> Tidied {
    if record.running() || standing(root, record) != Some(Standing::Kept) {
        return Tidied::Kept;
    }
    let Some(tree) = Tree::of(record) else {
        return Tidied::Kept;
    };
    // The person restored it after the task ended (R-179): it is no longer the task's to take.
    if restored_since(root, record, &tree) {
        return Tidied::Kept;
    }
    // Why it is kept goes on the record (#8021, D26.7): the merge's answer no longer says it.
    let kept = |why: &[dispatchrecord::Kept]| {
        let _ = dispatchrecord::worktree_kept(root, &record.id, why);
        Tidied::Kept
    };
    if open.holds(root, &tree) {
        return kept(&[dispatchrecord::Kept::ChatOpen]);
    }
    match tidy_linked_why(root, &tree, isolation, forges, &links(&tree.workspace)) {
        Ok(tidied) => {
            let how = match tidied {
                Tidied::Removed => Removed::Merged,
                _ => Removed::MergedBranchKept,
            };
            let _ = dispatchrecord::worktree_removed(root, &record.id, how);
            tidied
        }
        Err(why) if why.is_empty() => Tidied::Kept,
        Err(why) => kept(&why),
    }
}

/// Whether the folder `tree` of the ended dispatch `record` was removed and then claimed again
/// after it ended, as a Restore claims one. The log keeps whole seconds, so the second it ended in
/// counts as after.
fn restored_since(root: &Path, record: &Record, tree: &Tree) -> bool {
    let Some(ended) = record
        .ended
        .as_deref()
        .and_then(|at| at.parse::<jiff::Timestamp>().ok())
    else {
        return false;
    };
    crate::pieces::began_again(root, &tree.workspace, &tree.repo, &tree.piece)
        .is_some_and(|again| again.as_second() >= ended.as_second())
}

/// The kinds of [`crate::finished::NotFinished`], each once, as a record keeps them.
fn kept_for(not: &crate::finished::NotFinished, into: &mut Vec<dispatchrecord::Kept>) {
    use crate::finished::NotFinished as Not;
    use dispatchrecord::Kept;
    let kind = match not {
        Not::Several(each) => {
            for one in each {
                kept_for(one, into);
            }
            return;
        }
        Not::Unread(_) => Kept::Unread,
        Not::Uncommitted(_) => Kept::Uncommitted,
        Not::Ahead => Kept::Ahead,
        Not::AheadUnasked(_) => Kept::Unasked,
        Not::ClosedNotOnOrigin(_) => Kept::ClosedNotOnOrigin,
        Not::Ignored(_) => Kept::Ignored,
        Not::LinkedInto(_) => Kept::LinkedInto,
        Not::OwnState(_) => Kept::OwnGitState,
    };
    if !into.contains(&kind) {
        into.push(kind);
    }
}

/// [`tidy_recorded`] for every ended dispatch of the project whose worktree `in_use` does not
/// answer for: what the app runs when it opens a project. How many went.
pub fn tidy_all(
    root: &Path,
    in_use: impl Fn(&Record) -> bool,
    open: &OpenChats,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
) -> usize {
    // Each workspace's links, read once (on review): a `git status` of every folder in it.
    let mut read: std::collections::HashMap<String, crate::finished::Links> =
        std::collections::HashMap::new();
    dispatchrecord::list(root)
        .iter()
        .filter(|record| record.place.worktree.is_some() && !in_use(record))
        .filter(|record| {
            tidy_recorded_with(root, record, open, isolation, forges, &mut |ws| {
                read.entry(ws.to_owned())
                    .or_insert_with(|| links_of(root, ws, isolation))
                    .clone()
            }) != Tidied::Kept
        })
        .count()
}

/// The chats a project's reopen record brings back, as it stood **when the project was
/// opened**: what [`tidy_at_open`] holds a worktree in use by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtOpen {
    live: Vec<dispatchrecord::Live>,
    stand_at: Vec<PathBuf>,
}

/// The chats the reopen record of the project at `root` brings back, read now. `None` for a
/// record that cannot be read, which says nothing about which chats are gone: nothing is
/// looked at then.
///
/// **Read once, where the open reads it** ([`dispatchrecord::settle_on_open`]), and handed to
/// the look, which runs later on a thread of its own: by then the open has begun rewriting the
/// record, and a look that read it afresh could find a chat gone that was only being started.
///
/// **The chats the project's home started are among them** (#10618): they may run on, and the
/// record names none of them. Where they cannot be read, nothing is looked at either.
pub fn at_open(root: &Path) -> Option<AtOpen> {
    let reopen = crate::reopen::read_strictly(root).ok()?;
    let homes = crate::homechats::every(root).ok()?;
    let mut at_open = AtOpen {
        live: reopen
            .as_ref()
            .map(dispatchrecord::Live::of)
            .unwrap_or_default(),
        stand_at: reopen
            .iter()
            .flat_map(|record| record.chats.iter().filter_map(|chat| chat.cwd.clone()))
            .collect(),
    };
    for chat in homes {
        at_open.live.push(dispatchrecord::Live {
            id: Some(chat.id),
            number: Some(chat.number),
        });
        at_open.stand_at.extend(chat.cwd);
    }
    Some(at_open)
}

/// [`tidy_all`] as the app runs it once a project is opened, against the chats `at_open`
/// brought back. A worktree is in use where one of them is its dispatch's persona chat, as
/// [`dispatchrecord::settle_on_open`] reads it, or stands in its folder.
pub fn tidy_at_open(
    root: &Path,
    at_open: &AtOpen,
    isolation: &git::Isolated,
    forges: crate::finished::Forges<'_>,
) -> usize {
    // The chats it brings back hold what they claimed, as the live chats do at a close: none
    // has come back yet, so none is read as running.
    // One with no id could hold any folder a claim names whose chat is not among them (#8867).
    let open = OpenChats {
        live: Some(
            at_open
                .live
                .iter()
                .filter_map(|chat| {
                    Some(crate::piececlaim::Live {
                        id: chat.id.clone()?,
                        chat: chat.number,
                        back: false,
                        title: None,
                    })
                })
                .collect(),
        ),
        stand_at: at_open.stand_at.clone(),
        unnamed: at_open.live.iter().any(|chat| chat.id.is_none()),
        unknown: false,
        unknown_why: None,
    };
    tidy_all(
        root,
        |record| at_open.live.iter().any(|chat| chat.is(&record.worker.chat)),
        &open,
        isolation,
        forges,
    )
}

#[cfg(test)]
mod tests;
