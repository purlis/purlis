// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Which repository a folder belongs to, read by purlis itself and checked before git is run
//! there (#1055).
//!
//! A clone's `.git` is a directory. A linked worktree's, and a submodule's, is a FILE holding
//! one line, `gitdir: <path>`, and git follows it to wherever it points. That file sits in the
//! folder a chat works in, so a chat may be able to rewrite it; and a git that purlis runs
//! there, outside any sandbox, would then read the configuration of a git directory the chat
//! chose, and run the programs it names.
//!
//! So the runner ([`super::git`]) never lets git discover a repository through a `.git` file.
//! [`of`] reads the file itself, and the call is given the git directory that was checked
//! (`--git-dir`, `--work-tree`), so what git reads is what was checked and not what the file
//! says a moment later.
//!
//! # What is accepted
//!
//! - **Never a git directory inside the folder itself**, nor one in a temp folder the folder
//!   is not in: both are places the folder's own chat writes.
//! - **A folder purlis cut** (`<workspace>/.worktrees/<repo>/<piece>`): only the entry the
//!   clone it was cut from keeps for it, `<workspace>/<repo>/.git/worktrees/<piece>`. That is
//!   [`super::pointer::verified`]'s rule and its code: this module derives the clone and the
//!   piece from where the folder is, and asks it. There is one check of a branch folder's
//!   link in purlis.
//! - **Any other folder**: a worktree entry of some clone's `.git`, checked the same two ways;
//!   or a submodule's git directory, which must lie below the `modules` folder of the
//!   repository that encloses the folder, as that repository's own link was checked.
//! - **Below a workspace** (`<project>/workspaces/<name>/…`, where chats work) nothing else.
//!   A workspace is one of a project's own: the folder above `workspaces` holds a project
//!   manifest, which no chat writes. A folder that only happens to be named `workspaces` is
//!   not one (#1476). **Elsewhere** a link that names a git directory kept in another place is
//!   followed as git follows it (`git clone --separate-git-dir`): a project's top and a
//!   scratch checkout are laid out by their owner.
//! - **Below a workspace, a checkout that keeps its git directory elsewhere** is refused with
//!   its own sentence ([`ELSEWHERE`]), not taken for a rewritten link in silence. Nothing in
//!   such a git directory names the checkout back, so purlis cannot tell the person's layout
//!   from a link a chat wrote to a git directory it prepared (#1476).
//!
//! # What this does not hold
//!
//! It checks where a link points, not who made what is there. Where a sandbox cannot keep a
//! chat from moving a prepared folder into a `.git` (ADR 0067 §5's stated gap, #1065), a
//! worktree entry or a `modules` folder inside a clone can be one the chat made; the rule for
//! a folder purlis cut does not depend on that, and the others do. A clone, whose `.git` is a
//! directory, is left as it is: its `config` and `hooks` are held by the sandbox by name.

use std::path::{Path, PathBuf};

/// What a refused call says where the link names something purlis will not follow.
pub const CHANGED: &str = "this folder's git link was changed, so purlis is not reading it";

/// What a refused call says where the link names a worktree whose own record names another
/// folder: one moved by hand, most often.
pub const MOVED: &str = "this folder's git link does not match its repository's record of it, \
     so purlis is not reading it. If the folder was moved, `git worktree repair` in it writes \
     the record again";

/// What a refused call says where the link names a git directory that is not there.
pub const GONE: &str =
    "this folder's git link names a git directory that is not there, so purlis is not reading it";

/// What a refused call says where a folder below a workspace links to a whole git directory
/// kept outside it, as `git clone --separate-git-dir` leaves one (#1476).
pub const ELSEWHERE: &str = "this folder's git link names a git directory kept outside it (as \
     `git clone --separate-git-dir` leaves one), and below a workspace purlis does not follow \
     such a link: nothing in that git directory names this folder back, so a link a chat wrote \
     looks the same. Keep the git directory inside the checkout (`.git`), or the checkout \
     outside the workspace";

/// The sentence of this check that `said` (what a refused call wrote where git's words would
/// be) is, or nothing: for a caller that would otherwise read a refused call as "not a
/// repository" and show an empty state instead of why (#1476).
pub fn sentence_in(said: &str) -> Option<&'static str> {
    let said = said.trim();
    [CHANGED, MOVED, GONE, ELSEWHERE]
        .into_iter()
        .find(|sentence| *sentence == said)
}

/// The repository a folder belongs to, as purlis read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// No `.git` at or above the folder: git answers for itself.
    None,
    /// A clone: `.git` is a directory at `top`.
    Clone { top: PathBuf },
    /// A linked worktree or a submodule at `top`, whose git directory is `git_dir`. Both as
    /// the kernel names them.
    Linked { top: PathBuf, git_dir: PathBuf },
}

/// How much of a linked worktree's own folder is checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Everything: the worktree's git directory names the folder back.
    Whole,
    /// All but that: for `git worktree repair`, which is run in a folder that was moved and
    /// writes the name back.
    Moved,
}

/// Whether a folder is a project's top: it holds a project manifest.
type IsProject<'a> = &'a dyn Fn(&Path) -> bool;

/// The repository `dir` belongs to, or the sentence that refuses the call.
pub fn of(dir: &Path, check: Check) -> Result<Link, &'static str> {
    of_in(dir, check, &crate::plane::is_plane)
}

/// **[`of`], where a folder purlis cannot look into is never one in no repository** (#8978):
/// [`Link::None`] only where `dir` is not there, or where it resolved and a `.git` was looked for
/// at it and at every folder above, from the folder itself, and was not there. A folder that
/// cannot be searched, or one moved while it was looked at, is the error ([`UNSEEN`],
/// [`UNSEEN_ABOVE`], [`MOVED_AWAY`], [`MOVED_ABOVE`]). For a guard that skips its check where there
/// is no repository: what it cannot see, it does not skip. On unix the walk holds each folder
/// open ([`Held`]); elsewhere (Windows) it looks each `.git` up by its path, as [`of`] does.
pub fn of_seen(dir: &Path, check: Check) -> Result<Link, &'static str> {
    of_seen_in(dir, check, &crate::plane::is_plane)
}

/// What [`of_own`] and [`of_seen`] say where their walk could not look for a `.git` in the folder
/// itself: it did not resolve or open, or a lookup there failed other than for "not there".
pub(crate) const UNSEEN: &str =
    "purlis could not open this folder to look for its git link, so it is not reading it";

/// [`UNSEEN`], of a folder above `dir` (#8978).
pub(crate) const UNSEEN_ABOVE: &str = "purlis could not open a folder above this one to look for \
     its git link, so it is not reading it";

/// What [`of_own`] and [`of_seen`] say where the folder the walk held was no longer the one its
/// path names: moved while purlis looked (#8978).
pub(crate) const MOVED_AWAY: &str =
    "this folder was moved while purlis looked for its git link, so it is not reading it";

/// [`MOVED_AWAY`], of a folder above `dir`.
pub(crate) const MOVED_ABOVE: &str = "a folder above this one was moved while purlis looked for \
     this folder's git link, so it is not reading it";

/// How a walk answers where it could not look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// A folder that does not resolve, or a `.git` that cannot be looked at, counts as none
    /// there: the runner's git then discovers for itself, and refuses what it cannot read. For
    /// [`of`] and what it serves, none of which reads "no repository" as a plane's answer.
    Lenient,
    /// As [`Walk::Bound`], but a folder that is not there holds no repository: git run there
    /// writes nothing. For [`of_seen`] (#8978).
    Seen,
    /// "No repository" only where the folder resolved and every `.git` up from it was looked
    /// for and was not there; anything else is [`UNSEEN`]. For [`of_own`], whose "no
    /// repository" decides a plane's committed policy, so it is the walk's own answer and never
    /// a second look's (review of #8899 round 2).
    Bound,
}

/// What stands where a `.git` goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dir,
    File,
    /// A link, or anything else.
    Other,
}

impl Kind {
    fn of(found: std::fs::FileType) -> Self {
        if found.is_dir() {
            Self::Dir
        } else if found.is_file() {
            Self::File
        } else {
            Self::Other
        }
    }
}

/// **The folder a walk looks in, held open** (#8978): each `.git` is looked up from the folder
/// itself, never by its path, and each folder above is opened from the one below it (`..`). A
/// folder renamed away between the walk's resolving it and its look is then still the folder
/// looked in, not a path that names nothing there for a moment (gone, present, gone) and reads
/// as no `.git`. Each folder held is checked to be the one its path names before it is looked
/// in, so a folder moved during the walk is never read as the place it was.
///
/// Unix only. Elsewhere (Windows) the walks look each `.git` up by its path, as before #8978.
#[cfg(unix)]
struct Held {
    fd: rustix::fd::OwnedFd,
    /// Whether `fd` was looked in, so the next look is from its parent.
    looked: bool,
}

#[cfg(unix)]
impl Held {
    /// A folder held to look in and climb from, never to list (review of #8978): `O_PATH` on
    /// Linux and `O_SEARCH` on macOS, so a folder that may be searched and not listed (mode
    /// 0311) is held, as git looks through it; never through a link.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const FLAGS: rustix::fs::OFlags = rustix::fs::OFlags::PATH
        .union(rustix::fs::OFlags::DIRECTORY)
        .union(rustix::fs::OFlags::CLOEXEC)
        .union(rustix::fs::OFlags::NOFOLLOW);
    /// rustix names no `O_SEARCH` on Apple's systems; it is `O_EXEC | O_DIRECTORY` there.
    #[cfg(target_vendor = "apple")]
    const FLAGS: rustix::fs::OFlags = rustix::fs::OFlags::from_bits_retain(libc::O_SEARCH as u32)
        .union(rustix::fs::OFlags::DIRECTORY)
        .union(rustix::fs::OFlags::CLOEXEC)
        .union(rustix::fs::OFlags::NOFOLLOW);
    #[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
    const FLAGS: rustix::fs::OFlags = rustix::fs::OFlags::RDONLY
        .union(rustix::fs::OFlags::DIRECTORY)
        .union(rustix::fs::OFlags::CLOEXEC)
        .union(rustix::fs::OFlags::NOFOLLOW);

    /// The folder `here`, as the kernel names it, held open.
    fn open(here: &Path) -> Option<Self> {
        let fd = rustix::fs::open(here, Self::FLAGS, rustix::fs::Mode::empty()).ok()?;
        Some(Self { fd, looked: false })
    }

    /// What stands where `.git` goes in `top`, the folder held (the one `here` names, then each
    /// one above it in turn); none where nothing does. The error, the sentence that says which
    /// folder and why, where the folder held is not the one `top` names (it was moved), or it
    /// cannot be opened or looked in.
    fn git_at(&mut self, top: &Path) -> Result<Option<Kind>, &'static str> {
        use rustix::fs::{AtFlags, FileType, Mode};
        let (unseen, moved) = match self.looked {
            false => (UNSEEN, MOVED_AWAY),
            true => (UNSEEN_ABOVE, MOVED_ABOVE),
        };
        if std::mem::replace(&mut self.looked, true) {
            self.fd = rustix::fs::openat(&self.fd, "..", Self::FLAGS, Mode::empty())
                .map_err(|_| unseen)?;
        }
        let held = rustix::fs::fstat(&self.fd).map_err(|_| unseen)?;
        let named = match rustix::fs::lstat(top) {
            Ok(named) => named,
            Err(rustix::io::Errno::NOENT) => return Err(moved),
            Err(_) => return Err(unseen),
        };
        if (held.st_dev, held.st_ino) != (named.st_dev, named.st_ino) {
            return Err(moved);
        }
        match rustix::fs::statat(&self.fd, ".git", AtFlags::SYMLINK_NOFOLLOW) {
            Ok(found) => Ok(Some(match FileType::from_raw_mode(found.st_mode) {
                FileType::Directory => Kind::Dir,
                FileType::RegularFile => Kind::File,
                _ => Kind::Other,
            })),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(_) => Err(unseen),
        }
    }
}

/// What stands at `entry`, looked up by its path, as `mode` answers where it could not look.
fn looked_by_path(entry: &Path, mode: Walk) -> Result<Option<Kind>, &'static str> {
    match std::fs::symlink_metadata(entry) {
        Ok(found) => Ok(Some(Kind::of(found.file_type()))),
        Err(gone) if gone.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) if mode == Walk::Lenient => Ok(None),
        Err(_) => Err(UNSEEN),
    }
}

/// [`of`], where `is_project` says which folders are a project's top.
fn of_in(dir: &Path, check: Check, is_project: IsProject<'_>) -> Result<Link, &'static str> {
    walk(dir, check, is_project, Walk::Lenient)
}

/// [`of_seen`], where `is_project` says which folders are a project's top.
fn of_seen_in(dir: &Path, check: Check, is_project: IsProject<'_>) -> Result<Link, &'static str> {
    walk(dir, check, is_project, Walk::Seen)
}

/// [`of_in`], answering as `mode` says where it could not look.
fn walk(
    dir: &Path,
    check: Check,
    is_project: IsProject<'_>,
    mode: Walk,
) -> Result<Link, &'static str> {
    let here = match std::fs::canonicalize(dir) {
        Ok(here) => here,
        Err(_) if mode == Walk::Lenient => return Ok(Link::None),
        Err(gone) if mode == Walk::Seen && gone.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Link::None);
        }
        Err(_) => return Err(UNSEEN),
    };
    // Every walk but the lenient one looks from the folder it holds open (#8978).
    #[cfg(unix)]
    let mut held = match mode {
        Walk::Lenient => None,
        Walk::Seen | Walk::Bound => Some(Held::open(&here).ok_or(UNSEEN)?),
    };
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("walk");
    for top in here.ancestors() {
        let entry = top.join(".git");
        #[cfg(unix)]
        let found = match held.as_mut() {
            Some(held) => held.git_at(top)?,
            None => looked_by_path(&entry, mode)?,
        };
        #[cfg(not(unix))]
        let found = looked_by_path(&entry, mode)?;
        let Some(found) = found else {
            continue;
        };
        if found == Kind::Dir {
            return Ok(Link::Clone {
                top: top.to_path_buf(),
            });
        }
        if found != Kind::File {
            // A link, or anything else, standing where `.git` goes: followed only where a
            // person's own layout is, only to a directory, and never to one the folder's
            // own chat writes.
            let followed = std::fs::canonicalize(&entry).map_err(|_| CHANGED)?;
            if !below_a_workspace_of(top, is_project)
                && followed.is_dir()
                && !a_chats_to_make(top, &followed)
            {
                return Ok(Link::Clone {
                    top: top.to_path_buf(),
                });
            }
            return Err(CHANGED);
        }
        let named = named_by(&entry).ok_or(CHANGED)?;
        let named = if named.is_absolute() {
            named
        } else {
            top.join(named)
        };
        let git_dir = std::fs::canonicalize(&named).map_err(|_| GONE)?;
        checked(top, &git_dir, check, is_project)?;
        return Ok(Link::Linked {
            top: top.to_path_buf(),
            git_dir,
        });
    }
    Ok(Link::None)
}

/// The path a `.git` file names: its one `gitdir: <path>` line, read as
/// [`super::pointer::named_by`] reads it.
fn named_by(file: &Path) -> Option<PathBuf> {
    let text = small(file)?;
    super::pointer::named_by(&text).map(Path::to_path_buf)
}

/// A link file's text ([`super::pointer::line_of`]): a small regular file, opened once.
fn small(file: &Path) -> Option<String> {
    super::pointer::line_of(file)
}

/// Why `git_dir`, as the kernel names it, is not one `top`'s `.git` file may name, or nothing.
fn checked(
    top: &Path,
    git_dir: &Path,
    check: Check,
    is_project: IsProject<'_>,
) -> Result<(), &'static str> {
    if a_chats_to_make(top, git_dir) {
        return Err(CHANGED);
    }
    if let Some(clone) = cut_from(top) {
        // A folder purlis cut is the piece its clone keeps an entry for, and nothing else:
        // the one rule, whoever asks.
        return held_to(&clone.join(".git"), top, git_dir);
    }
    if let Some(common) = worktree_of(git_dir) {
        if !commondir_is(git_dir, &common) {
            return Err(CHANGED);
        }
        return match check == Check::Moved || names_back(git_dir, top) {
            true => Ok(()),
            false => Err(MOVED),
        };
    }
    if a_module_of_the_enclosing_repository(top, git_dir, is_project)
        || !below_a_workspace_of(top, is_project)
    {
        return Ok(());
    }
    Err(if a_whole_git_directory(git_dir) {
        ELSEWHERE
    } else {
        CHANGED
    })
}

/// Whether `git_dir` is laid out as a repository's own git directory, not a worktree's entry
/// or a module's: a `HEAD` and an `objects` folder, and no `commondir`.
fn a_whole_git_directory(git_dir: &Path) -> bool {
    let is = |name: &str, dir: bool| {
        std::fs::symlink_metadata(git_dir.join(name))
            .is_ok_and(|found| if dir { found.is_dir() } else { found.is_file() })
    };
    is("HEAD", false) && is("objects", true) && !git_dir.join("commondir").exists()
}

/// Whether `top` is below one of a project's workspaces: `<project>/workspaces/<name>` or
/// deeper, where `<project>` holds a project manifest. That is where purlis starts chats and
/// keeps the clones and branch folders they work in.
pub fn below_a_workspace(top: &Path) -> bool {
    below_a_workspace_of(top, &crate::plane::is_plane)
}

/// [`below_a_workspace`], where `is_project` says which folders are a project's top.
fn below_a_workspace_of(top: &Path, is_project: IsProject<'_>) -> bool {
    top.ancestors().skip(1).any(|above| {
        above.file_name().is_some_and(|name| name == "workspaces")
            && above.parent().is_some_and(is_project)
    })
}

/// Why the folder `top`, whose `.git` file names `git_dir`, is not the piece of that name the
/// clone whose git directory is `clones` keeps, or nothing: [`super::pointer::verified`]'s
/// answer, in the runner's sentences. A link that does name the clone's entry for it, where
/// the rest does not hold, is a folder that was moved, most often.
pub fn held_to(clones: &Path, top: &Path, git_dir: &Path) -> Result<(), &'static str> {
    let piece = top
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(CHANGED)?;
    match super::pointer::verified(clones, top, piece) {
        Ok(own) if own == git_dir => Ok(()),
        Ok(_) => Err(CHANGED),
        Err(_) => {
            let its_entry = std::fs::canonicalize(clones)
                .is_ok_and(|clones| clones.join("worktrees").join(piece) == git_dir);
            Err(if its_entry { MOVED } else { CHANGED })
        }
    }
}

/// Whether `place` is where the chat working in `top` writes: inside `top` itself, or in a
/// temp folder that `top` is not in.
fn a_chats_to_make(top: &Path, place: &Path) -> bool {
    place.starts_with(top)
        || temp_folders()
            .iter()
            .any(|temp| place.starts_with(temp) && !top.starts_with(temp))
}

/// The machine's temp folders, as the kernel names them.
fn temp_folders() -> Vec<PathBuf> {
    let mut all = vec![std::env::temp_dir()];
    all.extend(["/tmp", "/var/tmp"].map(PathBuf::from));
    let mut real: Vec<PathBuf> = all
        .iter()
        .filter_map(|folder| std::fs::canonicalize(folder).ok())
        .collect();
    real.dedup();
    real
}

/// **The repository `dir` belongs to, where it is one a repository keeps for it** (#8635): what
/// [`of`] reads, and only a clone whose `.git` is a folder of its own (no link to one), a
/// worktree entry its clone keeps (`<clone>/.git/worktrees/<name>`, checked by [`of`] to name
/// the folder back), or a submodule's git directory below the enclosing repository's `modules`.
/// A `.git` link that names any other git directory, which [`of`] follows outside a workspace
/// as git does (`git clone --separate-git-dir`), is the error: nothing there names the folder
/// back, so a link a chat wrote to a git directory it prepared reads the same. What decides a
/// project's committed policy reads only this.
///
/// **And only the `.git` purlis recorded at an anchored plane's root** (#8761): where the plane
/// at `dir` is anchored, a `.git` at `dir` that is not the one recorded, or no record at all, is
/// the error ([`crate::secrets::answers::root_git_as_recorded`]), so a `.git` a chat made at a
/// nested or un-versioned plane's root never reads as the plane's repository.
///
/// **No repository is the walk's own answer**: [`Link::None`] only where `dir` resolved and a
/// `.git` was looked for at it and at every folder above and was not there. A folder that does
/// not resolve, or a lookup that fails for any other reason (a folder that cannot be searched),
/// is the error, never a plane with no repository.
pub fn of_own(dir: &Path) -> Result<Link, &'static str> {
    crate::secrets::answers::root_git_as_recorded(dir)?;
    #[cfg(test)]
    crate::secrets::answers::rootgit_seam::at("open");
    of_own_in(dir, &crate::plane::is_plane)
}

/// [`of_own`], where `is_project` says which folders are a project's top.
fn of_own_in(dir: &Path, is_project: IsProject<'_>) -> Result<Link, &'static str> {
    let link = walk(dir, Check::Whole, is_project, Walk::Bound)?;
    // A `commondir` moves where git reads refs and objects; only a worktree's entry has one,
    // checked by [`of`] to name its own clone (review of #8634).
    let no_commondir = |git_dir: &Path| {
        matches!(std::fs::symlink_metadata(git_dir.join("commondir")),
            Err(gone) if gone.kind() == std::io::ErrorKind::NotFound)
    };
    let kept = match &link {
        Link::None => true,
        Link::Clone { top } => {
            std::fs::symlink_metadata(top.join(".git")).is_ok_and(|found| found.is_dir())
                && no_commondir(&top.join(".git"))
        }
        Link::Linked { top, git_dir } => {
            worktree_of(git_dir).is_some()
                || (a_module_of_the_enclosing_repository(top, git_dir, is_project)
                    && no_commondir(git_dir))
        }
    };
    if kept { Ok(link) } else { Err(CHANGED) }
}

/// Whether `git_dir` is a submodule's git directory of the repository that encloses `top`:
/// below the `modules` folder of that repository's git directory, which is read by this same
/// check, never taken from the path's shape.
fn a_module_of_the_enclosing_repository(
    top: &Path,
    git_dir: &Path,
    is_project: IsProject<'_>,
) -> bool {
    let Some(above) = top.parent() else {
        return false;
    };
    let enclosing = match of_in(above, Check::Whole, is_project) {
        Ok(Link::Clone { top }) => top.join(".git"),
        // A worktree's modules are its clone's.
        Ok(Link::Linked { git_dir, .. }) => worktree_of(&git_dir).unwrap_or(git_dir),
        _ => return false,
    };
    let Ok(modules) = std::fs::canonicalize(enclosing.join("modules")) else {
        return false;
    };
    git_dir.starts_with(&modules) && git_dir != modules
}

/// The `.git` directory `git_dir` is a worktree of, where its path is
/// `<that>/worktrees/<name>`.
pub fn worktree_of(git_dir: &Path) -> Option<PathBuf> {
    let holder = git_dir.parent()?;
    let common = holder.parent()?;
    (holder.file_name()? == "worktrees" && common.file_name()? == ".git")
        .then(|| common.to_path_buf())
}

/// Whether the worktree's `commondir` names `common`.
pub(crate) fn commondir_is(git_dir: &Path, common: &Path) -> bool {
    let Some(text) = small(&git_dir.join("commondir")) else {
        return false;
    };
    let named = Path::new(text.trim_end_matches(['\n', '\r']));
    let named = if named.is_absolute() {
        named.to_path_buf()
    } else {
        git_dir.join(named)
    };
    same(&named, common)
}

/// Whether the worktree's `gitdir` names `top`'s `.git` file.
fn names_back(git_dir: &Path, top: &Path) -> bool {
    let Some(text) = small(&git_dir.join("gitdir")) else {
        return false;
    };
    let named = Path::new(text.trim_end_matches(['\n', '\r']));
    // Relative to the worktree's git directory, where git was asked to write it so.
    let named = if named.is_absolute() {
        named.to_path_buf()
    } else {
        git_dir.join(named)
    };
    named.file_name().is_some_and(|name| name == ".git")
        && named.parent().is_some_and(|folder| same(folder, top))
}

/// The clone purlis cut `top` from, where `top` is `<workspace>/.worktrees/<repo>/<piece>`.
///
/// In a plane's workspace (`<plane>/workspaces/<ws>`), the repo's folder in either layout
/// ([`crate::repofolder::folder`]): branch folders stay where they are when the clone is in
/// `repos/`. Anywhere else, the folder of that name beside `.worktrees`.
pub fn cut_from(top: &Path) -> Option<PathBuf> {
    let of_repo = top.parent()?;
    let holder = of_repo.parent()?;
    if holder.file_name()? != super::DIR_NAME {
        return None;
    }
    let workspace = holder.parent()?;
    let repo = of_repo.file_name()?;
    if let Some(ws) = workspace.file_name().and_then(|name| name.to_str())
        && let Some(workspaces) = workspace.parent()
        && workspaces
            .file_name()
            .is_some_and(|name| name == "workspaces")
        && let Some(plane) = workspaces.parent()
        && let Some(name) = repo.to_str()
        && let Ok(clone) = crate::repofolder::folder(plane, ws, name)
    {
        return Some(clone);
    }
    Some(workspace.join(repo))
}

/// Whether two paths name one place, links resolved. Two that cannot be resolved are not.
fn same(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file these tests mark a project's top with. A manifest's own name is one some
    /// sandboxes refuse to write, so the check is told which folders are projects.
    const PROJECT: &str = "PROJECT";

    fn a_project(dir: &Path) -> bool {
        dir.join(PROJECT).is_file()
    }

    fn mark_a_project(dir: &Path) {
        std::fs::create_dir_all(dir).expect("the project");
        std::fs::write(dir.join(PROJECT), "").expect("a project's mark");
    }

    /// [`super::of`], with the projects these tests mark.
    fn of(dir: &Path, check: Check) -> Result<Link, &'static str> {
        of_in(dir, check, &a_project)
    }

    /// A whole git directory at `at`, as `git init --separate-git-dir` lays one out.
    fn whole_git_directory(at: &Path) {
        std::fs::create_dir_all(at.join("objects")).expect("objects");
        std::fs::create_dir_all(at.join("refs")).expect("refs");
        std::fs::write(at.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
    }

    /// A clone at `<root>/workspaces/alpha/thing` and a worktree of it cut where purlis cuts
    /// one, laid out as git lays them out. No git is run.
    struct Laid {
        _dir: tempfile::TempDir,
        clone: PathBuf,
        tree: PathBuf,
        admin: PathBuf,
    }

    fn laid() -> Laid {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        mark_a_project(&root);
        let clone = root.join("workspaces/alpha/thing");
        let tree = root.join("workspaces/alpha/.worktrees/thing/piece");
        let admin = clone.join(".git/worktrees/piece");
        std::fs::create_dir_all(&admin).expect("the worktree's git directory");
        std::fs::create_dir_all(tree.join("src")).expect("the worktree");
        std::fs::write(admin.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            admin.join("gitdir"),
            format!("{}\n", tree.join(".git").display()),
        )
        .expect("gitdir");
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", admin.display()))
            .expect("the link");
        Laid {
            _dir: dir,
            clone,
            tree,
            admin,
        }
    }

    fn point(tree: &Path, at: &Path) {
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", at.display())).expect("a link");
    }

    #[test]
    fn a_worktree_git_laid_out_is_read_with_its_own_git_directory_from_any_folder_in_it() {
        let laid = laid();
        let linked = Link::Linked {
            top: laid.tree.clone(),
            git_dir: laid.admin.clone(),
        };
        assert_eq!(of(&laid.tree, Check::Whole), Ok(linked.clone()));
        assert_eq!(of(&laid.tree.join("src"), Check::Whole), Ok(linked));
    }

    #[test]
    fn a_clone_and_a_folder_in_no_repository_are_left_to_git() {
        let laid = laid();
        assert_eq!(
            of(&laid.clone, Check::Whole),
            Ok(Link::Clone {
                top: laid.clone.clone()
            })
        );
        let dir = tempfile::tempdir().expect("a temp dir");
        let plain = dir.path().join("plain");
        std::fs::create_dir_all(&plain).expect("a folder");
        // The temp folder may itself be inside a repository on a developer's machine: only a
        // refusal would be wrong here.
        assert!(of(&plain, Check::Whole).is_ok());
        assert_eq!(of(&plain.join("missing"), Check::Whole), Ok(Link::None));
    }

    #[test]
    fn a_plane_s_own_walk_says_no_repository_only_where_it_looked_everywhere() {
        // Review of #8899 round 2: [`of`] lets git answer where it could not look; [`of_own`]'s
        // "no repository" decides a plane's committed policy, so a folder that does not resolve
        // is its error, never [`Link::None`].
        let dir = tempfile::tempdir().expect("a temp dir");
        let missing = dir.path().join("missing");
        assert_eq!(of(&missing, Check::Whole), Ok(Link::None));
        assert_eq!(of_own_in(&missing, &a_project), Err(UNSEEN));
    }

    #[cfg(unix)]
    #[test]
    fn a_plane_s_own_walk_that_cannot_search_a_folder_is_the_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("a temp dir");
        let shut = dir.path().join("shut");
        std::fs::create_dir_all(&shut).expect("a folder");
        let set = |mode: u32| {
            std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(mode)).expect("mode")
        };
        set(0o600);
        let looked = std::fs::symlink_metadata(shut.join(".git"));
        let kept_out =
            matches!(&looked, Err(why) if why.kind() == std::io::ErrorKind::PermissionDenied);
        let (lenient, own) = (of(&shut, Check::Whole), of_own_in(&shut, &a_project));
        set(0o700);
        if !kept_out {
            // Run where a mode holds no one back (as root): there is nothing to see.
            return;
        }
        assert!(lenient.is_ok(), "{lenient:?}");
        assert_eq!(own, Err(UNSEEN));
    }

    #[cfg(unix)]
    #[test]
    fn a_plane_s_own_walk_never_reads_a_folder_moved_away_during_it_as_no_repository() {
        // #8978: a walk that looks `.git` up by path, once the folder resolved, reads a folder
        // renamed away between the two (gone, present, gone) as having none, and so does every
        // folder above where it was. The walk looks from the folder it opened.
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        let plane = root.join("plane");
        let away = root.join("away");
        std::fs::create_dir_all(plane.join(".git")).expect("a clone's .git");
        let (from, to) = (plane.clone(), away.clone());
        crate::secrets::answers::rootgit_seam::set(Some(Box::new(move |point| {
            if point == "walk" && from.exists() {
                std::fs::rename(&from, &to).expect("moved away");
            }
        })));
        let own = of_own_in(&plane, &a_project);
        crate::secrets::answers::rootgit_seam::set(None);
        assert!(away.join(".git").is_dir(), "the seam moved the folder");
        assert_eq!(own, Err(MOVED_AWAY));
    }

    #[cfg(unix)]
    #[test]
    fn a_walk_looks_up_through_a_folder_it_may_search_but_not_list() {
        // Review of #8978: a folder above the plane that may be searched and not listed (mode
        // 0311) is one git looks through. The walks that hold folders open answer there as the
        // walk by path does, never that they could not look.
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("a temp dir");
        let holder = dir.path().join("holder");
        let plane = holder.join("plane");
        std::fs::create_dir_all(&plane).expect("the plane");
        let set = |mode: u32| {
            std::fs::set_permissions(&holder, std::fs::Permissions::from_mode(mode)).expect("mode")
        };
        set(0o311);
        let by_path = of(&plane, Check::Whole);
        let (own, seen) = (
            of_own_in(&plane, &a_project),
            of_seen_in(&plane, Check::Whole, &a_project),
        );
        set(0o700);
        assert!(by_path.is_ok(), "{by_path:?}");
        assert_eq!(own, by_path);
        assert_eq!(seen, by_path);
    }

    #[test]
    fn a_seen_walk_says_no_repository_for_a_folder_not_there_and_never_for_one_it_cannot_see() {
        // #8978: the clone-move guard's walk. A folder that is not there holds no repository (git
        // run there writes nothing); one that cannot be looked into is not known to hold none.
        let dir = tempfile::tempdir().expect("a temp dir");
        assert_eq!(
            of_seen_in(&dir.path().join("missing"), Check::Whole, &a_project),
            Ok(Link::None)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let shut = dir.path().join("shut");
            std::fs::create_dir_all(shut.join("inner")).expect("a folder");
            let set = |mode: u32| {
                std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(mode))
                    .expect("mode")
            };
            set(0o600);
            let looked = std::fs::symlink_metadata(shut.join(".git"));
            let kept_out =
                matches!(&looked, Err(why) if why.kind() == std::io::ErrorKind::PermissionDenied);
            let (at, below) = (
                of_seen_in(&shut, Check::Whole, &a_project),
                of_seen_in(&shut.join("inner"), Check::Whole, &a_project),
            );
            set(0o700);
            if !kept_out {
                // Run where a mode holds no one back (as root): there is nothing to see.
                return;
            }
            assert_eq!(at, Err(UNSEEN));
            assert_eq!(below, Err(UNSEEN));
        }
    }

    #[test]
    fn a_link_rewritten_to_a_git_directory_of_another_name_is_refused() {
        let laid = laid();
        // What a chat can write: a folder holding a `config`, under a name no rule holds.
        let own = laid.tree.join("store");
        std::fs::create_dir_all(own.join("worktrees/piece")).expect("a folder of its own");
        std::fs::write(own.join("config"), "[filter \"x\"]\n\tclean = ./run\n").expect("config");
        std::fs::write(own.join("worktrees/piece/commondir"), "../..\n").expect("commondir");
        std::fs::write(
            own.join("worktrees/piece/gitdir"),
            format!("{}\n", laid.tree.join(".git").display()),
        )
        .expect("gitdir");
        for at in [own.clone(), own.join("worktrees/piece")] {
            point(&laid.tree, &at);
            assert_eq!(
                of(&laid.tree, Check::Whole),
                Err(CHANGED),
                "{}",
                at.display()
            );
            assert_eq!(of(&laid.tree.join("src"), Check::Whole), Err(CHANGED));
        }
    }

    #[test]
    fn a_link_to_another_clone_s_worktree_is_refused_where_purlis_cut_the_folder() {
        let laid = laid();
        // A real worktree's git directory, of a clone that is not the one this was cut from.
        let other = laid.clone.with_file_name("other");
        let admin = other.join(".git/worktrees/piece");
        std::fs::create_dir_all(&admin).expect("another clone");
        std::fs::write(admin.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            admin.join("gitdir"),
            format!("{}\n", laid.tree.join(".git").display()),
        )
        .expect("gitdir");
        point(&laid.tree, &admin);
        assert_eq!(of(&laid.tree, Check::Whole), Err(CHANGED));
    }

    #[test]
    fn a_link_to_a_sibling_worktree_s_git_directory_is_refused() {
        let laid = laid();
        // The same clone's other worktree: its git directory names its own folder back.
        let sibling = laid.clone.join(".git/worktrees/sibling");
        std::fs::create_dir_all(&sibling).expect("a sibling");
        std::fs::write(sibling.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            sibling.join("gitdir"),
            format!(
                "{}\n",
                laid.tree.with_file_name("sibling").join(".git").display()
            ),
        )
        .expect("gitdir");
        point(&laid.tree, &sibling);
        assert_eq!(of(&laid.tree, Check::Whole), Err(CHANGED));
        // The folder's own entry, whose record names another folder: one that was moved.
        point(&laid.tree, &laid.admin);
        std::fs::write(
            laid.admin.join("gitdir"),
            format!(
                "{}\n",
                laid.tree.with_file_name("was-here").join(".git").display()
            ),
        )
        .expect("gitdir");
        assert_eq!(of(&laid.tree, Check::Whole), Err(MOVED));
        assert!(MOVED.contains("`git worktree repair`"));
        // A folder purlis cut is repaired from its clone's side, so nothing is let through
        // for it from its own.
        assert!(of(&laid.tree, Check::Moved).is_err());
    }

    /// A worktree entry `<holder>/.git/worktrees/piece` that names `tree` back, as git lays
    /// one out.
    fn entry_in(holder: &Path, tree: &Path) -> PathBuf {
        let entry = holder.join(".git/worktrees/piece");
        std::fs::create_dir_all(&entry).expect("an entry");
        std::fs::write(entry.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            entry.join("gitdir"),
            format!("{}\n", tree.join(".git").display()),
        )
        .expect("gitdir");
        entry
    }

    #[test]
    fn a_git_directory_inside_the_folder_itself_is_refused_whatever_its_shape() {
        // What a chat can leave in its own folder where a sandbox cannot hold the name: a
        // whole `.git`, with a worktree entry or a module in it, each well formed.
        let laid = laid();
        let worktree = entry_in(&laid.tree.join("own"), &laid.tree);
        let module = laid.tree.join("own/.git/modules/lib");
        std::fs::create_dir_all(&module).expect("a module");
        for at in [worktree, module] {
            point(&laid.tree, &at);
            assert_eq!(
                of(&laid.tree, Check::Whole),
                Err(CHANGED),
                "{}",
                at.display()
            );
            assert_eq!(
                of(&laid.tree, Check::Moved),
                Err(CHANGED),
                "{}",
                at.display()
            );
        }
        // The same in a folder that is no branch folder of purlis's, in a workspace and out.
        for loose in [
            laid.clone.with_file_name("loose"),
            laid.clone.join("../../../outside-any-workspace"),
        ] {
            std::fs::create_dir_all(&loose).expect("a folder");
            let loose = std::fs::canonicalize(&loose).expect("resolves");
            let worktree = entry_in(&loose.join("own"), &loose);
            let module = loose.join("own/.git/modules/lib");
            std::fs::create_dir_all(&module).expect("a module");
            for at in [worktree, module, loose.join("own")] {
                point(&loose, &at);
                assert_eq!(of(&loose, Check::Whole), Err(CHANGED), "{}", at.display());
            }
        }
    }

    #[test]
    fn a_folder_purlis_cut_is_a_worktree_of_its_clone_and_never_a_submodule() {
        let laid = laid();
        // Its own clone's module, and a module of a clone beside it: well formed, and not
        // what a branch folder is.
        for holder in [laid.clone.clone(), laid.clone.with_file_name("other")] {
            let module = holder.join(".git/modules/lib");
            std::fs::create_dir_all(&module).expect("a module");
            point(&laid.tree, &module);
            assert_eq!(
                of(&laid.tree, Check::Whole),
                Err(CHANGED),
                "{}",
                module.display()
            );
        }
    }

    #[test]
    fn a_module_is_one_only_of_the_repository_that_encloses_the_folder() {
        let laid = laid();
        // A folder inside the clone, linked to the clone's own module: a submodule.
        let inside = laid.clone.join("lib");
        std::fs::create_dir_all(&inside).expect("a folder");
        let own = laid.clone.join(".git/modules/lib");
        std::fs::create_dir_all(&own).expect("a module");
        point(&inside, &own);
        assert!(matches!(of(&inside, Check::Whole), Ok(Link::Linked { .. })));
        // The same folder linked to another repository's module, and a folder in no
        // repository linked to any: the path's shape is not enough.
        let theirs = laid.clone.with_file_name("other").join(".git/modules/lib");
        std::fs::create_dir_all(&theirs).expect("a module");
        point(&inside, &theirs);
        assert_eq!(of(&inside, Check::Whole), Err(CHANGED));
        let loose = laid.clone.with_file_name("loose");
        std::fs::create_dir_all(&loose).expect("a folder");
        for module in [own, theirs] {
            point(&loose, &module);
            assert_eq!(
                of(&loose, Check::Whole),
                Err(CHANGED),
                "{}",
                module.display()
            );
        }
    }

    #[test]
    fn a_place_the_folders_chat_writes_is_inside_it_or_in_a_temp_folder_it_is_not_in() {
        let temp = std::fs::canonicalize(std::env::temp_dir()).expect("a temp folder");
        let project = Path::new("/somewhere/project/workspaces/alpha/thing");
        assert!(a_chats_to_make(project, &project.join("store")));
        assert!(a_chats_to_make(project, &temp.join("store")));
        assert!(!a_chats_to_make(
            project,
            Path::new("/somewhere/project.gitdir")
        ));
        // A project that itself lives in a temp folder, as a test's does, is not refused its
        // own neighbours there.
        let in_temp = temp.join("project/top");
        assert!(!a_chats_to_make(&in_temp, &temp.join("project/top.gitdir")));
        assert!(a_chats_to_make(&in_temp, &in_temp.join("store")));
    }

    #[cfg(unix)]
    #[test]
    fn a_record_that_is_a_link_or_no_regular_file_is_not_read() {
        let laid = laid();
        // `commondir` as a link to a file that says the right thing: not followed.
        let said = laid.tree.join("says");
        std::fs::write(&said, "../..\n").expect("a file");
        std::fs::remove_file(laid.admin.join("commondir")).expect("removed");
        std::os::unix::fs::symlink(&said, laid.admin.join("commondir")).expect("a link");
        assert!(of(&laid.tree, Check::Whole).is_err());
        // And a folder standing where the record goes.
        std::fs::remove_file(laid.admin.join("commondir")).expect("removed");
        std::fs::create_dir(laid.admin.join("commondir")).expect("a folder");
        assert!(of(&laid.tree, Check::Whole).is_err());
        assert_eq!(small(&laid.tree), None);
        assert_eq!(small(&laid.tree.join("says")).as_deref(), Some("../..\n"));
    }

    #[test]
    fn a_worktree_whose_commondir_names_another_place_is_refused() {
        let laid = laid();
        let own = laid.tree.join("store");
        std::fs::create_dir_all(&own).expect("a folder of its own");
        std::fs::write(laid.admin.join("commondir"), format!("{}\n", own.display()))
            .expect("commondir");
        assert!(of(&laid.tree, Check::Whole).is_err());
    }

    #[test]
    fn a_link_that_names_nothing_there_says_so_and_one_that_is_not_a_link_is_changed() {
        let laid = laid();
        point(&laid.tree, Path::new("/nonexistent/nowhere"));
        assert_eq!(of(&laid.tree, Check::Whole), Err(GONE));
        for text in ["", "gitdir:\n", "worktree: x\n", "gitdir: a\ngitdir: b\n"] {
            std::fs::write(laid.tree.join(".git"), text).expect("a link");
            assert_eq!(of(&laid.tree, Check::Whole), Err(CHANGED), "{text:?}");
        }
        let long = format!("gitdir: {}\n{}", laid.admin.display(), "\n".repeat(9000));
        std::fs::write(laid.tree.join(".git"), long).expect("a link");
        assert_eq!(of(&laid.tree, Check::Whole), Err(CHANGED));
    }

    #[cfg(unix)]
    #[test]
    fn a_dot_git_that_is_a_link_to_a_folder_is_refused() {
        let laid = laid();
        std::fs::remove_file(laid.tree.join(".git")).expect("removed");
        std::os::unix::fs::symlink(laid.clone.join(".git"), laid.tree.join(".git"))
            .expect("a link");
        assert_eq!(of(&laid.tree, Check::Whole), Err(CHANGED));
    }

    #[test]
    fn outside_a_workspace_a_git_directory_kept_elsewhere_is_a_persons_own_layout() {
        // `git clone --separate-git-dir`: a project's top, or a scratch checkout.
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        let store = root.join("project.gitdir");
        let top = root.join("project");
        std::fs::create_dir_all(&store).expect("the git directory");
        std::fs::create_dir_all(top.join("docs")).expect("the project");
        mark_a_project(&top);
        point(&top, &store);
        let linked = Link::Linked {
            top: top.clone(),
            git_dir: store.clone(),
        };
        assert_eq!(of(&top, Check::Whole), Ok(linked.clone()));
        assert_eq!(of(&top.join("docs"), Check::Whole), Ok(linked));
        // But never one inside the folder itself, which whoever works in it writes.
        let inside = top.join("docs/store");
        std::fs::create_dir_all(&inside).expect("a folder");
        point(&top, &inside);
        assert_eq!(of(&top, Check::Whole), Err(CHANGED));
        point(&top, &store);
        // The same file below a workspace of that project is not followed.
        let clone = top.join("workspaces/alpha/thing");
        std::fs::create_dir_all(&clone).expect("a folder in a workspace");
        point(&clone, &store);
        assert_eq!(of(&clone, Check::Whole), Err(CHANGED));
        let workspace = top.join("workspaces/alpha");
        point(&workspace, &store);
        assert_eq!(of(&workspace, Check::Whole), Err(CHANGED));

        // A whole git directory kept there is said to be one, and still not followed.
        whole_git_directory(&store);
        point(&clone, &store);
        assert_eq!(of(&clone, Check::Whole), Err(ELSEWHERE));
        assert!(ELSEWHERE.contains("--separate-git-dir"));

        let p = |dir: &Path| dir == Path::new("/p");
        let below = |path: &str| below_a_workspace_of(Path::new(path), &p);
        assert!(below("/p/workspaces/alpha"));
        assert!(below("/p/workspaces/alpha/thing/vendor"));
        assert!(!below("/p/workspaces"));
        assert!(!below("/p"));
        assert!(!below("/tmp/x-workspaces-y/clone"));
        // A folder named `workspaces` is a project's only where a project holds it (#1476).
        assert!(!below("/q/workspaces/alpha/thing"));
        assert!(below("/p/workspaces/alpha/q/workspaces/beta"));
    }

    #[test]
    fn each_sentence_of_the_check_is_known_again_where_a_call_wrote_it() {
        for sentence in [CHANGED, MOVED, GONE, ELSEWHERE] {
            assert_eq!(sentence_in(&format!("{sentence}\n")), Some(sentence));
        }
        assert_eq!(sentence_in("fatal: not a git repository"), None);
        assert_eq!(sentence_in(""), None);
    }

    #[test]
    fn a_folder_named_workspaces_that_no_project_holds_keeps_its_owners_layout() {
        // #1476: a project kept under a folder of that name, and a scratch checkout below one,
        // are a person's own layout, as anywhere outside a project's workspaces.
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        let top = root.join("workspaces/mine/project");
        std::fs::create_dir_all(top.join("docs")).expect("the project");
        mark_a_project(&top);
        let store = root.join("project.gitdir");
        whole_git_directory(&store);
        point(&top, &store);
        let linked = Link::Linked {
            top: top.clone(),
            git_dir: store.clone(),
        };
        assert_eq!(of(&top, Check::Whole), Ok(linked.clone()));
        assert_eq!(of(&top.join("docs"), Check::Whole), Ok(linked));
        // That project's own workspaces are held, wherever the project is kept.
        let clone = top.join("workspaces/alpha/thing");
        std::fs::create_dir_all(&clone).expect("a clone's folder");
        point(&clone, &store);
        assert_eq!(of(&clone, Check::Whole), Err(ELSEWHERE));
        // A checkout below a `workspaces` folder no project holds.
        let scratch = root.join("other/workspaces/alpha/thing");
        std::fs::create_dir_all(&scratch).expect("a scratch checkout");
        point(&scratch, &store);
        assert!(matches!(
            of(&scratch, Check::Whole),
            Ok(Link::Linked { .. })
        ));
    }

    #[test]
    fn a_submodule_s_link_into_its_superproject_is_read() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        let module = root.join("super/.git/modules/lib");
        let tree = root.join("super/lib");
        std::fs::create_dir_all(&module).expect("the module");
        std::fs::create_dir_all(&tree).expect("the submodule");
        std::fs::write(tree.join(".git"), "gitdir: ../.git/modules/lib\n").expect("a link");
        assert_eq!(
            of(&tree, Check::Whole),
            Ok(Link::Linked {
                top: tree.clone(),
                git_dir: module
            })
        );
        // The folder that holds the modules is not one, where that matters: in a workspace.
        mark_a_project(&root);
        let inside = root.join("workspaces/alpha/super");
        std::fs::create_dir_all(inside.join(".git/modules/lib")).expect("the module");
        std::fs::create_dir_all(inside.join("lib")).expect("the submodule");
        std::fs::write(inside.join("lib/.git"), "gitdir: ../.git/modules/lib\n").expect("a link");
        assert!(matches!(
            of(&inside.join("lib"), Check::Whole),
            Ok(Link::Linked { .. })
        ));
        std::fs::write(inside.join("lib/.git"), "gitdir: ../.git/modules\n").expect("a link");
        assert_eq!(of(&inside.join("lib"), Check::Whole), Err(CHANGED));
    }

    #[test]
    fn a_worktree_outside_purlis_s_layout_is_held_to_the_clone_its_link_names() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let root = std::fs::canonicalize(dir.path()).expect("resolves");
        mark_a_project(&root);
        let admin = root.join("elsewhere/.git/worktrees/loose");
        let tree = root.join("workspaces/alpha/loose");
        std::fs::create_dir_all(&admin).expect("the git directory");
        std::fs::create_dir_all(&tree).expect("the worktree");
        std::fs::write(admin.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(
            admin.join("gitdir"),
            format!("{}\n", tree.join(".git").display()),
        )
        .expect("gitdir");
        point(&tree, &admin);
        assert_eq!(
            of(&tree, Check::Whole),
            Ok(Link::Linked {
                top: tree.clone(),
                git_dir: admin
            })
        );
        assert_eq!(cut_from(&tree), None);
        assert_eq!(
            cut_from(&root.join("workspaces/alpha/.worktrees/thing/piece")),
            Some(root.join("workspaces/alpha/thing"))
        );
    }
}
