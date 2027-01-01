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
//! **A repository with no remote is named**, for its commits exist only here. So is a branch
//! that came back from a runner: purlis keeps it as `refs/remotes/<pool>/<branch>`, or under
//! [`LEFT`] once the pool is forgotten, and neither is a remote that holds it. Only a ref of a
//! remote the clone is set up with counts as one, and not one that is a folder inside what is
//! being deleted ([`Ours`]).
//!
//! **What this cannot know.** The network is not asked, so a remote-tracking ref counts as the
//! remote holding its commits, though the branch may be gone there since. A commit only a tag
//! reaches is not read: a tag made here cannot be told from one that was fetched. Neither is a
//! commit only a reflog holds, which was amended or rebased away.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::codelink::LEFT;
use crate::counts::counted;
use crate::worktree::{git, porcelain, standing, walk};

/// How many of a clone's branches are named before the rest are said as one line. A branch
/// open in a folder of its own is always named.
const BRANCHES_NAMED: usize = 5;

/// How many branches are looked for on the remote by what they change, and for how long: past
/// either, a branch is named without being looked for.
const LOOKED_FOR: usize = 50;
const LOOKED_FOR_WITHIN: Duration = Duration::from_secs(10);

/// Each commit whose change was shown to be in another, with that other: true of the two for
/// ever. **Kept so that a press is answered from the reading it was asked by** ([`Proofs::Kept`]):
/// a removal is refused where a line is new since the person was asked, and a reading that
/// proved fewer branches than the first, or others, would refuse over nothing new.
static SHOWN: LazyLock<Mutex<HashSet<(String, String)>>> = LazyLock::new(Mutex::default);

/// Which proofs that a branch's work is on a remote a reading goes by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Proofs {
    /// Those kept, and new ones: to ask the person.
    New,
    /// Only those kept: to do what the person answered. A branch no earlier reading showed to be
    /// on a remote is named, so one that was committed to since is.
    Kept,
    /// None: for a submodule, whose history is read by its git directory alone, which the proof
    /// is not.
    Not,
}

/// One thing that would cease to exist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lost {
    /// The folder cut from the clone that has it checked out; `None` for the clone itself.
    pub folder: Option<PathBuf>,
    /// The submodule that holds it, by its name; `None` for the clone itself.
    pub submodule: Option<String>,
    /// What it is, with no name before it: `3 commits on fix-login that no remote branch here
    /// has`.
    pub said: String,
}

/// **Everything that would cease to exist with `clone`**, beyond what is uncommitted in it and
/// in its folders; or, where git did not answer, why. Never an empty list for that. `gone` is
/// the folder being deleted, `clone` or one it is in: a remote in there goes too.
pub(crate) fn with_clone(clone: &Path, gone: &Path, proofs: Proofs) -> Result<Vec<Lost>, String> {
    let git_dir = clone.join(".git");
    // Named, so a broken `.git` is not answered by a repository above it.
    let mut out = in_repository(clone, &["--git-dir=.git"], &git_dir, gone, proofs)?;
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
        let held = in_repository(&module, &here, &module, gone, Proofs::Not).map_err(unread)?;
        out.extend(held.into_iter().map(|lost| of_it(lost.said)));
    }
    Ok(out)
}

/// A commit something in the clone names: a local branch, a branch that came from elsewhere and
/// is on no remote that stays ([`Refs::elsewhere`]), or a HEAD on none.
struct Tip {
    sha: String,
    /// What it is called: one from elsewhere is `<where>/<branch>`.
    branch: Option<String>,
    from_elsewhere: bool,
    upstream: String,
    /// Whether the clone itself, not a folder cut from it, has it checked out.
    current: bool,
    folder: Option<PathBuf>,
}

/// What one repository alone holds. `named` is what names it to git, before the verb.
fn in_repository(
    dir: &Path,
    named: &[&str],
    git_dir: &Path,
    gone: &Path,
    proofs: Proofs,
) -> Result<Vec<Lost>, String> {
    let refs = Refs::read(dir, named, gone)?;
    let tips = tips(dir, named, &refs)?;
    let graph = Graph::on_no_remote(dir, named, git_dir, &tips, &refs)?;
    let mut out = Vec::new();
    let known = match proofs {
        Proofs::Not => HashSet::new(),
        Proofs::New | Proofs::Kept => refs.known(dir, named, &tips),
    };
    let proves = proofs == Proofs::New;
    let left = not_shown_to_be_there(dir, &graph, &tips, &refs, &known, proves);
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
            said: on_no_remote(own.len(), &on),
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
            said: on_no_remote(seen.len() - before, &on),
        });
    }
    let mut stashed = set_aside(git_dir)?;
    if refs.stash {
        stashed += stashes(dir, named);
    }
    if stashed > 0 {
        out.push(Lost {
            folder: None,
            submodule: None,
            said: counted(stashed, "stash", "stashes"),
        });
    }
    Ok(out)
}

/// The tips to name: the ends, less each whose work is on a remote under other commits, which is
/// `known` already or, where it `proves`, looked for. A branch
/// below one of those is then an end itself, and answers for itself: it can hold a version that
/// the branch above it rewrote before that was merged.
fn not_shown_to_be_there<'a>(
    dir: &Path,
    graph: &Graph,
    tips: &'a [Tip],
    refs: &Refs,
    known: &HashSet<String>,
    proves: bool,
) -> Vec<&'a Tip> {
    let began = Instant::now();
    let mut waiting: Vec<&Tip> = tips.iter().collect();
    let mut looked = HashSet::new();
    loop {
        let ends = graph.ends(&waiting);
        let mut there = HashSet::new();
        for tip in &ends {
            let sha = tip.sha.as_str();
            let may = proves && looked.len() < LOOKED_FOR && began.elapsed() < LOOKED_FOR_WITHIN;
            if known.contains(sha) || may && looked.insert(sha) && refs.has_the_work_of(dir, tip) {
                there.insert(sha);
            }
        }
        if there.is_empty() {
            return ends;
        }
        waiting.retain(|tip| !there.contains(tip.sha.as_str()));
    }
}

/// Not "never pushed": a fork's branch a forge holds as a pull request, or a tag's commit, is on
/// a remote and on no branch this clone has fetched from one.
fn on_no_remote(commits: usize, on: &str) -> String {
    let commits = counted(commits, "commit", "commits");
    format!("{commits} on {on} that no remote branch here has")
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

/// Where the remotes this clone is set up with keep what was fetched from them: each one's own
/// folder of refs, and wherever its fetch settings say. A remote that is a folder in what is
/// being deleted is none of them.
struct Ours(Vec<String>);

impl Ours {
    fn read(dir: &Path, named: &[&str], gone: &Path) -> Result<Self, String> {
        let settings = ["config", "--get-regexp", r"^remote\..*\.(url|fetch)$"];
        let argv: Vec<&str> = named.iter().chain(&settings).copied().collect();
        let ran = walk::run(dir, &argv, git::READ).map_err(|why| why.to_string())?;
        // 1 is that there is none.
        if !ran.ok() && ran.code != Some(1) {
            return Err(unanswered(ran.code, &ran.err));
        }
        let set: Vec<(&str, &str, &str)> = ran
            .out
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once(' ').unwrap_or((line, ""));
                let (name, setting) = key.strip_prefix("remote.")?.rsplit_once('.')?;
                Some((name, setting, value))
            })
            .collect();
        let going: HashSet<&str> = set
            .iter()
            .filter(|(_, setting, value)| *setting == "url" && is_in(dir, value, gone))
            .map(|(name, ..)| *name)
            .collect();
        let mut under = Vec::new();
        for (name, setting, value) in set {
            if going.contains(name) {
                continue;
            }
            under.push(format!("refs/remotes/{name}/"));
            if setting == "fetch"
                && let Some((_, to)) = value.split_once(':')
                && to.starts_with("refs/remotes/")
            {
                under.push(to.split('*').next().unwrap_or(to).to_owned());
            }
        }
        Ok(Self(under))
    }

    fn holds(&self, name: &str) -> bool {
        self.0.iter().any(|under| name.starts_with(under.as_str()))
    }
}

/// Whether the remote address `url`, as the repository at `dir` has it, is a folder in `gone`.
/// Any other address names no folder there is, or one that stays.
fn is_in(dir: &Path, url: &str, gone: &Path) -> bool {
    let at = dir.join(url.strip_prefix("file://").unwrap_or(url));
    match (std::fs::canonicalize(at), std::fs::canonicalize(gone)) {
        (Ok(at), Ok(gone)) => at.starts_with(gone),
        _ => false,
    }
}

/// The refs that say what is here and what the remotes hold.
struct Refs {
    /// Each local branch: its commit, its name, and its upstream's ref or nothing.
    heads: Vec<(String, String, String)>,
    /// Every remote-tracking ref of a remote the clone has: its commit and its whole name.
    remotes: Vec<(String, String)>,
    /// Each other branch that was fetched: one that came back from a runner, or one of a remote
    /// that goes with the clone. Its commit, and `<pool>/<branch>` or `<remote>/<branch>`.
    elsewhere: Vec<(String, String)>,
    /// The branches the remotes name their default.
    defaults: Vec<String>,
    stash: bool,
}

impl Refs {
    fn read(dir: &Path, named: &[&str], gone: &Path) -> Result<Self, String> {
        let ours = Ours::read(dir, named, gone)?;
        let ran = asked(
            dir,
            named,
            &[
                "for-each-ref",
                "--format=%(objectname)%09%(refname)%09%(upstream)%09%(symref)",
                "refs/heads",
                "refs/remotes",
                "refs/stash",
                LEFT,
            ],
        )?;
        // git leaves out a ref it cannot read, or whose name it will not take, and still exits
        // 0. One that only says what a remote had can only make more be named, so it is let be:
        // a remote's HEAD is left dangling whenever its default branch is renamed.
        let of_a_remote = |line: &str| ours.0.iter().any(|under| line.contains(under.as_str()));
        let broken = |line: &&str| line.contains("broken") && !of_a_remote(line);
        if let Some(broken) = ran.err.lines().find(broken) {
            return Err(broken.trim().to_owned());
        }
        let mut refs = Self {
            heads: Vec::new(),
            remotes: Vec::new(),
            elsewhere: Vec::new(),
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
            } else if let Some(left) = name.strip_prefix(LEFT) {
                // `<pool>/<forget>/<branch>`: which forget kept it says nothing to a person.
                let mut parts = left.splitn(3, '/');
                let (pool, _, branch) = (parts.next(), parts.next(), parts.next());
                let shown = match (pool, branch) {
                    (Some(pool), Some(branch)) => format!("{pool}/{branch}"),
                    _ => left.to_owned(),
                };
                refs.elsewhere.push((sha.to_owned(), shown));
            } else if !ours.holds(name) {
                // One that only points at another is said as that one.
                if symref.is_empty() {
                    let shown = name.strip_prefix("refs/remotes/").unwrap_or(name);
                    refs.elsewhere.push((sha.to_owned(), shown.to_owned()));
                }
            } else if symref.is_empty() {
                refs.remotes.push((sha.to_owned(), name.to_owned()));
            } else {
                refs.defaults.push(symref.to_owned());
            }
        }
        Ok(refs)
    }

    /// The commits the change `tip` makes is looked for in: the branch it is sent to on each
    /// remote, and each remote's default branch.
    fn looked_in(&self, tip: &Tip) -> Vec<&str> {
        let same_name = tip.branch.as_ref().map(|branch| {
            let own = match branch.split_once('/') {
                Some((_, own)) if tip.from_elsewhere => own,
                _ => branch,
            };
            format!("/{own}")
        });
        let sent_to = |name: &String| {
            *name == tip.upstream || same_name.as_ref().is_some_and(|end| name.ends_with(end))
        };
        let (mut first, mut then) = (Vec::new(), Vec::new());
        for (sha, name) in &self.remotes {
            if sent_to(name) {
                first.push(sha.as_str());
            } else if self.defaults.contains(name) {
                then.push(sha.as_str());
            }
        }
        first.extend(then);
        let mut tried = HashSet::new();
        first.retain(|sha| tried.insert(*sha));
        first
    }

    /// The `tips` whose change an earlier reading showed to be in a commit that is still in a
    /// remote's history: the remote may have gained others since, as each fetch brings.
    fn known(&self, dir: &Path, named: &[&str], tips: &[Tip]) -> HashSet<String> {
        let ours: HashSet<&str> = tips.iter().map(|tip| tip.sha.as_str()).collect();
        let kept: Vec<(String, String)> = {
            let shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
            let of_ours = |(tip, _): &&(String, String)| ours.contains(tip.as_str());
            shown.iter().filter(of_ours).cloned().collect()
        };
        let now: HashSet<&str> = self.remotes.iter().map(|(sha, _)| sha.as_str()).collect();
        let moved = kept.iter().map(|(_, target)| target.as_str());
        let moved: HashSet<&str> = moved.filter(|target| !now.contains(target)).collect();
        // git lists each of them that no remote's branch reaches, and where it does not answer
        // none of them counts.
        let mut off: Option<String> = Some(String::new());
        if !moved.is_empty() {
            let mut from: String = moved.iter().map(|sha| format!("{sha}\n")).collect();
            from.extend(now.iter().map(|sha| format!("^{sha}\n")));
            let argv: Vec<&str> = named
                .iter()
                .chain(&["rev-list", "--stdin"])
                .copied()
                .collect();
            off = git::run_with_input(dir, &argv, from.into_bytes(), git::READ)
                .ok()
                .filter(|ran| ran.code == Some(0))
                .map(|ran| String::from_utf8_lossy(&ran.out).into_owned());
        }
        let off: Option<HashSet<&str>> = off.as_ref().map(|off| off.lines().collect());
        let stays = |target: &str| {
            now.contains(target) || off.as_ref().is_some_and(|off| !off.contains(target))
        };
        kept.iter()
            .filter(|(_, target)| stays(target))
            .map(|(tip, _)| tip.clone())
            .collect()
    }

    /// Whether the change `tip` makes is on a remote under other commits.
    fn has_the_work_of(&self, dir: &Path, tip: &Tip) -> bool {
        let found = self
            .looked_in(tip)
            .into_iter()
            .find(|target| standing::work_is_in(dir, &tip.sha, target));
        if let Some(target) = found {
            let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
            shown.insert((tip.sha.clone(), target.to_owned()));
        }
        found.is_some()
    }
}

/// Every commit the clone's own names are at: each local branch, each branch from elsewhere, and
/// the HEAD of the clone and of each folder cut from it that is on no branch.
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
                from_elsewhere: false,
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
            from_elsewhere: false,
            upstream: upstream.clone(),
            current,
            folder,
        });
    }
    out.extend(refs.elsewhere.iter().map(|(sha, shown)| Tip {
        sha: sha.clone(),
        branch: Some(shown.clone()),
        from_elsewhere: true,
        upstream: String::new(),
        current: false,
        folder: None,
    }));
    // The order they are said in, and which name a commit several are at goes by.
    out.sort_by(|a, b| {
        let key = |tip: &Tip| {
            let named = (tip.branch.is_none(), tip.from_elsewhere);
            (named, !tip.current, tip.folder.is_none())
        };
        key(a).cmp(&key(b)).then_with(|| a.branch.cmp(&b.branch))
    });
    Ok(out)
}

/// The commits no remote-tracking ref reaches, each with its parents.
struct Graph(HashMap<String, Vec<String>>);

impl Graph {
    /// One walk for every tip, however many there are.
    fn on_no_remote(
        dir: &Path,
        named: &[&str],
        git_dir: &Path,
        tips: &[Tip],
        refs: &Refs,
    ) -> Result<Self, String> {
        if tips.is_empty() {
            return Ok(Self(HashMap::new()));
        }
        let mut from: String = tips.iter().map(|tip| format!("{}\n", tip.sha)).collect();
        from.extend(refs.remotes.iter().map(|(sha, _)| format!("^{sha}\n")));
        // A shallow clone's oldest commits came from a remote, though a later shallow fetch may
        // have left them out of every remote-tracking ref's history.
        match std::fs::read_to_string(git_dir.join("shallow")) {
            Ok(shallow) => from.extend(shallow.lines().map(|sha| format!("^{}\n", sha.trim()))),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => return Err(format!("its shallow file: {why}")),
        }
        let walk = ["rev-list", "--parents", "--stdin"];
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

    /// The tips no other of `tips` holds, one for each commit: together they reach every commit
    /// here that any of them does.
    fn ends<'a>(&self, tips: &[&'a Tip]) -> Vec<&'a Tip> {
        let mut reached = HashSet::new();
        for tip in tips {
            self.reach(&tip.sha, &mut reached);
        }
        let parents = reached.iter().filter_map(|sha| self.0.get(*sha));
        let inner: HashSet<&str> = parents.flatten().map(String::as_str).collect();
        let mut taken = HashSet::new();
        tips.iter()
            .copied()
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

/// How many stashes a paused rebase or a merge set aside (`--autostash`), in the clone and in
/// each folder cut from it: work in no branch and not in the list of stashes.
fn set_aside(git_dir: &Path) -> Result<usize, String> {
    const KEPT_AT: [&str; 3] = [
        "rebase-merge/autostash",
        "rebase-apply/autostash",
        "MERGE_AUTOSTASH",
    ];
    let mut within = folders_in(&git_dir.join("worktrees"))?;
    within.push(git_dir.to_owned());
    let kept = |at: &PathBuf| {
        let there = |name: &&&str| at.join(name).symlink_metadata().is_ok();
        KEPT_AT.iter().filter(there).count()
    };
    Ok(within.iter().map(kept).sum())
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
