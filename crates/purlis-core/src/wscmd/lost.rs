// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What would cease to exist with a clone** (#11201): the one rule every act that deletes a
//! clone is held to, for the clone and the branch folders cut from it alike.
//!
//! A clone's folder holds the only copy of every commit no remote-tracking ref reaches: on any
//! local branch, whether it is checked out or not and whether it has an upstream or not, on the
//! HEAD of the clone or of a folder cut from it that is on no branch, and in the stash. "Ahead
//! of its upstream" is only the first of those, and was once all that was asked.
//!
//! **What stays silent, because a guard that fires on the harmless case teaches `--force`**
//! (charter#104): a branch whose every commit a remote-tracking ref reaches, a branch with no
//! commit of its own, a repository with no commit at all, and a branch whose change is on the
//! remote under another commit ([`standing::work_is_in`]): squash-merged there, or sent as one
//! commit. That is a proof from what the clone has fetched, never a guess: what cannot be shown
//! to be there is named.
//!
//! **A repository with no remote is named**, for its commits exist only here.
//!
//! **What this cannot know.** The network is not asked, so a remote-tracking ref counts as the
//! remote holding its commits, though the branch may be gone there since. A commit only a tag
//! reaches is not read: a tag made here cannot be told from one that was fetched. Neither is a
//! commit only a reflog holds, which was amended or rebased away.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::counts::{counted, plural};
use crate::worktree::{git, porcelain, standing, walk};

/// How many of a clone's branches are named before the rest are said as one line. A branch
/// open in a folder of its own is always named.
const BRANCHES_NAMED: usize = 5;

/// How many branches are looked for on the remote by what they change, and for how long: past
/// either, a branch is named without being looked for.
const LOOKED_FOR: usize = 50;
const LOOKED_FOR_WITHIN: Duration = Duration::from_secs(10);

/// One thing that would cease to exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lost {
    /// The folder cut from the clone that has it checked out; `None` for the clone itself.
    pub folder: Option<PathBuf>,
    /// The submodule that holds it, by its name; `None` for the clone itself.
    pub submodule: Option<String>,
    /// What it is, with no name before it: `3 commits on fix-login that were never pushed`.
    pub said: String,
}

/// **Everything that would cease to exist with `clone`**, beyond what is uncommitted in it and
/// in its folders; or, where git did not answer, why. Never an empty list for that.
pub(crate) fn with_clone(clone: &Path) -> Result<Vec<Lost>, String> {
    let git_dir = clone.join(".git");
    let mut out = in_repository(clone, &[], &git_dir)?;
    for (name, module) in submodules(&git_dir)? {
        let unread = |why: String| format!("its submodule {name}: {why}");
        let of_it = |said: String| Lost {
            folder: None,
            submodule: Some(name.clone()),
            said,
        };
        // Named, for the folder is a git directory with no work tree of its own around it.
        let here = ["--git-dir=.", "--work-tree=."];
        if uncommitted_in(&module, &here).map_err(unread)? {
            out.push(of_it("uncommitted changes".to_owned()));
        }
        let held = in_repository(&module, &here, &module).map_err(unread)?;
        out.extend(held.into_iter().map(|lost| of_it(lost.said)));
    }
    Ok(out)
}

/// A commit something in the clone names: a local branch, or a HEAD on none.
struct Tip {
    sha: String,
    branch: Option<String>,
    upstream: String,
    /// Whether the clone itself, not a folder cut from it, has it checked out.
    current: bool,
    folder: Option<PathBuf>,
}

/// What one repository alone holds. `named` is what names it to git, before the verb.
fn in_repository(dir: &Path, named: &[&str], git_dir: &Path) -> Result<Vec<Lost>, String> {
    let refs = Refs::read(dir, named)?;
    let tips = tips(dir, named, &refs)?;
    let graph = Graph::never_pushed(dir, named, git_dir, &tips)?;
    let mut out = Vec::new();
    let began = Instant::now();
    let mut left = Vec::new();
    for (nth, tip) in graph.ends(&tips).into_iter().enumerate() {
        let looked_for = nth < LOOKED_FOR && began.elapsed() < LOOKED_FOR_WITHIN;
        if !(looked_for && refs.has_the_work_of(dir, named, tip)) {
            left.push(tip);
        }
    }
    let mut seen = HashSet::new();
    let mut rest = Vec::new();
    let mut plain = 0;
    for tip in left {
        if tip.folder.is_none() {
            plain += 1;
            if plain > BRANCHES_NAMED {
                rest.push(tip);
                continue;
            }
        }
        let mut own = HashSet::new();
        graph.reach(&tip.sha, &mut own);
        let on = match &tip.branch {
            Some(branch) => crate::shown::line(branch),
            None => "no branch".to_owned(),
        };
        out.push(Lost {
            folder: tip.folder.clone(),
            submodule: None,
            said: never_pushed(own.len(), &on),
        });
        seen.extend(own);
    }
    if !rest.is_empty() {
        let before = seen.len();
        for tip in &rest {
            graph.reach(&tip.sha, &mut seen);
        }
        let on = counted(rest.len(), "more branch", "more branches");
        out.push(Lost {
            folder: None,
            submodule: None,
            said: never_pushed(seen.len() - before, &on),
        });
    }
    if refs.stash {
        out.push(Lost {
            folder: None,
            submodule: None,
            said: counted(stashes(dir, named), "stash", "stashes"),
        });
    }
    Ok(out)
}

fn never_pushed(commits: usize, on: &str) -> String {
    format!(
        "{} on {on} that {} never pushed",
        counted(commits, "commit", "commits"),
        plural(commits, "was", "were")
    )
}

/// What git answers to `args`, or why it did not.
fn asked(dir: &Path, named: &[&str], args: &[&str]) -> Result<git::Run, String> {
    let argv: Vec<&str> = named.iter().chain(args).copied().collect();
    let ran = walk::run(dir, &argv, git::READ).map_err(|why| why.to_string())?;
    match ran.ok() {
        true => Ok(ran),
        false => Err(unanswered(ran.code, &ran.err)),
    }
}

/// Why git did not answer, in its own words where it said any.
fn unanswered(code: Option<i32>, err: &str) -> String {
    match (code, err.lines().map(str::trim).find(|l| !l.is_empty())) {
        (None, _) => format!("git did not answer within {} seconds", git::READ.as_secs()),
        (_, Some(said)) => said.to_owned(),
        (Some(code), None) => format!("git exited {code}"),
    }
}

/// The refs that say what is here and what the remotes hold.
struct Refs {
    /// Each local branch: its commit, its name, and its upstream's ref or nothing.
    heads: Vec<(String, String, String)>,
    /// Every remote-tracking ref, by its whole name.
    remotes: Vec<String>,
    /// The branches the remotes name their default.
    defaults: Vec<String>,
    stash: bool,
}

impl Refs {
    fn read(dir: &Path, named: &[&str]) -> Result<Self, String> {
        let ran = asked(
            dir,
            named,
            &[
                "for-each-ref",
                "--format=%(objectname)%09%(refname)%09%(upstream)%09%(symref)",
                "refs/heads",
                "refs/remotes",
                "refs/stash",
            ],
        )?;
        // git leaves out a ref it cannot read and still exits 0.
        if let Some(broken) = ran.err.lines().find(|line| line.contains("broken ref")) {
            return Err(broken.trim().to_owned());
        }
        let mut refs = Self {
            heads: Vec::new(),
            remotes: Vec::new(),
            defaults: Vec::new(),
            stash: false,
        };
        for line in ran.out.lines() {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            let (sha, name, upstream, symref) = (next(), next(), next(), next());
            if let Some(branch) = name.strip_prefix("refs/heads/") {
                let (sha, upstream) = (sha.to_owned(), upstream.to_owned());
                refs.heads.push((sha, branch.to_owned(), upstream));
            } else if name == "refs/stash" {
                refs.stash = true;
            } else if symref.is_empty() {
                refs.remotes.push(name.to_owned());
            } else {
                refs.defaults.push(symref.to_owned());
            }
        }
        Ok(refs)
    }

    /// Whether the change `tip` makes is on a remote under other commits: in the branch it is
    /// sent to, or in a remote's default branch.
    fn has_the_work_of(&self, dir: &Path, named: &[&str], tip: &Tip) -> bool {
        // A submodule's history is read by its git directory alone, which the proof is not.
        if !named.is_empty() {
            return false;
        }
        let same_name = tip.branch.as_ref().map(|branch| format!("/{branch}"));
        let sent_to = self.remotes.iter().filter(|remote| {
            **remote == tip.upstream
                || same_name
                    .as_ref()
                    .is_some_and(|end| remote.ends_with(end.as_str()))
        });
        let mut tried = HashSet::new();
        sent_to
            .chain(&self.defaults)
            .filter(|target| tried.insert(target.as_str()))
            .any(|target| standing::work_is_in(dir, &tip.sha, target))
    }
}

/// Every commit the clone's own names are at: each local branch, and the HEAD of the clone and
/// of each folder cut from it that is on no branch.
fn tips(dir: &Path, named: &[&str], refs: &Refs) -> Result<Vec<Tip>, String> {
    let listed = asked(dir, named, &["worktree", "list", "--porcelain"])?;
    let rows = porcelain::parse(&listed.out);
    // The clone itself is the first git lists.
    let folder_of = |nth: usize, row: &porcelain::Row| {
        (nth > 0 && row.prunable.is_none()).then(|| row.path.clone())
    };
    let mut open: HashMap<&str, (bool, Option<PathBuf>)> = HashMap::new();
    let mut out = Vec::new();
    for (nth, row) in rows.iter().enumerate() {
        let folder = folder_of(nth, row);
        match (&row.branch, &row.head) {
            (Some(branch), _) => {
                open.insert(branch, (nth == 0, folder));
            }
            // Not yet born, git writes it as zeros.
            (None, Some(sha)) if sha.bytes().any(|b| b != b'0') => out.push(Tip {
                sha: sha.clone(),
                branch: None,
                upstream: String::new(),
                current: nth == 0,
                folder,
            }),
            _ => {}
        }
    }
    for (sha, branch, upstream) in &refs.heads {
        let (current, folder) = open.remove(branch.as_str()).unwrap_or_default();
        out.push(Tip {
            sha: sha.clone(),
            branch: Some(branch.clone()),
            upstream: upstream.clone(),
            current,
            folder,
        });
    }
    // The order they are said in, and which name a commit several are at goes by.
    out.sort_by(|a, b| {
        let key = |tip: &Tip| (tip.branch.is_none(), !tip.current, tip.folder.is_none());
        key(a).cmp(&key(b)).then_with(|| a.branch.cmp(&b.branch))
    });
    Ok(out)
}

/// The commits no remote-tracking ref reaches, each with its parents.
struct Graph(HashMap<String, Vec<String>>);

impl Graph {
    /// One walk for every tip, however many there are.
    fn never_pushed(
        dir: &Path,
        named: &[&str],
        git_dir: &Path,
        tips: &[Tip],
    ) -> Result<Self, String> {
        if tips.is_empty() {
            return Ok(Self(HashMap::new()));
        }
        let mut from: String = tips.iter().map(|tip| format!("{}\n", tip.sha)).collect();
        // A shallow clone's oldest commits came from a remote, though a later shallow fetch may
        // have left them out of every remote-tracking ref's history.
        match std::fs::read_to_string(git_dir.join("shallow")) {
            Ok(shallow) => from.extend(shallow.lines().map(|sha| format!("^{}\n", sha.trim()))),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => return Err(format!("its shallow file: {why}")),
        }
        let walk = ["rev-list", "--parents", "--stdin", "--not", "--remotes"];
        let argv: Vec<&str> = named.iter().chain(&walk).copied().collect();
        let ran = git::run_with_input(dir, &argv, from.into_bytes(), git::READ)
            .map_err(|why| why.to_string())?;
        if ran.code != Some(0) {
            return Err(unanswered(ran.code, &String::from_utf8_lossy(&ran.err)));
        }
        let commits = String::from_utf8_lossy(&ran.out)
            .lines()
            .filter_map(|line| {
                let mut shas = line.split(' ').map(str::to_owned);
                Some((shas.next()?, shas.collect()))
            })
            .collect();
        Ok(Self(commits))
    }

    /// The tips no other tip holds, one for each commit: together they reach every commit here.
    fn ends<'a>(&self, tips: &'a [Tip]) -> Vec<&'a Tip> {
        let inner: HashSet<&str> = self.0.values().flatten().map(String::as_str).collect();
        let mut taken = HashSet::new();
        tips.iter()
            .filter(|tip| self.0.contains_key(&tip.sha) && !inner.contains(tip.sha.as_str()))
            .filter(|tip| taken.insert(tip.sha.as_str()))
            .collect()
    }

    /// Adds to `seen` every commit here that `from` reaches and `seen` does not hold.
    fn reach<'a>(&'a self, from: &str, seen: &mut HashSet<&'a str>) {
        let mut next = vec![from];
        while let Some(sha) = next.pop() {
            if let Some((sha, parents)) = self.0.get_key_value(sha)
                && seen.insert(sha)
            {
                next.extend(parents.iter().map(String::as_str));
            }
        }
    }
}

/// How many stashes there are, where there is one: at least that one, whatever its log says.
fn stashes(dir: &Path, named: &[&str]) -> usize {
    let log = ["log", "--walk-reflogs", "--format=%H", "refs/stash", "--"];
    asked(dir, named, &log).map_or(1, |ran| ran.out.lines().count().max(1))
}

/// The git directories of the submodules a clone keeps, by name: under its own git directory,
/// and under the record of each folder cut from it.
fn submodules(git_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut out = Vec::new();
    modules_below(&git_dir.join("modules"), "", 0, &mut out)?;
    for record in folders_in(&git_dir.join("worktrees"))? {
        modules_below(&record.join("modules"), "", 0, &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// How many folders deep a submodule's git directory is looked for: a name with slashes is one
/// a part, and a submodule of a submodule two more. Deeper is not read as none.
const MODULES_WITHIN: usize = 24;

fn modules_below(
    folder: &Path,
    above: &str,
    depth: usize,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    if depth > MODULES_WITHIN {
        return Err(format!("{} is too deep to read", folder.display()));
    }
    for at in folders_in(folder)? {
        let part = at.file_name().unwrap_or_default().to_string_lossy();
        let name = match above {
            "" => part.into_owned(),
            above => format!("{above}/{part}"),
        };
        if at.join("HEAD").symlink_metadata().is_ok() && at.join("objects").is_dir() {
            modules_below(&at.join("modules"), &name, depth + 2, out)?;
            out.push((name, at));
        } else {
            modules_below(&at, &name, depth + 1, out)?;
        }
    }
    Ok(())
}

/// The folders in `folder`, no link followed; none where it is not there.
fn folders_in(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let unread = |why: std::io::Error| format!("{}: {why}", folder.display());
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(unread(why)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unread)?;
        if entry.file_type().map_err(unread)?.is_dir() {
            out.push(entry.path());
        }
    }
    Ok(out)
}

/// Whether the submodule kept at `module` has uncommitted changes where it is checked out: the
/// clone's own `status` reads a submodule by its commit alone.
fn uncommitted_in(module: &Path, named: &[&str]) -> Result<bool, String> {
    let argv: Vec<&str> = named
        .iter()
        .chain(&["config", "--get", "core.worktree"])
        .copied()
        .collect();
    let ran = git::run(module, &argv, git::READ).map_err(|why| why.to_string())?;
    // 1 is that no work tree is set: it is not checked out.
    if ran.code == Some(1) {
        return Ok(false);
    }
    if !ran.ok() {
        return Err(unanswered(ran.code, &ran.err));
    }
    let tree = module.join(ran.line().trim());
    if tree.join(".git").symlink_metadata().is_err() {
        return Ok(false);
    }
    // Both named, so git finds neither for itself through a file in the submodule's folder.
    let real = |path: &Path| {
        std::fs::canonicalize(path)
            .map(|path| path.display().to_string())
            .map_err(|why| why.to_string())
    };
    let git_dir = format!("--git-dir={}", real(module)?);
    let tree = format!("--work-tree={}", real(&tree)?);
    let status = ["--no-optional-locks", "status", "--porcelain"];
    let seen = asked(module, &[&git_dir, &tree], &status)?;
    Ok(!seen.out.trim().is_empty())
}

#[cfg(test)]
mod tests;
