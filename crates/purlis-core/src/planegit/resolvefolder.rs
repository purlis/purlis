// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A save's conflict, settled in a resolve folder off to the side** (#5824 F7, D2).
//!
//! Resolve used to leave a real merge stopped at the plane root, so chats wrote into a stopped
//! tree and a quit left the root mid-merge. Now nothing multi-step ever runs at the root:
//!
//! - [`cut`] makes the **resolve folder**, a linked worktree of the plane at the state folder's
//!   `resolve/` ([`folder`]), on the temporary branch [`BRANCH`]. Its files are the merge of the
//!   plane's commits and the remote's target as `git merge-tree` writes it, what purlis
//!   generates already rebuilt ([`super::bringin::plan`]); each file a person wrote that
//!   conflicts holds git's markers, and the folder's index holds its three sides as unmerged
//!   entries, so `git ls-files -u`, `git checkout --ours` and `--theirs` work there as in any
//!   stopped merge. What purlis holds about it is [`RECORD`], in the plane's git directory.
//! - The person, or a Fix chat started from the window, settles the marked files **in the
//!   folder**. Chats go on writing at the root meanwhile.
//! - [`carry_on`] (*Continue*) checks that no file holds a marker and nothing is unmerged (the
//!   #433 check), stages the settled files from the bytes it checked, commits the merge
//!   (`commit-tree`, signed as the plane's saves are), and moves the root onto it with one
//!   `reset --keep`, which refuses rather than overwrite a file a chat changed, and says which.
//!   Where the root was saved since the folder was cut, those saves are replayed onto the merge
//!   off to the side first ([`super::replay`]). The folder goes.
//! - [`abort`] removes the folder and changes nothing at the root. [`skip`] keeps its meaning:
//!   where what is settled brings nothing the remote lacks, it drops this machine's side and
//!   moves the root onto the remote's.
//!
//! **The folder follows the remote while nobody has edited it** ([`follow`], #10581). When the
//! target moves, a folder still exactly as purlis made it is made again, in place, from the
//! latest commits. One with any edit is kept as it is, and [`newer`] says how many commits it
//! lacks: Continue commits what it holds, and those commits come in after it by a merge
//! ([`super::replay`]), so what was settled is never lost.
//!
//! **A quit at any point leaves the root untouched**: before the record is written there is no
//! resolve, and a folder without one is removed by the next [`cut`]; after it, the folder is
//! found again by the next look ([`resolving`]).
//!
//! The window runs every git command here, under no chat's sandbox, each one the person's press.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::{
    Claim, WRITE, bringin, forget_replayed_push, git, git_dir_of, is_object_name, line_of, ondisk,
    replay, sandbox_would_stop, tail,
};
use crate::repocmd::{Say, Sink};

/// One side of a conflicted path, as git's index holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stage {
    /// 1 the merge base, 2 ours, 3 theirs.
    number: u8,
    mode: String,
    object: String,
}

/// Each conflicted path's sides.
type Sides = BTreeMap<String, Vec<Stage>>;

/// How a press of Resolve, Continue, Skip or Abort ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// This machine's commits and the remote's are one line now. What is left is the push
    /// ([`super::resolve::push_after`]).
    Replayed,
    /// These files conflict, and a resolve folder holds them for the person or a chat.
    Stopped(Vec<String>),
    /// What is settled brings nothing the remote lacks: Skip drops this machine's side, as a
    /// replay drops a commit left empty.
    Empty,
    /// The resolve folder, or a stop an older build left at the root, is gone, and nothing else
    /// changed.
    Aborted,
    /// Nothing was changed, and why, as a sentence for the person.
    Refused(String),
    /// Nothing moved, since the merge changes a file a save holds back: as a sentence for the
    /// person, and the record names the files ([`Resolving::waits_on`]).
    Waits(String),
}

/// The files of a conflict, by who may settle them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conflicts {
    /// Files git marked the conflict in, still unsettled: a person's or a chat's to edit.
    pub marked: Vec<String>,
    /// Files git could not mark the conflict in, still unsettled: a binary file, a file one
    /// side deleted, a link or a submodule. The person settles each in a terminal, by choosing
    /// a side and staging it.
    pub by_hand: Vec<String>,
    /// The settings file, where both sides changed keys each their own way (#5852): the person
    /// chooses each key's value in the window, and no marker is ever written into it.
    pub keyed: Vec<String>,
}

/// Whether `text` has a line that starts with one of git's conflict markers: the opener, the
/// closer, or the common ancestor's (`diff3`, `zdiff3`). The separator alone is not one, since
/// a Markdown heading is underlined the same way.
pub fn markers_in(text: &[u8]) -> bool {
    text.split(|b| *b == b'\n').any(|line| {
        line.starts_with(b"<<<<<<<") || line.starts_with(b">>>>>>>") || line.starts_with(b"|||||||")
    })
}

/// The file in the plane's git directory that holds what the window knows of an open resolve.
pub const RECORD: &str = "purlis-resolve.json";

/// The temporary branch the resolve folder is on.
pub const BRANCH: &str = "purlis-resolve";

/// The folder's name in the state folder.
const FOLDER: &str = "resolve";

/// The most of a file read for conflict markers.
const MOST_READ: u64 = 16 * 1024 * 1024;

/// What a press says while a save or a fetch holds the project.
pub(super) const BUSY: &str =
    "A save of this project is running. Wait for it to finish, then try again.";

/// What a press says where no resolve is open.
const NONE_OPEN: &str =
    "No resolve is open in this project, so there is nothing to carry on. Press Resolve again.";

/// **Where the resolve folder of the plane at `root` is**: `resolve/` in its state folder, never
/// under `$PURLIS_HOME`, since it is a checkout of this plane.
pub fn folder(root: &Path) -> PathBuf {
    crate::names::state(root).join(FOLDER)
}

/// What the window holds about an open resolve ([`RECORD`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolving {
    /// The branch the plane saves into.
    pub target: String,
    /// The plane's HEAD when Resolve was pressed.
    pub ours: String,
    /// The remote's target, merged in. Where a save made here meanwhile changed what was settled,
    /// the settled merge, which holds it ([`settled_against_newer`]).
    pub theirs: String,
    /// The tree the folder was cut with, markers included.
    pub tree: String,
    /// Every path left in conflict, sorted.
    pub conflicted: Vec<String>,
    /// Of those, the ones git could not mark.
    pub by_hand: Vec<String>,
    /// The settings file's keys both sides changed, each its own way (#5852): the person's to
    /// choose in the window. Empty where none.
    #[serde(default)]
    pub keys: Vec<ResolvingKey>,
    /// When it was first cut, in seconds since the epoch: a folder made again is open since then.
    pub at: u64,
    /// When [`follow`] last made it again from newer commits, in seconds since the epoch.
    #[serde(default)]
    pub remade: Option<u64>,
    /// Each file in conflict as purlis left it in the folder, by its SHA-256: what says nobody
    /// has edited it. A file missing here counts as edited.
    #[serde(default)]
    pub made: BTreeMap<String, String>,
    /// The files a save holds back that stopped the last Continue, since the merge changes them
    /// too. The standing says which are still held.
    #[serde(default)]
    pub waits_on: Vec<String>,
    /// The lasting ids of the chats started to settle it that are still open ([`given_to`]).
    #[serde(default)]
    pub chats: Vec<String>,
    /// Whether [`Resolving::theirs`] is what the person settled, and [`Resolving::ours`] a save
    /// made here since ([`settled_against_newer`]): Skip would drop that save, so it is refused.
    #[serde(default)]
    pub settled: bool,
}

/// A settings key both sides changed, each its own way, with both values as TOML writes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvingKey {
    /// The settings file it is in.
    pub file: String,
    /// The key's dotted path.
    pub key: String,
    /// This machine's value; `None` where it removed the key.
    pub ours: Option<String>,
    /// The remote's value; `None` where it removed the key.
    pub theirs: Option<String>,
}

/// **The person's choice for one settings key in conflict** (#5852): the remote's value, or this
/// machine's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub file: String,
    pub key: String,
    pub side: Side,
}

/// Which side of a conflict a choice keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// This machine's.
    Ours,
    /// The remote's.
    Theirs,
}

impl Resolving {
    /// Whether every value is in the shape this module writes: each ends up in git's argv.
    fn holds(&self) -> bool {
        let path_ok = |path: &String| {
            !path.is_empty()
                && !path.starts_with('/')
                && !path.split('/').any(|part| part.is_empty() || part == "..")
        };
        crate::planesave::branch_ok(&self.target)
            && [&self.ours, &self.theirs, &self.tree]
                .iter()
                .all(|id| is_object_name(id))
            && self.conflicted.iter().all(path_ok)
            && self
                .by_hand
                .iter()
                .all(|path| self.conflicted.contains(path))
            && self
                .keys
                .iter()
                .all(|key| self.conflicted.contains(&key.file))
    }

    /// Whether `path` is a settings file whose keys the person chooses.
    fn keyed(&self, path: &str) -> bool {
        self.keys.iter().any(|key| key.file == path)
    }
}

/// **The resolve open in the plane at `root`**, or `None`: its record, while the folder is there.
pub fn resolving(root: &Path) -> Option<Resolving> {
    match open(root) {
        Open::Resolving(resolving) => Some(*resolving),
        Open::None | Open::NotOurs(_) => None,
    }
}

/// [`resolving`], or what a press says where there is none.
fn resolving_or_why(root: &Path) -> Result<Resolving, String> {
    resolving(root).ok_or_else(|| NONE_OPEN.to_owned())
}

/// What the plane at `root` has of a resolve.
enum Open {
    /// No resolve, or a record with no folder.
    None,
    /// A resolve, its folder the one cut for it.
    Resolving(Box<Resolving>),
    /// A record and a folder whose gitfile is not the one cut for it, and why: nothing runs git
    /// in it.
    NotOurs(String),
}

/// The resolve open at `root`, checked: its record, and its folder's gitfile the one cut for it.
fn open(root: &Path) -> Open {
    let Some(resolving) = std::fs::read_to_string(git_dir_of(root).join(RECORD))
        .ok()
        .and_then(|text| serde_json::from_str::<Resolving>(&text).ok())
        .filter(Resolving::holds)
    else {
        return Open::None;
    };
    if std::fs::symlink_metadata(folder(root).join(".git")).is_err() {
        return Open::None;
    }
    match folder_is_ours(root) {
        Ok(()) => Open::Resolving(Box::new(resolving)),
        Err(why) => Open::NotOurs(why),
    }
}

/// What a press says of a resolve folder whose gitfile is not the one cut for it.
const NOT_OURS: &str = "The resolve folder's link to this project's git is not the one purlis \
     made, so purlis runs nothing in it. Abort removes the folder, and nothing here changes.";

/// **Whether the resolve folder is the one cut for this plane**, or why not: its `.git` is a
/// plain file naming this plane's own `worktrees/<entry>` in its common git directory, and that
/// entry's `gitdir` names the folder's `.git` back. Asked before git runs in the folder, which a
/// chat can write: git follows that file to whatever it names.
fn folder_is_ours(root: &Path) -> Result<(), String> {
    use std::io::Read;
    let not_ours = || NOT_OURS.to_owned();
    let gitfile = folder(root).join(".git");
    if !std::fs::symlink_metadata(&gitfile).is_ok_and(|meta| meta.is_file()) {
        return Err(not_ours());
    }
    let mut text = String::new();
    std::fs::File::open(&gitfile)
        .and_then(|file| file.take(4096).read_to_string(&mut text))
        .map_err(|_| not_ours())?;
    let named = text
        .trim_end_matches(['\n', '\r'])
        .strip_prefix("gitdir: ")
        .ok_or_else(not_ours)?;
    let named = folder(root).join(named);
    let real = |path: &Path| std::fs::canonicalize(path).map_err(|_| not_ours());
    let entry = real(&named)?;
    let common = line_of(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok_or_else(not_ours)?;
    let worktrees = real(&Path::new(&common).join("worktrees"))?;
    if entry.parent() != Some(worktrees.as_path()) || !entry.is_dir() {
        return Err(not_ours());
    }
    let mut back = String::new();
    std::fs::File::open(entry.join("gitdir"))
        .and_then(|file| file.take(4096).read_to_string(&mut back))
        .map_err(|_| not_ours())?;
    let back = Path::new(back.trim_end_matches(['\n', '\r']));
    if real(back)? != real(&gitfile)? {
        return Err(not_ours());
    }
    Ok(())
}

/// **How many commits the remote's target has that the open resolve does not hold**: 0 where it is
/// up to date, and where none is open.
pub fn newer(root: &Path) -> u32 {
    resolving(root).map_or(0, |resolving| lacks(root, &resolving))
}

/// [`newer`], of a resolve already read.
fn lacks(root: &Path, resolving: &Resolving) -> u32 {
    let range = format!(
        "{}..refs/remotes/origin/{}",
        resolving.theirs, resolving.target
    );
    super::count(root, &range).unwrap_or(0)
}

/// **Follow the remote** once its target was fetched, under the caller's [`Claim`]: a resolve
/// folder nobody has edited is made again from the latest commits, in place, so a terminal open
/// there stays in it. Where those commits leave nothing to settle, the folder goes, and the next
/// save brings them in. One with an edit is kept as it is ([`newer`]), and so is one that holds
/// what was settled in the folder before it, and one a chat was started to settle, for as long as
/// that chat is open: it may have read the files and written none yet.
pub(super) fn follow(root: &Path) {
    let Some(held) = resolving(root) else {
        return;
    };
    if !held.chats.is_empty()
        || lacks(root, &held) == 0
        || holds_a_settled_merge(root, &held)
        || !untouched(root, &held)
    {
        return;
    }
    let Ok(merge) = Merge::of(root, &held.target) else {
        return;
    };
    #[cfg(test)]
    super::tests::once_the_followed_merge_is_known(root);
    // Asked again as late as it can be: working the merge out takes a while, and somebody may
    // have begun meanwhile. Both ways on from here write over the folder or remove it.
    if !untouched(root, &held) {
        return;
    }
    // The newer commits leave nothing a person has to settle.
    if merge.plan.person.is_empty() {
        clear(root);
        forget_replayed_push(root);
        super::touch(root);
        return;
    }
    let moved = succeeded(git::run(
        root,
        &["update-ref", &format!("refs/heads/{BRANCH}"), &merge.ours],
        WRITE,
    ));
    let remade = Some(super::now() as u64);
    if moved
        .and_then(|()| filled(root, &held.target, &merge, held.at, remade))
        .is_err()
    {
        // Half made, and it held nobody's work: Resolve is offered again.
        clear(root);
    }
    super::touch(root);
}

/// **A chat was started to settle the open resolve**, by its lasting id: from now until
/// [`let_go_by`], [`follow`] leaves the folder as that chat reads it. Under the caller's [`Claim`],
/// taken before the chat starts, so the folder is never made again between the two.
pub fn given_to(_claim: &Claim, root: &Path, chat: &str) -> Result<(), String> {
    let mut held = resolving_or_why(root)?;
    if held.chats.iter().any(|one| one == chat) {
        return Ok(());
    }
    held.chats.push(chat.to_owned());
    write_record(root, &held)
}

/// The chat of the lasting id `chat` closed: where it was started to settle the open resolve, the
/// next fetch may make the folder again. Waits up to `bound` for a save that is running. Answers
/// false where one ran longer, so the chat is still noted and the caller asks again.
#[must_use]
pub fn let_go_by(root: &Path, chat: &str, bound: Duration) -> bool {
    let given = |held: &Resolving| held.chats.iter().any(|one| one == chat);
    if !resolving(root).is_some_and(|held| given(&held)) {
        return true;
    }
    let Some(_claim) = Claim::within(root, bound) else {
        return false;
    };
    // Read again under the claim: a Continue may have made another folder since.
    if let Some(mut held) = resolving(root).filter(given) {
        held.chats.retain(|one| one != chat);
        let _ = write_record(root, &held);
    }
    true
}

/// Whether the side merged in is one settled here and not the remote's own: making the folder
/// again from the remote would lose what was settled. Whatever git cannot count is one.
fn holds_a_settled_merge(root: &Path, resolving: &Resolving) -> bool {
    let range = format!(
        "refs/remotes/origin/{}..{}",
        resolving.target, resolving.theirs
    );
    super::count(root, &range) != Some(0)
}

/// **Whether the open resolve's folder has been edited** since purlis made it: false where none
/// is open. It runs git in the folder.
pub fn edited(root: &Path) -> bool {
    resolving(root).is_some_and(|held| changed(root, &held) == Some(true))
}

/// Each open resolve's [`edited`], for a reader that must not wait on git.
static EDITED: std::sync::LazyLock<crate::standings::Shared<bool>> =
    std::sync::LazyLock::new(|| crate::standings::Shared::new(crate::standings::SETTLE));

/// [`edited`], **answered at once** after the first time, as [`super::kept_standing`] is: while
/// the kept answer is old it is answered and the folder is read again behind it, and whoever is
/// told that the project's standing moved is told when that read differs.
pub fn kept_edited(root: &Path) -> bool {
    EDITED.tell(root, super::told_when_standing_moves(root));
    let at = root.to_path_buf();
    EDITED.kept(root, move || edited(&at))
}

/// **Whether the resolve folder is exactly as purlis made it**: on the commit it was cut from,
/// every file in conflict still unmerged and holding what purlis wrote, nothing else changed or
/// staged, and no file added. Whatever git cannot answer counts against it, so that a folder is
/// never cleared on a guess.
fn untouched(root: &Path, resolving: &Resolving) -> bool {
    changed(root, resolving) == Some(false)
}

/// Whether the folder differs from what purlis made ([`untouched`]). `None` where git could not
/// say, which is not an edit anyone made.
fn changed(root: &Path, resolving: &Resolving) -> Option<bool> {
    let folder = folder(root);
    if line_of(&folder, &["rev-parse", "HEAD"])? != resolving.ours {
        return Some(true);
    }
    let status = git::run(
        &folder,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignored",
        ],
        WRITE,
    );
    let status = status.ok().filter(git::Run::ok)?;
    let mut unmerged = BTreeSet::new();
    for entry in status.out.split('\0').filter(|entry| !entry.is_empty()) {
        let (code, path) = (entry.get(..2)?, entry.get(3..)?);
        match code {
            "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU" => {
                unmerged.insert(path);
            }
            // Staged by the cut, and the file on disk is what is staged.
            _ if code.ends_with(' ') => {}
            _ => return Some(true),
        }
    }
    if unmerged.len() != resolving.conflicted.len()
        || !resolving
            .conflicted
            .iter()
            .all(|path| unmerged.contains(path.as_str()))
    {
        return Some(true);
    }
    let staged = git::run(
        &folder,
        &[
            "diff-index",
            "--cached",
            "--no-renames",
            "--name-only",
            "-z",
            &resolving.tree,
            "--",
        ],
        git::READ,
    );
    let staged = staged.ok().filter(git::Run::ok)?;
    let as_made = staged
        .out
        .split('\0')
        .filter(|path| !path.is_empty())
        .all(|path| unmerged.contains(path))
        && resolving.conflicted.iter().all(|path| {
            resolving
                .made
                .get(path)
                .is_some_and(|made| on_disk(&folder, path).as_ref() == Some(made))
        });
    Some(!as_made)
}

/// The SHA-256 of the plain file at `path` in the folder; `None` where there is none to read.
fn on_disk(folder: &Path, path: &str) -> Option<String> {
    use sha2::Digest as _;
    let (_, _, bytes) = read_plain(folder, path).ok()?;
    Some(crate::extension::hex(&sha2::Sha256::digest(&bytes)))
}

/// The files of the open resolve, by who may settle them, as they stand in the folder now.
pub fn conflicts(root: &Path) -> Option<Conflicts> {
    match open(root) {
        Open::Resolving(resolving) => Some(sorted(&folder(root), &resolving)),
        // Still open, so the window offers Abort; nothing is read from the folder.
        Open::NotOurs(_) => Some(Conflicts::default()),
        Open::None => None,
    }
}

/// The merge a resolve folder holds, worked out and nothing written yet.
struct Merge {
    ours: String,
    theirs: String,
    plan: bringin::Plan,
}

impl Merge {
    /// HEAD and the remote-tracking `target`.
    fn of(root: &Path, target: &str) -> Result<Merge, String> {
        let theirs = commit_at(root, &format!("refs/remotes/origin/{target}"))
            .ok_or_else(|| format!("{target} has not been fetched"))?;
        Merge::with(root, theirs)
    }

    /// HEAD and the commit `theirs`.
    fn with(root: &Path, theirs: String) -> Result<Merge, String> {
        let ours = commit_at(root, "HEAD").ok_or("the project has no commit")?;
        let plan = bringin::plan_between(root, &ours, &theirs, None, bringin::Remote::Theirs)?;
        Ok(Merge { ours, theirs, plan })
    }
}

/// The commit `rev` names.
fn commit_at(root: &Path, rev: &str) -> Option<String> {
    line_of(
        root,
        &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")],
    )
    .filter(|id| is_object_name(id))
}

/// **Cut the resolve folder** for a merge of HEAD and the remote-tracking `target` whose files a
/// person wrote conflict. Answers the files in conflict. On any failure nothing is left: no
/// folder, branch or record. The root is never touched.
pub(super) fn cut(root: &Path, target: &str) -> Result<Vec<String>, String> {
    clear(root);
    let merge = Merge::of(root, target)?;
    if merge.plan.person.is_empty() {
        return Err("nothing a person wrote is in conflict".into());
    }
    let folder = folder(root);
    let made = (|| {
        std::fs::create_dir_all(folder.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
        let folder_arg = folder.to_string_lossy();
        succeeded(git::run_untimed(
            root,
            &[
                "worktree",
                "add",
                "-q",
                "--no-checkout",
                "-B",
                BRANCH,
                &folder_arg,
                &merge.ours,
            ],
        ))?;
        filled(root, target, &merge, super::now() as u64, None)
    })();
    match made {
        Ok(()) => Ok(merge.plan.person),
        Err(why) => {
            clear(root);
            Err(why)
        }
    }
}

/// The folder's files, its index and the record written for `merge`, whatever they held. The
/// folder is there, its branch on the merge's own side.
fn filled(
    root: &Path,
    target: &str,
    merge: &Merge,
    at: u64,
    remade: Option<u64>,
) -> Result<(), String> {
    let Merge { ours, theirs, plan } = merge;
    let folder = folder(root);
    let tree = bringin::tree_of(root, plan)?;
    let stages = unmerged_sides(root, ours, theirs)?;
    // Untimed: it checks out a tree.
    succeeded(git::run_untimed(
        &folder,
        &["read-tree", "--reset", "-u", &tree],
    ))?;
    // What a person wrote, with purlis's part already settled and markers around theirs.
    for (path, text) in &plan.marked {
        written_in(&folder, path, text)?;
    }
    // A settings file whose keys conflict is written as the structured merge leaves it,
    // this machine's value standing in for each such key: no marker, ever (#5852).
    let mut keys = Vec::new();
    for file in plan.keys.keys() {
        let around = settings_around(root, ours, theirs, file)?;
        written_in(&folder, file, &around.text)?;
        keys.extend(around.keys.into_iter().map(|key| ResolvingKey {
            file: file.clone(),
            key: key.key,
            ours: key.ours,
            theirs: key.theirs,
        }));
    }
    let mut info = String::new();
    let zero = "0".repeat(ours.len());
    for path in &plan.person {
        let Some(sides) = stages.get(path) else {
            continue;
        };
        info.push_str(&format!("0 {zero}\t{path}\0"));
        for Stage {
            number,
            mode,
            object,
        } in sides
        {
            info.push_str(&format!("{mode} {object} {number}\t{path}\0"));
        }
    }
    let indexed = git::run_with_input(
        &folder,
        &["update-index", "-z", "--index-info"],
        info.into_bytes(),
        WRITE,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if indexed.code != Some(0) {
        return Err(String::from_utf8_lossy(&indexed.err).trim().to_owned());
    }
    // A file git could not mark, or one its attributes merged with no marker in it (a
    // `-merge` or `binary` rule leaves one side's copy), is settled by hand.
    let by_hand: Vec<String> = plan
        .person
        .iter()
        .filter(|path| {
            !plan.keys.contains_key(*path)
                && (stages
                    .get(*path)
                    .is_none_or(|sides| marks_nothing(&folder, path, sides))
                    || !std::fs::read(folder.join(path)).is_ok_and(|bytes| markers_in(&bytes)))
        })
        .cloned()
        .collect();
    let made = plan
        .person
        .iter()
        .filter_map(|path| Some((path.clone(), on_disk(&folder, path)?)))
        .collect();
    write_record(
        root,
        &Resolving {
            target: target.to_owned(),
            ours: ours.clone(),
            theirs: theirs.clone(),
            tree,
            conflicted: plan.person.clone(),
            by_hand,
            keys,
            at,
            remade,
            made,
            waits_on: Vec::new(),
            chats: Vec::new(),
            settled: false,
        },
    )
}

/// **Resolve**: fetch the target and bring it in, as far as it goes by itself, and where what a
/// person wrote conflicts, cut the resolve folder for it. For the person's own press in the
/// window, and nothing else. A resolve already open is found again, not cut afresh.
pub fn start(root: &Path, say: Sink) -> Settled {
    let branch = match target_of(root) {
        Ok(branch) => branch,
        Err(refused) => return refused,
    };
    if let Some(resolving) = resolving(root) {
        return Settled::Stopped(resolving.conflicted);
    }
    say(Say::Info(
        format!("Fetching `{branch}` from the remote …").into(),
    ));
    {
        let Some(_claim) = Claim::of(root) else {
            return Settled::Refused(BUSY.into());
        };
        if let Err(why) = super::fetch_branch(root, &branch) {
            return Settled::Refused(format!(
                "Nothing was started: the remote could not be fetched: {}.",
                why.trim_end_matches('.')
            ));
        }
    }
    start_fetched(root, say)
}

/// [`start`], once the target is fetched into its remote-tracking branch.
pub(super) fn start_fetched(root: &Path, say: Sink) -> Settled {
    let Some(_claim) = Claim::of(root) else {
        return Settled::Refused(BUSY.into());
    };
    let branch = match target_of(root) {
        Ok(branch) => branch,
        Err(refused) => return refused,
    };
    if let Some(resolving) = resolving(root) {
        return Settled::Stopped(resolving.conflicted);
    }
    let theirs = format!("refs/remotes/origin/{branch}");
    if super::count(root, &format!("HEAD..{theirs}")) == Some(0) {
        forget_replayed_push(root);
        return Settled::Replayed;
    }
    let plane = crate::planesave::Settings::read(root).plane;
    let requests = matches!(
        plane.mode.value,
        Some(crate::planesave::Mode::Pr | crate::planesave::Mode::PrMerge)
    );
    if requests {
        say(Say::Info(format!("Merging `{branch}` in …").into()));
        // The person asked for it: brought in whenever it moved, needed or not.
        match bringin::bring_in(root, &branch, plane.sign.value, bringin::When::Moved) {
            bringin::BroughtIn::Nothing | bringin::BroughtIn::Moved(_) => {
                forget_replayed_push(root);
                return Settled::Replayed;
            }
            bringin::BroughtIn::Waiting(why) => {
                return Settled::Refused(format!("Nothing was started: {why}."));
            }
            bringin::BroughtIn::Failed(why) => {
                return Settled::Refused(format!(
                    "Nothing was started: git could not merge them: {}.",
                    crate::personas::one_line(&why)
                ));
            }
            bringin::BroughtIn::Conflict(_) => {}
        }
    } else {
        say(Say::Info("Replaying this project's own commits …".into()));
        match replay::replay(root, "HEAD", &theirs, plane.sign.value, WRITE) {
            Ok(tip) => {
                return match move_root(root, &tip, When::Starting) {
                    Ok(()) => {
                        forget_replayed_push(root);
                        super::touch(root);
                        Settled::Replayed
                    }
                    Err(stopped) => Settled::Refused(stopped.said),
                };
            }
            // What a person wrote conflicts: the folder is cut for it, below.
            Err(replay::Unreplayed::Conflict(_)) => {}
            Err(stopped) => return Settled::Refused(said_unreplayed(stopped, When::Starting)),
        }
    }
    say(Say::Info(
        "Cutting a resolve folder for the conflict …".into(),
    ));
    match cut(root, &branch) {
        Ok(files) => {
            super::touch(root);
            Settled::Stopped(files)
        }
        Err(why) => Settled::Refused(format!(
            "Nothing was started: the resolve folder could not be made: {}.",
            crate::personas::one_line(&why)
        )),
    }
}

/// The branch the plane saves into, which it must be on, or the refusal.
fn target_of(root: &Path) -> Result<String, Settled> {
    if let Err(why) = super::git_files_refused(root) {
        return Err(Settled::Refused(format!("Nothing was started: {why}.")));
    }
    if let Some(stopped) = crate::gitstate::stopped(root) {
        return Err(Settled::Refused(format!(
            "Nothing was started: {}. Continue or Abort it first.",
            stopped.why()
        )));
    }
    let here = line_of(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    if here.is_empty() || here == "HEAD" {
        return Err(Settled::Refused(
            "Nothing was started: the project is on no branch.".into(),
        ));
    }
    let plane = crate::planesave::Settings::read(root).plane;
    let branch = plane.branch.value.clone().unwrap_or_else(|| here.clone());
    if here != branch {
        return Err(Settled::Refused(format!(
            "Nothing was started: the project is on `{here}`, and it saves into `{branch}`."
        )));
    }
    Ok(branch)
}

/// **Continue**: commit what is settled in the folder and move the root onto it.
///
/// `shown` are the files the window showed the person; each must be one in conflict. Refused,
/// with nothing moved, while a file git could not mark is unsettled, a marked file still holds a
/// marker or is not a plain file, anything unmerged is left, or anything outside the files in
/// conflict differs from how the folder was cut.
pub fn carry_on(root: &Path, shown: &[String], keys: &[Chosen], say: Sink) -> Settled {
    let Some(_claim) = Claim::of(root) else {
        return Settled::Refused(BUSY.into());
    };
    if let Err(why) = super::git_files_refused(root) {
        return Settled::Refused(format!("Nothing was carried on: {why}."));
    }
    let resolving = match open(root) {
        Open::Resolving(resolving) => *resolving,
        Open::NotOurs(why) => return Settled::Refused(why),
        Open::None => return Settled::Refused(NONE_OPEN.into()),
    };
    let folder = folder(root);
    let outside: Vec<&String> = shown
        .iter()
        .filter(|path| !resolving.conflicted.contains(*path))
        .collect();
    if !outside.is_empty() {
        return Settled::Refused(format!(
            "purlis stages only the files in conflict, and {} {} not one. Nothing was staged.",
            join(&outside),
            if outside.len() == 1 { "is" } else { "are" },
        ));
    }
    let tree = match settled_tree(root, &folder, &resolving, keys, say) {
        Ok(tree) => tree,
        Err(refused) => return refused,
    };
    // Settled as the remote has it: nothing of this machine's is left, and Skip is the way on.
    // Where the side merged in is what was settled here, the save since is not dropped: it is
    // committed as a merge, whatever values were kept.
    if !resolving.settled
        && line_of(
            root,
            &["rev-parse", &format!("{}^{{tree}}", resolving.theirs)],
        )
        .as_deref()
            == Some(tree.as_str())
    {
        return Settled::Empty;
    }
    say(Say::Info("Committing the merge …".into()));
    let plane = crate::planesave::Settings::read(root).plane;
    let merge = match bringin::commit_tree(
        root,
        &tree,
        &[&resolving.ours, &resolving.theirs],
        &subject_of(&resolving.target),
        plane.sign.value,
    ) {
        Ok(merge) => merge,
        Err(why) => {
            return Settled::Refused(format!(
                "The merge could not be committed: {}. Nothing moved; the resolve folder is kept.",
                crate::personas::one_line(&why)
            ));
        }
    };
    match moved_onto(root, &resolving, &merge, plane.sign.value) {
        Ok(()) => landed(root),
        Err(stopped) if stopped.overlaps => {
            settled_against_newer(root, resolving, merge, plane.sign.value)
        }
        Err(stopped) => refused_move(root, resolving, stopped),
    }
}

/// What the merge that ends a resolve says.
fn subject_of(target: &str) -> String {
    format!("Bring {target} into this machine's saves")
}

/// The root is on the settled merge: the folder and its record go, and the push is what is left.
fn landed(root: &Path) -> Settled {
    clear(root);
    forget_replayed_push(root);
    super::touch(root);
    Settled::Replayed
}

/// **Continue, where a save made here since Resolve began changes the lines just settled**: the
/// settled merge is kept as a commit, and merged with that save. The folder is made again for
/// what conflicts between the two, so nothing settled is asked for twice. The root moves only
/// where nothing does.
fn settled_against_newer(
    root: &Path,
    resolving: Resolving,
    settled: String,
    sign: bool,
) -> Settled {
    let merge = match Merge::with(root, settled) {
        Ok(merge) => merge,
        Err(why) => {
            return Settled::Refused(format!(
                "What you settled could not be merged with this machine's newer saves: {}. \
                 Nothing moved; the resolve folder is kept.",
                crate::personas::one_line(&why)
            ));
        }
    };
    if merge.plan.person.is_empty() {
        let whole = bringin::tree_of(root, &merge.plan).and_then(|tree| {
            bringin::commit_tree(
                root,
                &tree,
                &[&merge.ours, &merge.theirs],
                &subject_of(&resolving.target),
                sign,
            )
        });
        return match whole {
            Ok(whole) => match move_root(root, &whole, When::Moving) {
                Ok(()) => landed(root),
                Err(stopped) => refused_move(root, resolving, stopped),
            },
            Err(why) => Settled::Refused(format!(
                "The merge could not be committed: {}. Nothing moved; the resolve folder is kept.",
                crate::personas::one_line(&why)
            )),
        };
    }
    let made = succeeded(git::run(
        root,
        &["update-ref", &format!("refs/heads/{BRANCH}"), &merge.ours],
        WRITE,
    ))
    .and_then(|()| filled(root, &resolving.target, &merge, resolving.at, None))
    .and_then(|()| {
        // The chat that settles it may go on in the folder.
        let mut made = resolving_or_why(root)?;
        made.chats.clone_from(&resolving.chats);
        made.settled = true;
        write_record(root, &made)
    });
    if let Err(why) = made {
        // Half made, so it goes; what was settled is a commit, and is named.
        clear(root);
        super::touch(root);
        return Settled::Refused(format!(
            "The resolve folder could not be made again: {}. Nothing moved. What you settled is \
             kept as commit {}.",
            crate::personas::one_line(&why),
            merge.theirs
        ));
    }
    super::touch(root);
    Settled::Stopped(merge.plan.person)
}

/// **Skip**: where what is settled brings nothing the remote lacks, drop this machine's side and
/// move the root onto the remote's, as a rebase drops a commit left empty.
pub fn skip(root: &Path) -> Settled {
    let Some(_claim) = Claim::of(root) else {
        return Settled::Refused(BUSY.into());
    };
    let resolving = match open(root) {
        Open::Resolving(resolving) => *resolving,
        Open::NotOurs(why) => return Settled::Refused(why),
        Open::None => return Settled::Refused(NONE_OPEN.into()),
    };
    if resolving.settled {
        return Settled::Refused(
            "Skip would drop the save made here since you settled the conflict. Continue keeps \
             both, or Abort."
                .into(),
        );
    }
    let folder = folder(root);
    // Skip keeps this machine's value for no key: each stands as the remote's.
    let keys: Vec<Chosen> = resolving
        .keys
        .iter()
        .map(|key| Chosen {
            file: key.file.clone(),
            key: key.key.clone(),
            side: Side::Theirs,
        })
        .collect();
    let tree = match settled_tree(root, &folder, &resolving, &keys, &mut |_| {}) {
        Ok(tree) => tree,
        Err(refused) => return refused,
    };
    let theirs_tree = line_of(
        root,
        &["rev-parse", &format!("{}^{{tree}}", resolving.theirs)],
    );
    if theirs_tree.as_deref() != Some(tree.as_str()) {
        return Settled::Refused(
            "Skip drops only a side that has nothing left to bring, and what is settled still \
             changes files. Continue it, or Abort."
                .into(),
        );
    }
    let plane = crate::planesave::Settings::read(root).plane;
    match moved_onto(root, &resolving, &resolving.theirs, plane.sign.value) {
        Ok(()) => {
            clear(root);
            forget_replayed_push(root);
            super::touch(root);
            Settled::Replayed
        }
        Err(stopped) => refused_move(root, resolving, stopped),
    }
}

/// **Abort**: remove the resolve folder. Nothing at the root changes.
pub fn abort(root: &Path) -> Settled {
    let Some(_claim) = Claim::of(root) else {
        return Settled::Refused(BUSY.into());
    };
    if resolving(root).is_none() && !folder(root).exists() {
        return Settled::Refused(
            "No resolve is open in this project, so there is nothing to abort.".into(),
        );
    }
    clear(root);
    super::touch(root);
    Settled::Aborted
}

/// The two sides of the open resolve, by their commit subjects: the remote's, then this
/// machine's.
pub fn sides(root: &Path) -> Option<(String, String)> {
    let resolving = resolving(root)?;
    let subject = |id: &str| {
        git::run(root, &["log", "-1", "--format=%s", id, "--"], git::READ)
            .ok()
            .filter(git::Run::ok)
            .map(|run| run.line().trim().to_string())
    };
    Some((subject(&resolving.theirs)?, subject(&resolving.ours)?))
}

/// The tree the folder comes to once every file in conflict is settled and staged, or the
/// refusal that leaves everything as it was.
fn settled_tree(
    root: &Path,
    folder: &Path,
    resolving: &Resolving,
    chosen: &[Chosen],
    say: Sink,
) -> Result<String, Settled> {
    let left = sorted(folder, resolving);
    if !left.by_hand.is_empty() {
        return Err(Settled::Refused(said_by_hand(folder, &left.by_hand)));
    }
    // Every key in conflict is chosen before anything is staged.
    let unchosen: Vec<String> = resolving
        .keys
        .iter()
        .filter(|key| left.keyed.contains(&key.file))
        .filter(|key| {
            !chosen
                .iter()
                .any(|c| c.file == key.file && c.key == key.key)
        })
        .map(|key| format!("`{}` in `{}`", key.key, key.file))
        .collect();
    if !unchosen.is_empty() {
        return Err(Settled::Refused(format!(
            "Choose this machine's value or the remote's for {}, then Continue.",
            unchosen.join(", ")
        )));
    }
    // Settled already, and staged: by the person in a terminal there.
    for path in &resolving.conflicted {
        if left.marked.contains(path) || resolving.keyed(path) {
            continue;
        }
        // Settled as removed, or not read: the tree that is committed is asked below.
        let Some(text) = staged_text(folder, path) else {
            continue;
        };
        // One git could not mark holds none of its markers.
        if !resolving.by_hand.contains(path) && markers_in(&text) {
            return Err(Settled::Refused(said_markers(path, "is staged with")));
        }
        holds_no_secret(root, resolving, path, &text, false, say)?;
    }
    // Only the files in conflict change: everything else is as the folder was cut.
    let changed = ondisk::listed(
        folder,
        &[
            "diff-index",
            "--cached",
            "--no-renames",
            "--name-only",
            "-z",
            &resolving.tree,
            "--",
        ],
    )
    .map_err(|why| {
        Settled::Refused(format!(
            "Nothing was carried on: git could not list what changed in the resolve folder: {}.",
            crate::personas::one_line(&why)
        ))
    })?;
    let elsewhere: Vec<&String> = changed
        .iter()
        .filter(|path| !resolving.conflicted.contains(*path))
        .collect();
    if !elsewhere.is_empty() {
        return Err(Settled::Refused(format!(
            "{} {} not as the resolve folder was cut, and purlis carries on only the files in \
             conflict. Put {} back, or Abort and Resolve again.",
            join(&elsewhere),
            if elsewhere.len() == 1 { "is" } else { "are" },
            if elsewhere.len() == 1 { "it" } else { "them" },
        )));
    }
    let mut rows = Vec::new();
    for path in &left.marked {
        let (file, runs, bytes) = read_plain(folder, path).map_err(Settled::Refused)?;
        if markers_in(&bytes) {
            return Err(Settled::Refused(said_markers(path, "still has")));
        }
        holds_no_secret(root, resolving, path, &bytes, false, say)?;
        rows.push(ondisk::Row {
            path: path.clone(),
            from: ondisk::Source::File {
                file,
                runs,
                checked: Some(bytes),
            },
        });
    }
    let named: Vec<String> = left.marked.clone();
    if !named.is_empty() {
        staged_checked(folder, rows, &named)?;
    }
    // Each settings file in conflict, written from the three sides and the person's choices,
    // never from what is on disk in the folder, which a chat can write (#5852).
    for file in &left.keyed {
        let theirs_for: Vec<String> = chosen
            .iter()
            .filter(|c| &c.file == file && c.side == Side::Theirs)
            .map(|c| c.key.clone())
            .collect();
        let text = settings_chosen(root, &resolving.ours, &resolving.theirs, file, &theirs_for)
            .map_err(|why| Settled::Refused(format!("`{file}` could not be settled: {why}.")))?;
        holds_no_secret(root, resolving, file, text.as_bytes(), false, say)?;
        staged_as(folder, file, &text).map_err(|why| {
            Settled::Refused(format!(
                "`{file}` could not be staged: {}",
                crate::personas::one_line(&why)
            ))
        })?;
    }
    // Nothing is left unmerged (#433), whatever the window last drew.
    let unmerged = unmerged(folder);
    if !unmerged.is_empty() {
        let named: Vec<&String> = unmerged.keys().collect();
        return Err(Settled::Refused(format!(
            "{} {} still unmerged in the resolve folder. Settle {}, then Continue.",
            join(&named),
            if named.len() == 1 { "is" } else { "are" },
            if named.len() == 1 { "it" } else { "them" },
        )));
    }
    let tree = written_tree(folder)?;
    // The memory indexes, written again from the tree the person settled (#5824 F4), so no line
    // names a memory they deleted, and one they kept is listed.
    let indexes = bringin::indexes_settled_between(root, &tree, &resolving.ours, &resolving.theirs)
        .map_err(|why| {
            Settled::Refused(format!(
                "Nothing was carried on: purlis could not write a memory index: {}.",
                crate::personas::one_line(&why)
            ))
        })?;
    if indexes.is_empty() {
        return in_the_tree(root, folder, resolving, tree, &indexes);
    }
    for (index, text) in &indexes {
        staged_as(folder, index, text).map_err(|why| {
            Settled::Refused(format!(
                "Nothing was carried on: purlis could not write {index}: {}.",
                crate::personas::one_line(&why)
            ))
        })?;
    }
    let tree = written_tree(folder)?;
    in_the_tree(root, folder, resolving, tree, &indexes)
}

/// `tree`, what is committed, where the save's scan finds nothing ([`holds_no_secret`]) in any file
/// that was in conflict or is not as the folder was cut, and none of the first still has git's
/// markers. The folder and its index are any chat's to write while they are looked at; a tree is
/// not, so this look is the one that decides. A file that cannot be read from it refuses.
///
/// `indexes` are the memory indexes purlis wrote, by path. One that is as it was written is asked
/// only about a value this machine's own commit does not have in it ([`holds_no_secret`]): purlis
/// writes it again from both sides' lines each time, so nobody can take a value out of it here.
fn in_the_tree(
    root: &Path,
    folder: &Path,
    resolving: &Resolving,
    tree: String,
    indexes: &BTreeMap<String, String>,
) -> Result<String, Settled> {
    let changed = ondisk::listed(
        folder,
        &[
            "diff-tree",
            "-r",
            "--no-renames",
            "--name-only",
            "-z",
            &resolving.tree,
            &tree,
            "--",
        ],
    )
    .map_err(|why| {
        Settled::Refused(format!(
            "Nothing was carried on: git could not list what is settled: {}.",
            crate::personas::one_line(&why)
        ))
    })?;
    #[cfg(test)]
    super::tests::before_the_tree_is_read(folder);
    let paths: BTreeSet<&String> = resolving.conflicted.iter().chain(&changed).collect();
    for path in paths {
        let bytes = blob_in(folder, &tree, path).map_err(|why| {
            Settled::Refused(format!(
                "Nothing was carried on: git could not read what is settled for `{path}`: {}.",
                crate::personas::one_line(&why)
            ))
        })?;
        if let Some(bytes) = bytes {
            // One git could not mark holds none of its markers, and one it had no conflict in may
            // quote them.
            if resolving.conflicted.contains(path)
                && !resolving.by_hand.contains(path)
                && markers_in(&bytes)
            {
                return Err(Settled::Refused(said_markers(path, "is staged with")));
            }
            // One purlis does not read was named when it was looked at first.
            let written = indexes
                .get(path)
                .is_some_and(|text| text.as_bytes() == bytes.as_slice());
            holds_no_secret(root, resolving, path, &bytes, written, &mut |_| {})?;
        }
    }
    Ok(tree)
}

/// What `tree` has at `path`: `None` where it has no file there.
fn blob_in(folder: &Path, tree: &str, path: &str) -> Result<Option<Vec<u8>>, String> {
    let run = git::run(
        folder,
        &[
            "ls-tree",
            "-z",
            "--full-tree",
            tree,
            "--",
            &super::literally(path),
        ],
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(super::tail(&run));
    }
    let object = run
        .out
        .split('\0')
        .filter_map(|row| row.split_once('\t'))
        .find(|(_, at)| *at == path)
        .and_then(|(meta, _)| {
            let mut meta = meta.split(' ').skip(1);
            (meta.next() == Some("blob")).then(|| meta.next()).flatten()
        });
    let Some(object) = object else {
        return Ok(None);
    };
    super::raw(folder, &["cat-file", "blob", object])
        .map(Some)
        .ok_or_else(|| "its text could not be read".to_owned())
}

/// **The save's scan over a settled file** (ADR 0141): refused, with the file and line named, where
/// `bytes` at `path` hold what looks like a secret. Continue commits what the folder holds, as a
/// save commits what the project does, so both ask one question.
///
/// The allowlist is the one the two sides' committed entries merged to, as the folder was cut,
/// never one written in the folder since. A value the remote's side has in the same file is not
/// asked about: this commit does not publish it. A file purlis cannot read as text is named, as a
/// save names it, and refused where a save held it back. Nor is a value asked about in an index
/// purlis has `written` where this machine's own commit has it there.
fn holds_no_secret(
    root: &Path,
    resolving: &Resolving,
    path: &str,
    bytes: &[u8],
    written: bool,
    say: Sink,
) -> Result<(), Settled> {
    if crate::scanallow::is_the_file(path) {
        return Err(Settled::Refused(format!(
            "`{path}` is the scan's allowlist, which is never settled by hand. Abort and Resolve \
             again: its entries are merged for you."
        )));
    }
    let found = match super::found_in(path, bytes) {
        Ok(found) => found,
        Err(_) if super::heldbefore::Before::of(root).has(path) => {
            return Err(Settled::Refused(format!(
                "`{path}` was held back, and purlis can no longer read it as \
                 text. Make it plain text in the resolve folder, then Continue."
            )));
        }
        Err(why) => {
            say(Say::Info(
                format!("Not scanned for secrets: `{path}` ({why}).").into(),
            ));
            return Ok(());
        }
    };
    if found.is_empty() {
        return Ok(());
    }
    let allowlist = crate::diffscan::allowlist_in(root, &resolving.tree);
    let known_in = |commit: &str| {
        super::raw(root, &["cat-file", "blob", &format!("{commit}:{path}")])
            .and_then(|bytes| super::found_in(path, &bytes).ok())
            .unwrap_or_default()
    };
    let mut known = known_in(&resolving.theirs).to_vec();
    if written {
        known.extend(known_in(&resolving.ours).iter().cloned());
    }
    let judged = super::not_allowed(&allowlist, path, &found);
    let Some(one) = judged
        .into_iter()
        .find(|one| !known.iter().any(|had| had.fingerprint == one.fingerprint))
    else {
        return Ok(());
    };
    let at = one
        .line
        .map(|line| format!(", line {line}"))
        .unwrap_or_default();
    Err(Settled::Refused(format!(
        "`{path}`{at}, looks like it holds a secret ({}). Take the value out in the resolve \
         folder, then Continue.",
        one.kind
    )))
}

/// **The settled files staged as the bytes that were checked**, as a save stages ([`ondisk`]):
/// each from the descriptor it was read through, asked again just before that it has one name.
/// Once staged, a file that is not the file on disk now (written while purlis was checking it,
/// or given a second name) is put back in conflict and its blob taken out of the object store,
/// so a chat's late write is never left behind in a folder Continue then removes.
fn staged_checked(folder: &Path, rows: Vec<ondisk::Row>, named: &[String]) -> Result<(), Settled> {
    #[cfg(test)]
    super::tests::before_the_add(folder);
    let held_back = ondisk::stage_rows(folder, rows).map_err(|said| {
        Settled::Refused(format!(
            "git would not stage them: {}",
            crate::personas::one_line(&said)
        ))
    })?;
    if let Some(refusal) = ondisk::refused_unstaged(&held_back, ondisk::PutBack::Conflicted(named))
    {
        return Err(not_the_file(&refusal));
    }
    if let Err(said) = ondisk::refresh(folder, false)
        && let Some(refusal) =
            ondisk::refused_into(folder, &Err(said), ondisk::PutBack::Conflicted(named))
    {
        return Err(not_the_file(&refusal));
    }
    let found: Result<Vec<ondisk::Held>, String> = ondisk::not_as_staged(folder).map(|held| {
        held.into_iter()
            .filter(|one| named.contains(&one.path))
            .collect()
    });
    if let Ok(held) = &found
        && !held.is_empty()
        && held.iter().all(|one| one.why == ondisk::Why::Changed)
    {
        let moved: Vec<&String> = named
            .iter()
            .filter(|path| held.iter().any(|one| one.path == **path))
            .collect();
        let all: Vec<ondisk::Held> = named
            .iter()
            .map(|path| ondisk::Held {
                path: path.clone(),
                why: ondisk::Why::Changed,
            })
            .collect();
        let _ = ondisk::refused_into(folder, &Ok(all), ondisk::PutBack::Conflicted(named));
        return Err(Settled::Refused(format!(
            "{} changed while purlis was checking {}, so nothing was carried on. Continue again \
             once it is settled.",
            join(&moved),
            if moved.len() == 1 { "it" } else { "them" },
        )));
    }
    if let Some(refusal) = ondisk::refused_into(folder, &found, ondisk::PutBack::Conflicted(named))
    {
        return Err(not_the_file(&refusal));
    }
    Ok(())
}

/// What Continue refused by [`ondisk`] says: a settled file is not the one file on disk.
fn not_the_file(refusal: &ondisk::Refusal) -> Settled {
    Settled::Refused(format!(
        "A settled file is not the one file on disk: {} Settle it again as one file, then \
         Continue.",
        refusal.sentence()
    ))
}

/// `text` written at `path` in the folder, never through a link a side of the merge committed on
/// the way to it, the file's mode kept. `Err` names the file.
fn written_in(folder: &Path, path: &str, text: &str) -> Result<(), String> {
    crate::contain::no_link_on_the_way(folder, &folder.join(path))
        .and_then(|()| {
            crate::rewrite::replace(
                folder,
                &folder.join(path),
                text.as_bytes(),
                crate::rewrite::Mode::Kept,
            )
        })
        .map_err(|why| format!("{path}: {why}"))
}

/// The tree the folder's index holds now.
fn written_tree(folder: &Path) -> Result<String, Settled> {
    git::run(folder, &["write-tree"], WRITE)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.line().trim().to_owned())
        .filter(|tree| is_object_name(tree))
        .ok_or_else(|| Settled::Refused("git could not write what is settled.".into()))
}

/// `text` written at `path` in the folder and staged as those bytes, whatever the file held and
/// whatever sides the index had for it.
fn staged_as(folder: &Path, path: &str, text: &str) -> Result<(), String> {
    written_in(folder, path, text)?;
    let hashed = git::run_with_input(
        folder,
        &["hash-object", "-w", "--no-filters", "--stdin"],
        text.as_bytes().to_vec(),
        WRITE,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    let object = String::from_utf8_lossy(&hashed.out).trim().to_owned();
    if hashed.code != Some(0) || !is_object_name(&object) {
        return Err(String::from_utf8_lossy(&hashed.err).trim().to_owned());
    }
    let zero = "0".repeat(object.len());
    let info = format!("0 {zero}\t{path}\0100644 {object} 0\t{path}\0");
    let indexed = git::run_with_input(
        folder,
        &["update-index", "-z", "--index-info"],
        info.into_bytes(),
        WRITE,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if indexed.code != Some(0) {
        return Err(String::from_utf8_lossy(&indexed.err).trim().to_owned());
    }
    Ok(())
}

/// The three sides of the settings file at `file` for a merge of `ours` and `theirs`: from where
/// they parted, this machine's and the remote's.
fn settings_sides(
    root: &Path,
    ours: &str,
    theirs: &str,
    file: &str,
) -> Result<(String, String, String), String> {
    let base = line_of(root, &["merge-base", ours, theirs])
        .ok_or("the two histories have no commit in common")?;
    let blob = |rev: &str| {
        git::run(
            root,
            &["cat-file", "blob", &format!("{rev}:{file}")],
            git::READ,
        )
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.out)
        .ok_or_else(|| format!("{file} is not in {rev}"))
    };
    Ok((blob(&base)?, blob(ours)?, blob(theirs)?))
}

/// The settings file merged around its keys in conflict ([`crate::tomlmerge::around`]).
fn settings_around(
    root: &Path,
    ours: &str,
    theirs: &str,
    file: &str,
) -> Result<crate::tomlmerge::Around, String> {
    let (base, mine, remote) = settings_sides(root, ours, theirs, file)?;
    crate::tomlmerge::around(&base, &mine, &remote)
}

/// The settings file once the person chose ([`crate::tomlmerge::chosen`]).
fn settings_chosen(
    root: &Path,
    ours: &str,
    theirs: &str,
    file: &str,
    theirs_for: &[String],
) -> Result<String, String> {
    let (base, mine, remote) = settings_sides(root, ours, theirs, file)?;
    crate::tomlmerge::chosen(&base, &mine, &remote, theirs_for)
}

/// Why the root did not move.
struct Unmoved {
    /// The sentence for the person.
    said: String,
    /// The files in the way that a save holds back.
    held: Vec<String>,
    /// Whether what was saved here since conflicts with what it was to move onto.
    overlaps: bool,
}

impl From<String> for Unmoved {
    fn from(said: String) -> Self {
        Unmoved {
            said,
            held: Vec::new(),
            overlaps: false,
        }
    }
}

/// Continue or Skip that moved nothing: which held files it waits on is kept in the record, so the
/// window can say so on their own Notices.
fn refused_move(root: &Path, resolving: Resolving, stopped: Unmoved) -> Settled {
    let waits = !stopped.held.is_empty();
    if resolving.waits_on != stopped.held {
        let _ = write_record(
            root,
            &Resolving {
                waits_on: stopped.held,
                ..resolving
            },
        );
        super::touch(root);
    }
    if waits {
        Settled::Waits(stopped.said)
    } else {
        Settled::Refused(stopped.said)
    }
}

/// Move the root onto `onto` with one `reset --keep`: first replaying onto it, off to the side,
/// what was saved at the root since the folder was cut. `Err` is the sentence for the person;
/// nothing moved, and the folder is kept.
fn moved_onto(root: &Path, resolving: &Resolving, onto: &str, sign: bool) -> Result<(), Unmoved> {
    let here = line_of(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    if here != resolving.target {
        return Err(format!(
            "The project is on `{here}` now, and the resolve was for `{}`. Nothing moved; the \
             resolve folder is kept.",
            resolving.target
        )
        .into());
    }
    let head = line_of(root, &["rev-parse", "--verify", "-q", "HEAD"]).unwrap_or_default();
    let onto = if head == resolving.ours {
        onto.to_owned()
    } else {
        replay::replay(root, "HEAD", onto, sign, WRITE).map_err(|stopped| Unmoved {
            overlaps: matches!(stopped, replay::Unreplayed::Conflict(_)),
            held: Vec::new(),
            said: said_unreplayed(stopped, When::Moving),
        })?
    };
    move_root(root, &onto, When::Moving)
}

/// When a replay ran, for what its stop is said as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// Resolve, replaying this machine's commits onto the fetched target.
    Starting,
    /// Continue, carrying what was saved since Resolve began onto the settled merge.
    Moving,
}

/// **The one mapping of a replay that stopped**, for the person (#5886): what happened, and that
/// nothing moved.
fn said_unreplayed(stopped: replay::Unreplayed, when: When) -> String {
    use replay::Unreplayed;
    match (when, stopped) {
        // Resolve cuts a resolve folder for a conflict before it says any stop: the
        // `Err(replay::Unreplayed::Conflict(_)) => {}` arm of [`start_fetched`] comes first.
        (When::Starting, Unreplayed::Conflict(_)) => {
            unreachable!("Resolve cuts a folder for a replay's conflict and never says it")
        }
        (When::Starting, Unreplayed::Unsigned(signer)) => {
            format!("Nothing was started: a replayed commit could not be signed: {signer}.")
        }
        (When::Starting, Unreplayed::OutOfTime) => "Nothing was started: the replay did not \
             finish in time. The project is exactly as it was."
            .into(),
        (When::Starting, Unreplayed::Failed(said)) => format!(
            "Nothing was started: git could not replay them: {}.",
            crate::personas::one_line(&said)
        ),
        (When::Moving, Unreplayed::Conflict(files)) => format!(
            "This machine saved since Resolve began, and that save changes {} the way the \
             settled merge does not. Nothing moved: Abort, then Resolve again.",
            files.join(", ")
        ),
        (When::Moving, Unreplayed::Unsigned(signer)) => format!(
            "A save made since Resolve began could not be signed again: {signer}. Nothing \
             moved; the resolve folder is kept."
        ),
        (When::Moving, Unreplayed::OutOfTime) => "Carrying this machine's newer saves onto the \
             merge did not finish in time. Nothing moved; the resolve folder is kept."
            .into(),
        (When::Moving, Unreplayed::Failed(said)) => format!(
            "This machine's newer saves could not be carried onto the merge: {}. Nothing \
             moved; the resolve folder is kept.",
            crate::personas::one_line(&said)
        ),
    }
}

/// **The one move of the root**: `reset --keep` onto `onto`, from the window only. `Err` is the
/// sentence for the person, naming any file a chat changed, or git ignores, that the move would
/// overwrite; nothing moved.
fn move_root(root: &Path, onto: &str, when: When) -> Result<(), Unmoved> {
    let stops = sandbox_would_stop(root, onto);
    if !stops.is_empty() {
        return Err(format!(
            "Resolve moves the project from the window, not from a chat: {}.",
            super::said_sandbox_stops(&stops)
        )
        .into());
    }
    // What git ignores is looked for first: the move would write over it.
    match ignored_in_the_way(root, onto) {
        Ok(files) if files.is_empty() => {}
        Ok(files) => return Err(said_ignored(&files, when).into()),
        Err(why) => return Err(said_not_looked(&why, when).into()),
    }
    match super::move_keeping(root, onto) {
        Ok(run) if run.ok() => Ok(()),
        Ok(run) => {
            let in_the_way = in_the_way(&run.err);
            let held: Vec<String> =
                super::blockedby::holding(root, &in_the_way, super::blockedby::Chosen::default())
                    .files
                    .into_iter()
                    .map(|one| one.path)
                    .collect();
            if !held.is_empty() {
                return Err(Unmoved {
                    said: said_held(&held, when),
                    held,
                    overlaps: false,
                });
            }
            Err(if in_the_way.is_empty() {
                format!(
                    "The project did not move onto the merge: {}. Nothing moved; the resolve \
                     folder is kept.",
                    crate::personas::one_line(&tail(&run))
                )
            } else {
                let named: Vec<&String> = in_the_way.iter().collect();
                format!(
                    "{} changed here since Resolve began, and the merge changes {} too, so \
                     nothing moved. Save {}, or undo the change, then Continue again; the \
                     resolve folder is kept.",
                    join(&named),
                    if named.len() == 1 { "it" } else { "them" },
                    if named.len() == 1 { "it" } else { "them" },
                )
            }
            .into())
        }
        Err(unavailable) => Err(format!(
            "The project did not move onto the merge: {unavailable}. The resolve folder is kept."
        )
        .into()),
    }
}

/// The sentence where files a save holds back are in the move's way: saving them is what the
/// person cannot do, so it is never asked for (ruling 18, #10573).
fn said_held(held: &[String], when: When) -> String {
    let named: Vec<&String> = held.iter().collect();
    let (are, them, those) = if held.len() == 1 {
        ("is", "it", "that file")
    } else {
        ("are", "them", "those files")
    };
    let named = join(&named);
    match when {
        When::Moving => format!(
            "Continue stopped, and nothing moved: {named} {are} held back, and the result changes \
             {them} too. Settle {those} first, then press Continue. The resolve folder and your \
             edits are kept."
        ),
        When::Starting => format!(
            "Nothing was started: {named} {are} held back, and the remote's commits change {them} \
             too. Settle {those} first, then press Resolve again."
        ),
    }
}

/// The files git ignores that a move of the root onto `onto` would write over
/// ([`super::update::in_the_way`]). One that is changed and not saved is not among them: git
/// refuses that one by itself, and says which.
fn ignored_in_the_way(root: &Path, onto: &str) -> Result<Vec<String>, String> {
    let unsaved: BTreeSet<String> = super::changed_paths(root)?.into_iter().collect();
    let mut files = super::update::in_the_way_of(root, &unsaved, "HEAD", onto)?;
    files.retain(|path| !unsaved.contains(path));
    Ok(files)
}

/// The sentence where files git ignores are in the move's way: no save takes them, so saving them
/// is never asked for.
fn said_ignored(files: &[String], when: When) -> String {
    let named = super::update::named(files);
    let (are, them) = if files.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    match when {
        When::Moving => format!(
            "Continue stopped, and nothing moved: {named} {are} ignored by git here, and the \
             result writes over {them}. Move or rename {them} first, then press Continue. The \
             resolve folder and your edits are kept."
        ),
        When::Starting => format!(
            "Nothing was started: {named} {are} ignored by git here, and the remote's commits \
             write over {them}. Move or rename {them} first, then press Resolve again."
        ),
    }
}

/// The sentence where [`ignored_in_the_way`] could not be asked.
fn said_not_looked(why: &str, when: When) -> String {
    let why = super::said_unread(&crate::personas::one_line(why));
    match when {
        When::Moving => format!(
            "Continue stopped, and nothing moved: {why}. The resolve folder and your edits are \
             kept."
        ),
        When::Starting => format!("Nothing was started: {why}."),
    }
}

/// The files `git reset --keep` said are in its way: changed and not committed, or untracked
/// where the merge writes a file.
///
/// Read by git's English words, which every call has: the runner gives git `LC_ALL=C` and no
/// other locale (`worktree::git`, #5886).
fn in_the_way(err: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    let mut listing = false;
    for line in err.lines() {
        if let Some(rest) = ["Entry '", "file '"]
            .iter()
            .find_map(|opener| line.split_once(opener).map(|(_, rest)| rest))
            && let Some((path, _)) = rest.split_once('\'')
        {
            out.insert(path.to_owned());
            continue;
        }
        if line.contains("would be overwritten") {
            listing = true;
            continue;
        }
        if listing {
            if let Some(path) = line.strip_prefix('\t') {
                out.insert(path.trim().to_owned());
            } else {
                listing = false;
            }
        }
    }
    out.into_iter().collect()
}

/// Remove whatever an open or half-cut resolve left: the folder, its branch and the record.
fn clear(root: &Path) {
    let folder = folder(root);
    // git runs on the folder only while its gitfile is the one cut for it.
    if folder.exists() && folder_is_ours(root).is_ok() {
        let folder_arg = folder.to_string_lossy();
        let _ = git::run_untimed(
            root,
            &["worktree", "remove", "--force", "--force", &folder_arg],
        );
    }
    // Whatever is left, removed by the file system: never through a link, and only a folder of
    // this plane's state folder.
    if std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.is_dir()) {
        let _ = std::fs::remove_dir_all(&folder);
    }
    let _ = git::run(root, &["worktree", "prune"], WRITE);
    let branch = format!("refs/heads/{BRANCH}");
    if line_of(root, &["rev-parse", "--verify", "-q", &branch]).is_some() {
        let _ = git::run(root, &["update-ref", "-d", &branch], WRITE);
    }
    let _ = std::fs::remove_file(git_dir_of(root).join(RECORD));
}

fn write_record(root: &Path, resolving: &Resolving) -> Result<(), String> {
    let path = git_dir_of(root).join(RECORD);
    let text = serde_json::to_string_pretty(resolving).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or(root);
    crate::rewrite::replace(dir, &path, text.as_bytes(), crate::rewrite::Mode::Private)
        .map_err(|why| why.to_string())
}

/// Each conflicted path's sides as `git merge-tree` left them: stage, mode and object.
fn unmerged_sides(root: &Path, ours: &str, theirs: &str) -> Result<Sides, String> {
    let run = git::run(
        root,
        &[
            "merge-tree",
            "--write-tree",
            "-z",
            "--no-messages",
            ours,
            theirs,
        ],
        WRITE,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !matches!(run.code, Some(0 | 1)) {
        return Err(tail(&run));
    }
    Ok(stages_of(run.out.split('\0').skip(1)))
}

/// `<mode> <object> <stage>\t<path>` entries, by path.
fn stages_of<'a>(entries: impl Iterator<Item = &'a str>) -> Sides {
    let mut out: Sides = BTreeMap::new();
    for entry in entries.filter(|entry| !entry.is_empty()) {
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        if let [mode, object, stage] = meta.split(' ').collect::<Vec<_>>()[..]
            && let Ok(stage) = stage.parse::<u8>()
        {
            out.entry(path.to_owned()).or_default().push(Stage {
                number: stage,
                mode: mode.to_owned(),
                object: object.to_owned(),
            });
        }
    }
    out
}

/// The files git calls unmerged in `folder`, each with its sides.
fn unmerged(folder: &Path) -> Sides {
    git::run(folder, &["ls-files", "-u", "-z"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| stages_of(run.out.split('\0')))
        .unwrap_or_default()
}

/// The files still unmerged in the folder, by who may settle them.
fn sorted(folder: &Path, resolving: &Resolving) -> Conflicts {
    let mut out = Conflicts::default();
    for (path, sides) in unmerged(folder) {
        if resolving.keyed(&path) {
            out.keyed.push(path);
        } else if resolving.by_hand.contains(&path) || marks_nothing(folder, &path, &sides) {
            out.by_hand.push(path);
        } else {
            out.marked.push(path);
        }
    }
    out
}

/// Whether git could not mark the conflict in `path`: a side is missing, an entry is a link or a
/// submodule, or a side is binary as git judges it (a NUL in its first 8000 bytes).
fn marks_nothing(folder: &Path, path: &str, sides: &[Stage]) -> bool {
    let _ = path;
    let side = |n: u8| sides.iter().find(|stage| stage.number == n);
    let (Some(ours), Some(theirs)) = (side(2), side(3)) else {
        return true;
    };
    if sides
        .iter()
        .any(|stage| stage.mode == "120000" || stage.mode == "160000")
    {
        return true;
    }
    let binary = |object: &str| {
        git::run(folder, &["cat-file", "blob", object], git::READ)
            .ok()
            .filter(git::Run::ok)
            .is_none_or(|run| run.out.bytes().take(8000).any(|b| b == 0))
    };
    binary(&ours.object) || binary(&theirs.object)
}

/// What is staged at `path` (stage 0), or `None`.
fn staged_text(folder: &Path, path: &str) -> Option<Vec<u8>> {
    git::run_raw(
        folder,
        &[
            "--literal-pathspecs",
            "cat-file",
            "blob",
            &format!(":0:{path}"),
        ],
        git::READ,
    )
    .ok()
    .filter(|run| run.code == Some(0))
    .map(|run| run.out)
}

/// A plain file in the folder read, as a save reads one: opened one folder at a time and never
/// through a link, with one name, and its bytes read from that descriptor.
fn read_plain(folder: &Path, path: &str) -> Result<(std::fs::File, bool, Vec<u8>), String> {
    use std::io::Read;
    let (file, runs) = match ondisk::opened(folder, path) {
        ondisk::OnDisk::File(file, runs) => (file, runs),
        ondisk::OnDisk::SecondName => {
            let resolving = Ok(vec![ondisk::Held {
                path: path.to_owned(),
                why: ondisk::Why::SecondName,
            }]);
            return Err(ondisk::refused_ahead(&resolving)
                .map(|refusal| {
                    format!(
                        "A settled file is not the one file on disk: {} Settle it again as one \
                         file, then Continue.",
                        refusal.sentence()
                    )
                })
                .unwrap_or_default());
        }
        ondisk::OnDisk::Gone => {
            return Err(format!(
                "`{path}` is gone from the resolve folder. Settle it there (`git add` or `git \
                 rm` it), then Continue."
            ));
        }
        #[cfg(not(unix))]
        ondisk::OnDisk::ByGit => {
            let file = std::fs::File::open(folder.join(path))
                .map_err(|why| format!("`{path}` cannot be read: {why}."))?;
            (file, false)
        }
        _ => {
            return Err(format!(
                "`{path}` is not a plain file, so purlis will not stage it. Settle it in a \
                 terminal, or Abort."
            ));
        }
    };
    let mut bytes = Vec::new();
    (&file)
        .take(MOST_READ + 1)
        .read_to_end(&mut bytes)
        .map_err(|why| format!("`{path}` cannot be read: {why}."))?;
    if bytes.len() as u64 > MOST_READ {
        return Err(format!(
            "`{path}` is too large for purlis to check. Settle it in a terminal, or Abort."
        ));
    }
    Ok((file, runs, bytes))
}

/// The sentence for files git could not mark a conflict in: settled in a terminal in the folder.
pub fn said_by_hand(folder: &Path, files: &[String]) -> String {
    let named: Vec<&String> = files.iter().collect();
    format!(
        "git could not mark the conflict in {} (a binary file, a file one side deleted, a link \
         or a submodule), so {} settled in a terminal, in the resolve folder `{}`: keep one \
         side with `git checkout --ours -- <file>` (this machine's) or `git checkout --theirs \
         -- <file>` (the remote's), or delete it, then `git add -- <file>` or `git rm -- \
         <file>`. Then Continue.",
        join(&named),
        if files.len() == 1 {
            "it is"
        } else {
            "they are"
        },
        folder.display(),
    )
}

fn said_markers(path: &str, how: &str) -> String {
    format!(
        "`{path}` {how} conflict markers (`<<<<<<<`, `|||||||`, `>>>>>>>`) in the resolve \
         folder. Settle them, then Continue."
    )
}

/// A git call that ran and exited 0, or what went wrong in git's words.
fn succeeded(ran: Result<git::Run, git::GitUnavailable>) -> Result<(), String> {
    match ran {
        Ok(run) if run.ok() => Ok(()),
        Ok(run) => Err(tail(&run)),
        Err(unavailable) => Err(unavailable.to_string()),
    }
}

fn join(paths: &[&String]) -> String {
    paths
        .iter()
        .map(|p| format!("`{p}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
