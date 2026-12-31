// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A finished folder** (#5168, ADR 0110): a branch folder whose removal loses nothing and
//! takes nothing from under anyone.
//!
//! - no uncommitted change, less purlis's own layer;
//! - every commit on its base, carried there by a squash merge, inside a merged request's head,
//!   or inside the head of a closed one that is on origin;
//! - no ignored path beyond the folders only a build or the harness writes, and links;
//! - its task, where purlis cut it for one, has ended;
//! - no open chat that has declared neither `done` nor `abandoned` holds it;
//! - no other remaining folder links into it.
//!
//! This module reads the parts that are the folder's own ([`own`]) and the links between
//! folders ([`links`]). A task's end is [`crate::dispatchplace`]'s to read, and a chat's hold
//! [`crate::piececlaim`]'s, each where the act that needs it runs.

use std::path::{Path, PathBuf};

use crate::hookwire::alive;
use crate::worktree::{self, git, standing};

pub(crate) mod held;
pub mod merged;
pub use merged::{
    CacheKey, Forge, Forges, Found, NEGATIVE_LASTS, Request, RequestCache, Unasked, answered,
    fetch_the_base, repo_of,
};

/// How a finished folder's commits stand against its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Commits {
    /// Every commit of its branch is on its base, as proved against the recorded base: the
    /// branch goes by the one delete function at the judged tip
    /// ([`standing::drop_carried`], D10.4).
    OnBase,
    /// Its branch landed by its files, as a squash merge leaves it
    /// ([`standing::Landed::Carried`]): its branch goes by the one delete function at the
    /// judged tip, though git's own `branch -d` never finds it merged.
    Carried,
    /// One commit already on its base makes its whole change, though later commits may have
    /// changed those files since ([`standing::change_in_history`]). Its branch is kept.
    InHistory,
    /// On no branch, at a commit its base has.
    NoBranch,
    /// Neither on its base nor carried, but its tip is inside the head of a request that
    /// merged into the base recorded for it, by its number ([`merged::holding`], #5439): its
    /// commits are part of what merged, and its branch goes by the one delete function.
    InMergedRequest(u64),
    /// Neither on its base nor carried, but its tip is inside the head of a request that
    /// merged into another base than the one recorded for it, or into one the forge did not
    /// name, by its number (R-065): the folder is finished, and its branch is kept.
    InRequestMergedElsewhere(u64),
    /// Neither on its base nor carried, but its tip is inside the head of a request that
    /// closed without merging, by its number, and that head is on a branch of origin
    /// ([`merged::holding`], #4500). The folder is finished; its branch is kept, as its commits
    /// have not reached its base (D9.1).
    InClosedRequestOnOrigin(u64),
    /// Its branch is at the very commit the runner's desktop said it fetched, whatever its base
    /// holds (#10328): only [`crate::sweep::Mode::Fetched`] reads a folder so, and its branch
    /// goes with it.
    Fetched,
}

impl Commits {
    /// Whether git's own guard sees nothing lost with its folder (#5476): on its base, or on
    /// no branch at a commit its base has. Any other finished folder goes past that guard, its
    /// branch kept, as git's own guard would refuse it.
    pub fn git_sees_it_safe(self) -> bool {
        matches!(self, Self::OnBase | Self::NoBranch)
    }

    /// **Why deleting a branch that stands so loses nothing**, as a clause: "it is on its
    /// base". `None` for a branch whose commits have not reached its own base, which stays
    /// (D9.1): one only in history, inside a request closed without merging, or inside one
    /// merged into another base; and for no branch at all.
    pub fn why_its_branch_goes(self) -> Option<String> {
        match self {
            Self::OnBase => Some("it is on its base".to_owned()),
            Self::Carried => Some("it is carried by a squash merge".to_owned()),
            Self::InMergedRequest(number) => Some(format!(
                "its commits are in pull request {number}, which merged"
            )),
            Self::Fetched => Some("your computer has its commits".to_owned()),
            Self::InRequestMergedElsewhere(_)
            | Self::InClosedRequestOnOrigin(_)
            | Self::InHistory
            | Self::NoBranch => None,
        }
    }
}

/// Why a folder is not finished, as it is said. Serialized only into the Repos view's kept
/// readings (`sweep::kept`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "of", rename_all = "snake_case")]
pub enum NotFinished {
    /// git did not say how it stands, or it is not a folder of the workspace's.
    Unread(String),
    /// Uncommitted changes, as `git status` prints them.
    Uncommitted(Vec<String>),
    /// A commit its base does not have, by any reading.
    Ahead,
    /// A commit its base does not have, and whether a merged request holds it could not be
    /// told, and why: offline, or no forge for the clone (#5439).
    AheadUnasked(Unasked),
    /// A commit its base does not have, inside the head of the request by this number, which
    /// closed without merging, on no branch of origin (#4500).
    ClosedNotOnOrigin(u64),
    /// Ignored paths that are the task's, not a build's.
    Ignored(Vec<String>),
    /// Other folders link into it, each as `<repo> · <piece>`.
    LinkedInto(Vec<String>),
    /// Git state of its own, each piece named (`refs/bisect/bad`, `config.worktree`): a ref
    /// only it has, or settings of its alone ([`standing::own_state`], D0.12, C39). Git deletes
    /// them with the folder.
    OwnState(Vec<String>),
    /// More than one of the others, each said (#4500): a refusal names every reason at once,
    /// so a second try does not meet a new one.
    Several(Vec<NotFinished>),
}

impl NotFinished {
    /// The reason, as a clause: "it holds uncommitted changes (`a.md`)".
    pub fn why(&self) -> String {
        let named = |paths: &[String]| {
            let mut named: Vec<String> = paths.iter().take(5).map(|p| format!("`{p}`")).collect();
            if paths.len() > 5 {
                named.push(format!("and {} more", paths.len() - 5));
            }
            named.join(", ")
        };
        match self {
            Self::Unread(why) => why.clone(),
            Self::Uncommitted(paths) => {
                format!("it holds uncommitted changes ({})", named(paths))
            }
            Self::Ahead => "its branch holds commits its base does not have".to_owned(),
            Self::AheadUnasked(why) => format!(
                "its branch holds commits its base does not have, and whether a merged pull \
                 request holds them could not be told ({why})"
            ),
            Self::Ignored(paths) => format!(
                "it holds files git ignores that are not a build's ({})",
                named(paths)
            ),
            Self::ClosedNotOnOrigin(number) => format!(
                "its pull request {number} closed without merging, and its commits are on no \
                 branch of origin"
            ),
            Self::LinkedInto(by) => format!("{} links into it", by.join(" and ")),
            Self::OwnState(held) => format!("it has git state of its own ({})", named(held)),
            Self::Several(each) => each
                .iter()
                .map(Self::why)
                .collect::<Vec<_>>()
                .join(", and "),
        }
    }
}

/// **Whether [`read`] asks the forge of a folder something else keeps** (design §2.1, C43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Always: its commits are read whatever else keeps it, so "its commits are in, but it is
    /// kept" can be said (build outputs, dormancy).
    Always,
    /// Only where nothing else keeps it: a prune of many dirty folders asks the forge of none
    /// of them (#4500). [`own`]'s.
    WhenNothingElseKeeps,
}

/// **One reading of a folder** (design §2.1, C43): how its commits stand, and everything else
/// that keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub commits: Result<Commits, NotFinished>,
    pub others: Vec<NotFinished>,
    /// The paths git ignores in the folder, from the reading's one `git status --ignored`;
    /// `None` where it was not read or git would not say. The measure names the build outputs
    /// from it ([`crate::measure::outputs`]), so it starts no git of its own (design §5.1).
    pub ignored: Option<Vec<String>>,
}

impl Read {
    /// As [`own`] answers: `Ok` where its commits stand and nothing else keeps it, else every
    /// reason, one or [`NotFinished::Several`], its uncommitted changes first and then its
    /// commits, as they have always been said.
    pub fn folded(self) -> Result<Commits, NotFinished> {
        let Self {
            commits,
            mut others,
            ..
        } = self;
        let commits = match commits {
            Ok(commits) if others.is_empty() => return Ok(commits),
            Ok(_) => None,
            Err(why) => Some(why),
        };
        if let Some(why) = commits {
            let after = usize::from(matches!(others.first(), Some(NotFinished::Uncommitted(_))));
            others.insert(after, why);
        }
        if others.len() == 1 {
            Err(others.remove(0))
        } else {
            Err(NotFinished::Several(others))
        }
    }
}

/// **How a branch neither on its base nor carried stands by its request** ([`merged::holding`]):
/// one reading for a folder and for a branch whose folder is gone, so the two cannot differ.
pub fn by_its_request(found: Result<Found, Unasked>) -> Result<Commits, NotFinished> {
    match found {
        Ok(Found::Merged(number)) => Ok(Commits::InMergedRequest(number)),
        Ok(Found::MergedElsewhere(number)) => Ok(Commits::InRequestMergedElsewhere(number)),
        Ok(Found::ClosedOnOrigin(number)) => Ok(Commits::InClosedRequestOnOrigin(number)),
        Ok(Found::ClosedNotOnOrigin(number)) => Err(NotFinished::ClosedNotOnOrigin(number)),
        Ok(Found::Nothing) => Err(NotFinished::Ahead),
        Err(why) => Err(NotFinished::AheadUnasked(why)),
    }
}

/// **How the folder `piece` of `repo` stands by its own files, commits and git state**, read
/// once (design §2.1, C43): how its commits stand, and everything else in it that keeps it.
/// A branch neither on its base nor carried is asked of `forge`, as `ask` says: its tip may be
/// inside a merged request's head. Links into it, its task, its chat and git's lock on it are
/// read apart.
///
/// `listed` is git's list of the repo's folders ([`worktree::list`]), read by the caller, so a
/// reading of many folders lists each repo once (R-055); `Err` where git would not list them.
pub fn read(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    listed: Result<&[worktree::Piece], &str>,
    forge: Forge<'_>,
    ask: Ask,
) -> Read {
    let unread = |why: String| Read {
        commits: Err(NotFinished::Unread(why)),
        others: Vec::new(),
        ignored: None,
    };
    let found = match listed {
        Err(why) => return unread(why.to_owned()),
        Ok(listed) => match listed
            .iter()
            .find(|p| p.piece == piece && p.prunable.is_none())
        {
            Some(found) => found,
            None => return unread(format!("git has no folder '{piece}' of {repo}")),
        },
    };
    let risk = match standing::at_risk(plane, ws, repo, piece) {
        Ok(Some(risk)) => risk,
        Ok(None) => return unread(format!("{repo} · {piece} is not there")),
        Err(why) => return unread(why.to_string()),
    };
    let Some(changes) = risk.changes else {
        // Its ignored paths were read with the rest: the measure still has them.
        return Read {
            ignored: risk.ignored,
            ..unread(format!("git would not say what {repo} · {piece} holds"))
        };
    };
    let hidden = crate::guest::hidden_by_purlis(&found.path);
    let changes: Vec<String> = changes
        .iter()
        .map(|line| line.get(3..).unwrap_or(line).to_owned())
        .filter(|path| !crate::guest::is_purlis_own(&hidden, path))
        .collect();
    // Every reason is read, not the first (#4500): a removal refused for one and then, on its
    // next try, for another takes the person two tries.
    let mut others = Vec::new();
    if !changes.is_empty() {
        others.push(NotFinished::Uncommitted(changes));
    }
    let commits = match found.branch.as_deref() {
        Some(branch) => match standing::landed(plane, ws, repo, piece, branch) {
            standing::Landed::Yes { .. } => Ok(Commits::OnBase),
            standing::Landed::Carried { .. } => Ok(Commits::Carried),
            _ if standing::change_in_history(plane, ws, repo, piece, branch) => {
                Ok(Commits::InHistory)
            }
            // Under `WhenNothingElseKeeps` the forge is asked only where nothing else keeps
            // the folder (on review, #4500): a prune of many dirty folders would ask it of
            // each, and the commits are said beside the changes all the same.
            _ if ask == Ask::WhenNothingElseKeeps && !others.is_empty() => Err(NotFinished::Ahead),
            _ => by_its_request(merged::holding(plane, ws, repo, branch, forge)),
        },
        None if detached_on_its_base(plane, ws, repo, &found.path) => Ok(Commits::NoBranch),
        None => Err(NotFinished::Ahead),
    };
    // From the reading's own `git status --ignored`, never a second one (design §5.1).
    let kept = worktree::path_for(plane, ws, repo, piece)
        .ok()
        .map(|at| crate::piececmd::ignored_kept_of(&at, risk.ignored.clone(), repo, piece));
    match kept {
        Some(Ok(kept)) if kept.is_empty() => {}
        Some(Ok(kept)) => others.push(NotFinished::Ignored(kept)),
        Some(Err(why)) => others.push(NotFinished::Unread(why)),
        None => others.push(NotFinished::Unread(format!(
            "{repo} · {piece} is not there"
        ))),
    }
    // Git state of the folder's own (C39): git deletes it with the folder, so every cleanup
    // that reads this keeps it. Where git would not say, that is not "nothing".
    match risk.own_state {
        Some(own) if own.is_empty() => {}
        Some(own) => others.push(NotFinished::OwnState(own.named())),
        None => others.push(NotFinished::Unread(format!(
            "git would not say what state of its own {repo} · {piece} holds"
        ))),
    }
    Read {
        commits,
        others,
        ignored: risk.ignored,
    }
}

/// [`read`], asking the forge only where nothing else keeps it, folded: `Ok` with how its
/// commits stand where nothing in it would be lost with it, else every reason it is not
/// finished (#4500), one or [`NotFinished::Several`]. Links into it, its task and its chat
/// are read apart.
///
/// `listed` is git's list of the repo's folders ([`worktree::list`]), read by the caller, so a
/// reading of many folders lists each repo once (R-055); `Err` where git would not list them.
pub fn own(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    listed: Result<&[worktree::Piece], &str>,
    forge: Forge<'_>,
) -> Result<Commits, NotFinished> {
    own_read(plane, ws, repo, piece, listed, forge).folded()
}

/// [`own`], unfolded: the reading itself, so its caller keeps [`Read::ignored`] beside the
/// answer (the sweep hands it to the measure, design §5.1).
pub fn own_read(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    listed: Result<&[worktree::Piece], &str>,
    forge: Forge<'_>,
) -> Read {
    read(
        plane,
        ws,
        repo,
        piece,
        listed,
        forge,
        Ask::WhenNothingElseKeeps,
    )
}

/// **How `branch` of `repo` stands, a branch purlis cut whose folder is gone** (#5439): `Ok`
/// where deleting it loses nothing, as it is on its base, carried there, or inside a merged
/// request's head ([`merged::holding`]), else why it stays. `None` where it is not a branch
/// purlis cut: no base is recorded for it.
pub fn branch_only(
    plane: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    forge: Forge<'_>,
) -> Option<Result<Commits, NotFinished>> {
    Some(match standing::branch_landed(plane, ws, repo, branch) {
        standing::Landed::Unknown => return None,
        standing::Landed::Yes { .. } => Ok(Commits::OnBase),
        standing::Landed::Carried { .. } => Ok(Commits::Carried),
        standing::Landed::No => by_its_request(merged::holding(plane, ws, repo, branch, forge)),
    })
}

/// **The branches of `repo` purlis cut whose folder is gone** (#5439), sorted: each local
/// branch with a base recorded for it (`branch.<name>.charterBase`) that no folder of the
/// clone, the clone's own checkout included, is on. A removal by hand, or by an older purlis,
/// takes the folder and leaves its branch.
pub fn branches_without_a_folder(
    plane: &Path,
    ws: &str,
    repo: &str,
) -> Result<Vec<String>, String> {
    let clone = worktree::clone_dir(plane, ws, repo).map_err(|why| why.to_string())?;
    let read = |args: &[&str]| -> Result<String, String> {
        let run = git::run(&clone, args, git::READ).map_err(|why| why.to_string())?;
        // `config --get-regexp` exits 1 where nothing matches.
        if run.ok() || (run.code == Some(1) && run.err.trim().is_empty()) {
            Ok(run.out)
        } else {
            Err(format!(
                "git would not list the branches of {repo}: {}",
                run.err.lines().next().unwrap_or("").trim()
            ))
        }
    };
    let recorded = read(&["config", "--get-regexp", r"^branch\..*\.charterbase$"])?;
    let on: Vec<String> =
        worktree::walk::run(&clone, &["worktree", "list", "--porcelain"], git::READ)
            .ok()
            .filter(git::Run::ok)
            .ok_or_else(|| format!("git would not list the folders of {repo}"))?
            .out
            .lines()
            .filter_map(|line| line.strip_prefix("branch refs/heads/"))
            .map(str::to_owned)
            .collect();
    let mut found: Vec<String> = recorded
        .lines()
        .filter_map(|line| line.split_once(' ').map(|(key, _)| key))
        .filter_map(|key| {
            key.strip_prefix("branch.")
                .and_then(|rest| rest.strip_suffix(".charterbase"))
        })
        .filter(|branch| worktree::name::branch_name_ok(branch).is_ok())
        .filter(|branch| {
            git::run(
                &clone,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &worktree::name::as_ref(branch),
                ],
                git::READ,
            )
            .is_ok_and(|run| run.ok())
        })
        .filter(|branch| !on.iter().any(|held| held == branch))
        .map(str::to_owned)
        .collect();
    found.sort();
    found.dedup();
    Ok(found)
}

/// Whether the folder at `path`, on no branch, is at a commit its base has: the branch the
/// clone's `origin` names its default (`refs/remotes/origin/HEAD`, as the clone last fetched
/// it), or that branch of the clone's own, or else the branch the clone has checked out. Read
/// from the clone, never asked of the remote.
fn detached_on_its_base(plane: &Path, ws: &str, repo: &str, path: &Path) -> bool {
    let Ok(clone) = worktree::clone_dir(plane, ws, repo) else {
        return false;
    };
    let read = |args: &[&str]| {
        git::run(&clone, args, git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.out.trim().to_owned())
            .filter(|out| !out.is_empty())
    };
    let mut bases: Vec<String> = Vec::new();
    if let Some(remote) = read(&["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]) {
        if let Some(name) = remote.strip_prefix("refs/remotes/origin/") {
            bases.push(format!("refs/heads/{name}"));
        }
        bases.push(remote);
    }
    if bases.is_empty()
        && let Some(own) = read(&["symbolic-ref", "-q", "HEAD"])
    {
        bases.push(own);
    }
    let Some(head) = git::run(path, &["rev-parse", "--verify", "-q", "HEAD"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out.trim().to_owned())
    else {
        return false;
    };
    bases.iter().any(|base| {
        git::run(
            &clone,
            &["merge-base", "--is-ancestor", &head, base],
            git::READ,
        )
        .is_ok_and(|run| run.ok())
    })
}

/// One branch folder of a workspace, by its repo and piece.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Folder {
    pub repo: String,
    pub piece: String,
}

impl Folder {
    /// `<repo> · <piece>`, as purlis names a branch folder in a sentence.
    pub fn named(&self) -> String {
        format!("{} · {}", self.repo, self.piece)
    }
}

/// A link in one branch folder (`from`) that points into another (`into`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub from: Folder,
    pub into: Folder,
    /// Where it points, resolved: what a clearing of `into`'s build outputs keeps (R-239).
    pub target: PathBuf,
}

/// The branch folders of a workspace, of every repo, as git lists them.
#[derive(Debug, Clone, Default)]
pub struct Listed {
    /// Every repo of the workspace, by name.
    pub repos: Vec<String>,
    /// Each folder, and whether only git's record of it is left (its folder is gone).
    pub folders: Vec<(Folder, bool)>,
    /// The repos whose folders git would not list, and why.
    pub unread: Vec<(String, String)>,
    /// Each repo git listed, with its list as git gave it: what a reading of its folders is
    /// handed, so it lists the repo no more ([`own`]).
    pub pieces: Vec<(String, Vec<worktree::Piece>)>,
}

impl Listed {
    /// git's list of `repo`'s folders, as this listing read it; `Err` with why where it could
    /// not.
    pub fn of(&self, repo: &str) -> Result<&[worktree::Piece], String> {
        if let Some((_, pieces)) = self.pieces.iter().find(|(name, _)| name == repo) {
            return Ok(pieces);
        }
        Err(self
            .unread
            .iter()
            .find(|(name, _)| name == repo)
            .map_or_else(
                || format!("'{repo}' was not listed"),
                |(_, why)| why.clone(),
            ))
    }
}

/// **Every branch folder of `ws`**, of every repo, sorted; `Err` where the workspace cannot be
/// read at all.
pub fn folders(plane: &Path, ws: &str) -> Result<Listed, String> {
    let clones = crate::repos::clones(plane, ws).map_err(|why| why.to_string())?;
    let mut listed = Listed::default();
    for repo in clones.repos {
        match worktree::list(plane, ws, &repo.name) {
            Ok(found) => {
                listed.folders.extend(found.iter().map(|p| {
                    (
                        Folder {
                            repo: repo.name.clone(),
                            piece: p.piece.clone(),
                        },
                        p.prunable.is_some(),
                    )
                }));
                listed.pieces.push((repo.name.clone(), found));
            }
            Err(why) => listed.unread.push((repo.name.clone(), why.to_string())),
        }
        listed.repos.push(repo.name);
    }
    listed.folders.sort();
    Ok(listed)
}

/// **The links between a workspace's branch folders** ([`links`]), or each folder (or repo) it
/// could not read for them, named. A link in a folder nobody could read is still a link, so
/// what decides a folder is finished keeps it when this is an `Err` (fail closed).
pub type Links = Result<Vec<Link>, Vec<String>>;

/// **Every link between the branch folders of `ws`**, of every repo: a symbolic link git
/// lists as untracked or ignored in one folder whose target is inside another. A folder links
/// into itself as it likes. An untracked folder is read file by file; an ignored one is not
/// read into, so a link inside it (a `node_modules/.bin`) is not one. `Err` names every folder
/// and repo that could not be read, and the workspace where it could not be listed at all.
pub fn links(plane: &Path, ws: &str) -> Links {
    links_read(plane, ws, folders(plane, ws), link_targets)
}

/// [`links`], from its two reads: `listed`, the workspace's folders ([`folders`]), and
/// `targets`, where the links in the folder at a path point ([`link_targets`]). Apart, so a
/// test can make either fail (#8004).
fn links_read(
    plane: &Path,
    ws: &str,
    listed: Result<Listed, String>,
    targets: impl Fn(&Path) -> Option<Vec<PathBuf>> + Sync,
) -> Links {
    let listed = listed.map_err(|why| vec![format!("the workspace ({why})")])?;
    let (mut unread, there) = linkable(plane, ws, &listed, &|_| false);
    // Each folder's links, read several at once and said alive after each (#5439).
    let read = each_at_once(&there, |(_, at)| targets(at));
    let read: Vec<(Folder, PathBuf, Option<Vec<PathBuf>>)> = there
        .into_iter()
        .zip(read)
        .map(|((folder, at), targets)| (folder, at, targets))
        .collect();
    linked(read, &mut unread, &|_| false)
}

/// The folders of `listed` a link may be read from or point into, each with its real path
/// (not one already gone), and those that are not there to read, named, with every repo git
/// would not list: [`links`]' first half, for a reading that reads each folder's links itself.
/// A folder with no real path that is `going` away (#8967) is neither: it is left out.
pub(crate) fn linkable(
    plane: &Path,
    ws: &str,
    listed: &Listed,
    going: &dyn Fn(&Folder) -> bool,
) -> (Vec<String>, Vec<(Folder, PathBuf)>) {
    let mut unread: Vec<String> = listed
        .unread
        .iter()
        .map(|(repo, why)| format!("{repo} ({why})"))
        .collect();
    let mut folders: Vec<(Folder, PathBuf)> = Vec::new();
    for (folder, gone) in &listed.folders {
        if *gone {
            continue;
        }
        match worktree::path_for(plane, ws, &folder.repo, &folder.piece)
            .ok()
            .and_then(|path| std::fs::canonicalize(path).ok())
        {
            Some(real) => folders.push((folder.clone(), real)),
            None if going(folder) => {}
            None => unread.push(folder.named()),
        }
    }
    (unread, folders)
}

/// **The links between folders**, from each folder's real path and where its links point
/// ([`link_targets`], `None` where it could not be read): [`links`]' second half. `unread`
/// holds what could not be read already, and the answer is `Err` with it where anything
/// could not. A folder that could not be read and is `going` away (#8967: another removal is
/// taking it, past the line after which its folder may be gone) links nowhere.
pub(crate) fn linked(
    read: Vec<(Folder, PathBuf, Option<Vec<PathBuf>>)>,
    unread: &mut Vec<String>,
    going: &dyn Fn(&Folder) -> bool,
) -> Links {
    let mut found = Vec::new();
    for (from, _, targets) in &read {
        let Some(targets) = targets else {
            if !going(from) {
                unread.push(from.named());
            }
            continue;
        };
        for target in targets {
            if let Some((into, _, _)) = read
                .iter()
                .filter(|(other, _, _)| other != from)
                .find(|(_, real, _)| target.starts_with(real))
            {
                found.push(Link {
                    from: from.clone(),
                    into: into.clone(),
                    target: target.clone(),
                });
            }
        }
    }
    if !unread.is_empty() {
        unread.sort();
        return Err(std::mem::take(unread));
    }
    found.sort_by(|a, b| (&a.from, &a.into, &a.target).cmp(&(&b.from, &b.into, &b.target)));
    found.dedup();
    Ok(found)
}

/// Where each link git names as untracked or ignored in the folder at `at` points, resolved; a
/// link that points nowhere is left out. `None` where git could not say.
///
/// One `git status`, which is what the open read's budget allows a folder ([`crate::sweep`]).
/// `status` reads tracked files too, and a link a folder makes to another is never one of them,
/// so where it fails the same names are read without opening any (#8373): one tracked file git
/// could not read kept every folder of the workspace. A `status` that did not finish (its time
/// ran out) is not read again: the answer is `None`, and the folder costs one time limit.
pub(crate) fn link_targets(at: &Path) -> Option<Vec<PathBuf>> {
    link_targets_within(at, git::READ)
}

/// [`link_targets`], with `limit` for each git read.
fn link_targets_within(at: &Path, limit: std::time::Duration) -> Option<Vec<PathBuf>> {
    let run = |args: &[&str]| git::run(at, args, limit).ok().filter(git::Run::ok);
    let status = git::run(
        at,
        &[
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
        ],
        limit,
    )
    .ok()
    // No exit code: it was stopped, not refused by git.
    .filter(|seen| seen.code.is_some())?;
    let named: Vec<String> = match Some(status).filter(git::Run::ok) {
        Some(seen) => seen
            .out
            .split('\0')
            .filter_map(|entry| {
                entry
                    .strip_prefix("?? ")
                    .or_else(|| entry.strip_prefix("!! "))
            })
            .map(str::to_owned)
            .collect(),
        None => {
            // The untracked files, then the ignored ones: an ignored folder is named and not
            // read into (`--directory`, and never with `--no-empty-directory`, which drops the
            // links inside a folder that holds only ignored files).
            let untracked = run(&["ls-files", "-z", "--others", "--exclude-standard"])?;
            let ignored = run(&[
                "ls-files",
                "-z",
                "--others",
                "--exclude-standard",
                "--ignored",
                "--directory",
            ])?;
            untracked
                .out
                .split('\0')
                .chain(ignored.out.split('\0'))
                .map(str::to_owned)
                .collect()
        }
    };
    Some(
        named
            .iter()
            .filter(|path| !path.is_empty() && !path.ends_with('/'))
            .map(|path| at.join(path))
            .filter(|path| {
                path.symlink_metadata()
                    .is_ok_and(|meta| meta.file_type().is_symlink())
            })
            .filter_map(|path| std::fs::canonicalize(path).ok())
            .collect(),
    )
}

/// Why a folder is kept where [`links`] could not read `unread`, as a clause.
pub fn unread_links(unread: &[String]) -> String {
    format!(
        "another folder may link into it, and purlis could not read {}: check git can read \
         them, then try again",
        quoted(unread)
    )
}

/// `paths`, each in backticks, joined: what a refusal names.
pub(crate) fn quoted(paths: &[String]) -> String {
    paths
        .iter()
        .map(|path| format!("`{path}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The folders of `links` that link into `folder`, named, sorted.
pub fn linking_into(links: &[Link], folder: &Folder) -> Vec<String> {
    let mut by: Vec<String> = links
        .iter()
        .filter(|link| &link.into == folder && false)
        .map(|link| link.from.named())
        .collect();
    by.dedup();
    by
}

/// **Why the folder `piece` of `repo` is not finished by its files, commits and the links of
/// the workspace's other folders into it**, or how its commits stand. Its task and its chat
/// are the caller's to read.
pub fn as_it_stands(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
    forge: Forge<'_>,
) -> Result<Commits, NotFinished> {
    let listed = worktree::list(plane, ws, repo).map_err(|why| why.to_string());
    let commits = own(
        plane,
        ws,
        repo,
        piece,
        listed.as_deref().map_err(String::as_str),
        forge,
    )?;
    let links = links(plane, ws).map_err(|unread| NotFinished::Unread(unread_links(&unread)))?;
    let by = linking_into(
        &links,
        &Folder {
            repo: repo.to_owned(),
            piece: piece.to_owned(),
        },
    );
    if by.is_empty() {
        Ok(commits)
    } else {
        Err(NotFinished::LinkedInto(by))
    }
}

/// The most folders read at once: each reading is a handful of git processes, and a reading
/// waits on the disk as much as on a core.
const AT_ONCE: usize = 8;

/// `judge` of each of `items`, in their order, read on as many threads as the machine has
/// cores, at most [`AT_ONCE`] (#5439): each folder's reading is its own and only reads, and a
/// workspace of about 290 folders took 21 minutes read one by one. A thread that panics
/// panics this one, once the others have read what is left.
///
/// Each thread runs its git as this one does ([`git::within`]), counts what it starts where
/// this one does ([`crate::forklock::counting`]), and says the work is alive after each item it
/// read ([`crate::hookwire::alive`]): a chat's wait on the app bounds a silence, and a
/// workspace may hold any number of folders.
pub(crate) fn each_at_once<T: Sync, R: Send>(
    items: &[T],
    judge: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    each_at_most(items, AT_ONCE, judge)
}

/// [`each_at_once`], on at most `at_most` threads: min(`at_most`, the machine's cores, the
/// items), at least one.
pub(crate) fn each_at_most<T: Sync, R: Send>(
    items: &[T],
    at_most: usize,
    judge: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let isolation = git::isolation();
    let pulse = alive::held();
    let counting = crate::forklock::counting::carried();
    // A removal's mark holds every git call to its time; its readers' calls too.
    let mark = git::mark::carried();
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .clamp(1, at_most.max(1))
        .min(items.len());
    let next = AtomicUsize::new(0);
    let read: Vec<(usize, R)> = std::thread::scope(|scope| {
        let reading: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let (read, timed_out) = git::mark::carry(mark.clone(), || {
                        git::within(isolation.as_ref(), || {
                            alive::within(pulse.as_ref(), || {
                                counting.within(|| {
                                    let mut read = Vec::new();
                                    loop {
                                        let at = next.fetch_add(1, Ordering::Relaxed);
                                        let Some(item) = items.get(at) else {
                                            return read;
                                        };
                                        read.push((at, judge(item)));
                                        alive::beat();
                                    }
                                })
                            })
                        })
                    });
                    if timed_out {
                        stopped.store(true, Ordering::Relaxed);
                    }
                    read
                })
            })
            .collect();
        reading
            .into_iter()
            .flat_map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
            })
            .collect()
    });
    if stopped.load(Ordering::Relaxed) {
        git::mark::timed_out();
    }
    let mut out: Vec<Option<R>> = items.iter().map(|_| None).collect();
    for (at, judged) in read {
        out[at] = Some(judged);
    }
    out.into_iter()
        .map(|judged| judged.expect("every item is taken by one thread and read"))
        .collect()
}

#[cfg(test)]
mod links_tests;
