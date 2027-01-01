// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A folder's manifest** (A3b.1, #8157, R-109, design §3.4 *The manifest*, C8): what a branch
//! folder and its git record hold, read by a plain walk, so that after its judge the only check
//! that it is unchanged is a walk with no git (R-100). Nothing here starts a process.
//!
//! The walk goes by directory handle ([`HeldDirectory`]): every folder is opened through the
//! descriptor of the one above it, `O_NOFOLLOW`, and every entry is read `AT_SYMLINK_NOFOLLOW`,
//! so a link is recorded as itself and never followed. It records, one line each:
//!
//! - the folder's root by its device and inode only (not its change time, which a rename moves);
//! - every entry below it, apart from its build outputs ([`crate::measure::build_outputs`],
//!   R-008): its relative path, kind, size, inode, and change and modification times in ns;
//! - each build output by its own device and inode only, since what is inside it is disposable;
//! - the git record `<clone>/.git/worktrees/<id>/`, its root by device and inode, and below it
//!   the same way as the checkout, apart from `index`, `index.lock` and `locked`, which
//!   `git status` and git's registration lock write.
//!
//! It yields two digests, `tree` (the checkout) and `record` (git's record), and the checkout's
//! entry count. **Every doubt is an error** (fail closed): an entry that cannot be read, a name
//! that is not UTF-8, a folder that is not the one just read when it is opened (swapped between
//! the read and the open). A folder on another device than the root's is a mount point: it is
//! recorded, never walked into, and named in [`Manifest::mounted`], which is how the `Mounts`
//! seam reads mounts off Linux ([`super::mounts`]). So is the root itself, where it is on another
//! device than the folder it is in.

use std::io;
use std::path::{Path, PathBuf};

use purlis_same_user::{EntryKind, HeldDirectory, Stat};
use serde_json::json;

/// What git writes in its record of a folder that says nothing of the folder: the index
/// (`git status` replaces it), the index's lock, and the registration's lock (step 7).
/// `locked` is left out of the record's digest because step 7 writes it; A3b.2 stats
/// `<record>/locked` after M1.
const NOT_IN_THE_RECORD: [&str; 3] = ["index", "index.lock", "locked"];

/// **A manifest** (see the module).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// `sha256:<hex>` of [`Manifest::tree_lines`].
    pub tree: String,
    /// `sha256:<hex>` of the git record's lines.
    pub record: String,
    /// How many entries below the folder's root the checkout's walk found.
    pub entries: u64,
    /// The checkout's lines, as they are kept at step 8 (`<state>/trash/<mark>.manifest`):
    /// [`bound`] checks them against `tree`.
    pub tree_lines: Vec<u8>,
    /// The root, where it is on another device than the folder it is in; else the first folder
    /// below it on another device than its own, where one is.
    pub mounted: Option<PathBuf>,
    /// The build outputs, relative to the folder: a later walk reads them from here, with no git.
    outputs: Vec<String>,
    /// The deepest the walk read: a later walk reads no deeper.
    depth: usize,
}

impl Manifest {
    /// Whether `other` found what this found: both digests and the count.
    pub fn same(&self, other: &Manifest) -> bool {
        self.tree == other.tree && self.record == other.record && self.entries == other.entries
    }

    /// The build outputs it read by identity only, relative to the folder.
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }
}

/// **Takes the manifest of `folder`**, whose git record is `record`, reading each of `outputs`
/// (paths relative to the folder) by its device and inode only, and no folder more than `depth`
/// below the root. `Err` on any doubt, a folder held deeper among them.
///
/// An output counts only while it is one now ([`crate::piececmd::regenerated`]: by what it
/// holds and what is beside it, and no repository inside it), read here from the disk with no
/// git: one that is not is walked whole, as any folder is. So a later walk ([`again`]) of a
/// folder where a notes file was written in `logs/`, or a `.git` under `target/`, differs.
pub fn take(
    folder: &Path,
    record: &Path,
    outputs: Vec<String>,
    depth: usize,
) -> io::Result<Manifest> {
    let mut outputs: Vec<String> = outputs
        .into_iter()
        .map(|path| path.trim_end_matches('/').to_owned())
        .filter(|path| !path.is_empty())
        .filter(|path| crate::piececmd::regenerated(folder, &format!("{path}/")))
        .collect();
    outputs.sort();
    outputs.dedup();
    let mut tree = Walk::new(&outputs, &[], depth);
    tree.root(folder)?;
    let mut git = Walk::new(&[], &NOT_IN_THE_RECORD, depth);
    git.root(record)?;
    if let Some(at) = git.mounted {
        return Err(io::Error::other(format!(
            "another disk is mounted in git's record of the folder, at {}",
            at.display()
        )));
    }
    Ok(Manifest {
        tree: digest(&tree.lines),
        record: digest(&git.lines),
        entries: tree.entries,
        mounted: tree.mounted,
        tree_lines: tree.lines,
        outputs,
        depth,
    })
}

/// **The same folder walked again** with `m0`'s build outputs, each counted again only while it
/// is one now (see [`take`]): no git is asked which they are, so a comparison with `m0` starts
/// no process (R-100). Every comparison with a manifest goes through here, the one before the
/// move and those after it (steps 11 and A4.1's), so each sees an output that stopped being one.
pub fn again(folder: &Path, record: &Path, m0: &Manifest) -> io::Result<Manifest> {
    take(folder, record, m0.outputs.clone(), m0.depth)
}

/// **The checkout alone walked again**, against the tree manifest `kept` (step 8's lines, as
/// `<mark>.manifest` keeps them): its build outputs read back from its `out` lines, each counted
/// again only while it is one now, as [`again`] counts them, and no folder more than `depth`
/// below the root. The `tree` digest of what is there: what the deleter compares an entry with,
/// once step 12 has cleared git's record (A3b.2, A4.1).
pub fn tree_again(folder: &Path, kept: &[u8], depth: usize) -> io::Result<String> {
    let outputs = outputs_of(folder, kept)?;
    let mut tree = Walk::new(&outputs, &[], depth);
    tree.root(folder)?;
    Ok(digest(&tree.lines))
}

/// **[`tree_again`], from a held folder** (A4.1, R-144): the folder `name` in `above`, walked
/// through `above`'s descriptor, each part `O_NOFOLLOW`, never by a path. What the deleting child
/// compares a trash entry with: the path it was handed is never followed. Whether a kept output
/// is one still is read where the held walk names it, a read only: a wrong answer walks the
/// output whole, which differs, and keeps the entry.
pub fn tree_held(
    above: HeldDirectory,
    name: &str,
    kept: &[u8],
    depth: usize,
) -> io::Result<String> {
    Ok(digest(&walked(above, name, kept, depth)?))
}

/// **[`tree_held`]'s walk itself**: its lines, as a manifest keeps them. With nothing in `kept`
/// every folder is walked whole.
pub(super) fn walked(
    above: HeldDirectory,
    name: &str,
    kept: &[u8],
    depth: usize,
) -> io::Result<Vec<u8>> {
    let outputs = outputs_of(&above.path().join(name), kept)?;
    let mut tree = Walk::new(&outputs, &[], depth);
    tree.root_in(above, name)?;
    Ok(tree.lines)
}

/// **The digest of git's record of `piece` now**, `<git_dir>/worktrees/<piece>`, as [`take`]'s
/// `record` is made, and reached through no link.
pub(super) fn record_of(git_dir: &Path, piece: &str, depth: usize) -> io::Result<String> {
    let above = HeldDirectory::open_below(git_dir, Path::new("worktrees"))?;
    let mut git = Walk::new(&[], &NOT_IN_THE_RECORD, depth);
    git.root_in(above, piece)?;
    Ok(digest(&git.lines))
}

/// The folder a walk's lines are of, by its device and inode: its first line.
pub(super) fn root_of(lines: &[u8]) -> Option<(u64, u64)> {
    let first = lines.split(|b| *b == b'\n').next()?;
    let read: serde_json::Value = serde_json::from_slice(first).ok()?;
    let root = read.get("root")?;
    Some((root.get("dev")?.as_u64()?, root.get("ino")?.as_u64()?))
}

/// **What differs between the manifest `kept` and the walk `now`** (M4, R-125), by path, in order:
/// each entry added, changed or, unless `begun` (a delete of it began, and took what is missing),
/// gone. A folder is named only where nothing below it is. A file with several names is judged
/// without its change time, as [`remainder_held`] judges one.
pub(super) fn differences(kept: &[u8], now: &[u8], begun: bool) -> io::Result<Vec<String>> {
    let (was, is) = (kept_lines(kept)?, kept_lines(now)?);
    let linked = linked_in(&was);
    let mut differ: std::collections::BTreeSet<&str> = is
        .iter()
        .filter(|(path, line)| !was.get(*path).is_some_and(|was| same(was, line, &linked)))
        .map(|(path, _)| path.as_str())
        .collect();
    if !begun {
        differ.extend(
            was.keys()
                .filter(|path| !is.contains_key(*path))
                .map(String::as_str),
        );
    }
    let above: std::collections::HashSet<&str> = differ
        .iter()
        .flat_map(|path| path.match_indices('/').map(|(at, _)| &path[..at]))
        .collect();
    Ok(differ
        .iter()
        .filter(|path| !above.contains(*path))
        .map(|path| (*path).to_owned())
        .collect())
}

/// Whether an entry is as it was: a folder by its kind and inode, since what is in it moves its
/// times and is judged by itself.
fn same(was: &KeptLine, is: &KeptLine, linked: &std::collections::HashSet<u64>) -> bool {
    match (was, is) {
        (
            KeptLine::Entry {
                kind,
                size,
                ino,
                ctime,
                mtime,
            },
            KeptLine::Entry {
                kind: kind_now,
                size: size_now,
                ino: ino_now,
                ctime: ctime_now,
                mtime: mtime_now,
            },
        ) => {
            (kind, ino) == (kind_now, ino_now)
                && (kind == "d"
                    || ((size, mtime) == (size_now, mtime_now)
                        && (ctime == ctime_now || linked.contains(ino))))
        }
        _ => was == is,
    }
}

/// The inodes of the files `lines` name more than once.
fn linked_in(
    lines: &std::collections::HashMap<String, KeptLine>,
) -> std::collections::HashSet<u64> {
    let mut seen = std::collections::HashSet::new();
    lines
        .values()
        .filter_map(|line| match line {
            KeptLine::Entry { kind, ino, .. } if kind == "f" => Some(*ino),
            _ => None,
        })
        .filter(|ino| !seen.insert(*ino))
        .collect()
}

/// The build outputs a kept manifest's `out` lines name, each only while it is one now.
fn outputs_of(folder: &Path, kept: &[u8]) -> io::Result<Vec<String>> {
    let mut outputs: Vec<String> = Vec::new();
    for line in kept.split(|b| *b == b'\n').filter(|line| !line.is_empty()) {
        let read: serde_json::Value = serde_json::from_slice(line)
            .map_err(|why| io::Error::new(io::ErrorKind::InvalidData, why))?;
        if read.get("out").is_some()
            && let Some(path) = read.get("p").and_then(serde_json::Value::as_str)
            && crate::piececmd::regenerated(folder, &format!("{path}/"))
        {
            outputs.push(path.to_owned());
        }
    }
    Ok(outputs)
}

/// `sha256:<hex>` of `bytes`.
pub fn digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let sum = sha2::Sha256::digest(bytes);
    let mut out = String::with_capacity(7 + 64);
    out.push_str("sha256:");
    for byte in sum {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// **A kept manifest that is not the one its digest names** (R-110): changed since step 8.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the kept manifest does not match its digest {expected}")]
pub struct Tampered {
    pub expected: String,
}

/// **Whether the kept manifest `kept` is the one the digest `tree` names** (R-110).
pub fn bound(kept: &[u8], tree: &str) -> Result<(), Tampered> {
    if digest(kept) == tree {
        Ok(())
    } else {
        Err(Tampered {
            expected: tree.to_owned(),
        })
    }
}

/// One walk's state: its lines, its count, and the root's device.
struct Walk<'a> {
    /// Paths relative to the root read by identity only.
    outputs: &'a [String],
    /// Names directly below the root left out.
    skip_at_top: &'a [&'a str],
    /// The most folders below the root it opens, one inside another: its open handles.
    depth: usize,
    lines: Vec<u8>,
    entries: u64,
    root_dev: u64,
    mounted: Option<PathBuf>,
}

/// A folder being read: its handle, its path below the root, its names, and the next to read.
struct Open {
    dir: HeldDirectory,
    prefix: String,
    names: Vec<String>,
    next: usize,
}

impl<'a> Walk<'a> {
    fn new(outputs: &'a [String], skip_at_top: &'a [&'a str], depth: usize) -> Self {
        Walk {
            outputs,
            skip_at_top,
            depth,
            lines: Vec::new(),
            entries: 0,
            root_dev: 0,
            mounted: None,
        }
    }

    /// Walks `root`: its own identity, then everything below it.
    fn root(&mut self, root: &Path) -> io::Result<()> {
        let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
            return Err(io::Error::other(format!(
                "{} names no folder purlis walks",
                root.display()
            )));
        };
        let name = name.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "the folder's name is not UTF-8")
        })?;
        let above = HeldDirectory::open_below(parent, Path::new(""))?;
        self.root_in(above, name)
    }

    /// Walks the folder `name` in the held folder `above`: its own identity, then everything
    /// below it, every part reached through `above`'s descriptor and never by a path.
    fn root_in(&mut self, above: HeldDirectory, name: &str) -> io::Result<()> {
        crate::forklock::counting::note_a_manifest_walk();
        let read = above.stat(name)?;
        if read.kind != EntryKind::Folder {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                above.path().join(name).display()
            )));
        }
        let top = opened(&above, name, &read)?;
        self.root_dev = read.dev;
        self.line(&json!({"root": {"dev": read.dev, "ino": read.ino}}));
        // A disk mounted at the folder itself is on another device than the folder it is in:
        // named, and never walked into, as a mount below it is not.
        if read.dev != above.identity()?.0 {
            self.mounted = Some(above.path().join(name));
            return Ok(());
        }
        drop(above);
        self.below(top)
    }

    /// Everything below `top`, in name order, each folder before what is in it: by a stack of
    /// open folders, never deeper than [`Walk::depth`], so a deep tree neither overflows the
    /// stack nor holds more handles than that.
    fn below(&mut self, top: HeldDirectory) -> io::Result<()> {
        let names = top.names()?;
        let mut open = vec![Open {
            dir: top,
            prefix: String::new(),
            names,
            next: 0,
        }];
        while let Some(at) = open.last_mut() {
            let Some(name) = at.names.get(at.next).cloned() else {
                open.pop();
                continue;
            };
            at.next += 1;
            if at.prefix.is_empty() && self.skip_at_top.contains(&name.as_str()) {
                continue;
            }
            let rel = if at.prefix.is_empty() {
                name.clone()
            } else {
                format!("{}/{name}", at.prefix)
            };
            let read = at.dir.stat(&name)?;
            self.entries += 1;
            if self.outputs.contains(&rel) {
                self.line(&json!({"p": rel, "out": {"dev": read.dev, "ino": read.ino}}));
                continue;
            }
            let mut line = json!({
                "p": rel,
                "k": kind(read.kind),
                "s": read.size,
                "i": read.ino,
                "c": read.ctime_ns.to_string(),
                "m": read.mtime_ns.to_string(),
            });
            if read.kind != EntryKind::Folder {
                self.line(&line);
                continue;
            }
            if read.dev != self.root_dev {
                // Another disk: recorded by its device, never walked into.
                line["dev"] = json!(read.dev);
                self.line(&line);
                if self.mounted.is_none() {
                    self.mounted = Some(at.dir.path().join(&name));
                }
                continue;
            }
            self.line(&line);
            if open.len() >= self.depth {
                return Err(io::Error::other(format!(
                    "it holds folders more than {} deep, which purlis does not read",
                    self.depth
                )));
            }
            let at = open.last().expect("the folder just read");
            let inside = opened(&at.dir, &name, &read)?;
            let names = inside.names()?;
            open.push(Open {
                dir: inside,
                prefix: rel,
                names,
                next: 0,
            });
        }
        Ok(())
    }

    fn line(&mut self, value: &serde_json::Value) {
        self.lines.extend_from_slice(value.to_string().as_bytes());
        self.lines.push(b'\n');
    }
}

/// **One kept line**, as the remainder rule reads it (A4.1, R-144).
#[derive(Debug, Clone, PartialEq, Eq)]
enum KeptLine {
    /// A build output, by its device and inode only.
    Output { dev: u64, ino: u64 },
    /// Anything else: its kind, size, inode and two times.
    Entry {
        kind: String,
        size: u64,
        ino: u64,
        ctime: String,
        mtime: String,
    },
}

/// The kept manifest's lines below the root, by their relative path.
fn kept_lines(kept: &[u8]) -> io::Result<std::collections::HashMap<String, KeptLine>> {
    let unread = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    let mut lines = std::collections::HashMap::new();
    for line in kept.split(|b| *b == b'\n').filter(|line| !line.is_empty()) {
        let read: serde_json::Value =
            serde_json::from_slice(line).map_err(|why| unread(why.to_string()))?;
        if read.get("root").is_some() {
            continue;
        }
        let path = read
            .get("p")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| unread("a kept line names no path".to_owned()))?;
        let number = |value: Option<&serde_json::Value>| {
            value
                .and_then(serde_json::Value::as_u64)
                .ok_or_else(|| unread(format!("the kept line of {path} is not whole")))
        };
        let text = |key: &str| {
            read.get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| unread(format!("the kept line of {path} is not whole")))
        };
        let kept = match read.get("out") {
            Some(out) => KeptLine::Output {
                dev: number(out.get("dev"))?,
                ino: number(out.get("ino"))?,
            },
            None => KeptLine::Entry {
                kind: text("k")?,
                size: number(read.get("s"))?,
                ino: number(read.get("i"))?,
                ctime: text("c")?,
                mtime: text("m")?,
            },
        };
        lines.insert(path.to_owned(), kept);
    }
    Ok(lines)
}

/// **The remainder rule** (A4.1, R-144, design §3.5 *Deletion* 4): what is left of the folder
/// `name` in `above` after an earlier deleter began, judged against the kept manifest `kept`:
/// every entry still there is in it; every remaining file, link or other is unchanged, a file
/// with more than one name, now or in the manifest, without its change time, which an unlink
/// of another name moves; a
/// remaining folder by its kind and inode only, since a delete moves its times; a build output
/// by its identity, never walked into. A missing entry is not a difference. Walked through held
/// descriptors, `O_NOFOLLOW`, no deeper than `depth`, never into another device. `Err` names the
/// first difference, or a doubt, either of which keeps the entry.
pub fn remainder_held(
    above: HeldDirectory,
    name: &str,
    kept: &[u8],
    depth: usize,
) -> io::Result<()> {
    let lines = kept_lines(kept)?;
    // A file judged under more than one name: an unlink of another moves its change time, and
    // it may have one name left by now.
    let linked = linked_in(&lines);
    let read = above.stat(name)?;
    if read.kind != EntryKind::Folder {
        return Err(io::Error::other(format!(
            "{} is not a folder",
            above.path().join(name).display()
        )));
    }
    let top = opened(&above, name, &read)?;
    let root_dev = read.dev;
    drop(above);
    let names = top.names()?;
    let mut open = vec![Open {
        dir: top,
        prefix: String::new(),
        names,
        next: 0,
    }];
    while let Some(at) = open.last_mut() {
        let Some(name) = at.names.get(at.next).cloned() else {
            open.pop();
            continue;
        };
        at.next += 1;
        let rel = if at.prefix.is_empty() {
            name.clone()
        } else {
            format!("{}/{name}", at.prefix)
        };
        let differs = |why: &str| io::Error::other(format!("{rel} {why} since it was judged"));
        // A name the walk listed and that is gone now is a missing entry: no difference.
        let read = match at.dir.stat(&name) {
            Err(why) if why.kind() == io::ErrorKind::NotFound => continue,
            read => read?,
        };
        let Some(line) = lines.get(&rel) else {
            return Err(io::Error::other(format!(
                "{rel} is not in its manifest: it was added since it was judged"
            )));
        };
        match line {
            KeptLine::Output { dev, ino } => {
                if (read.dev, read.ino) != (*dev, *ino) {
                    return Err(differs("is another folder"));
                }
            }
            KeptLine::Entry {
                kind: was,
                size,
                ino,
                ctime,
                mtime,
            } => {
                if kind(read.kind) != was || read.ino != *ino {
                    return Err(differs("is another entry"));
                }
                if read.kind == EntryKind::Folder {
                    if read.dev != root_dev {
                        return Err(io::Error::other(format!(
                            "another disk is mounted at {rel}, which purlis does not enter"
                        )));
                    }
                    if open.len() >= depth {
                        return Err(io::Error::other(format!(
                            "it holds folders more than {depth} deep, which purlis does not read"
                        )));
                    }
                    let at = open.last().expect("the folder just read");
                    let inside = opened(&at.dir, &name, &read)?;
                    let names = inside.names()?;
                    open.push(Open {
                        dir: inside,
                        prefix: rel,
                        names,
                        next: 0,
                    });
                    continue;
                }
                let many = read.links > 1 || linked.contains(&read.ino);
                let ctime_moved = read.ctime_ns.to_string() != *ctime && !many;
                if read.size != *size || read.mtime_ns.to_string() != *mtime || ctime_moved {
                    return Err(differs("changed"));
                }
            }
        }
    }
    Ok(())
}

/// The folder `name` in `dir`, opened, and checked to be the one `read` found: a folder swapped
/// between the read and the open is an error, as a change is.
fn opened(dir: &HeldDirectory, name: &str, read: &Stat) -> io::Result<HeldDirectory> {
    let held = dir.open_dir(name)?;
    if held.identity()? != (read.dev, read.ino) {
        return Err(io::Error::other(format!(
            "{} changed while purlis read it",
            dir.path().join(name).display()
        )));
    }
    Ok(held)
}

/// **The kept manifest, as each unlink of an in-place delete is checked against it** (A4.1,
/// the #8881 review): what may go, by its path below the root.
pub(crate) struct KeptIndex {
    lines: std::collections::HashMap<String, KeptLine>,
    /// File inodes judged under more than one name, whose change time an unlink moves.
    linked: std::collections::HashSet<u64>,
}

impl KeptIndex {
    /// The index of the kept manifest `kept`.
    pub(crate) fn read(kept: &[u8]) -> io::Result<Self> {
        let lines = kept_lines(kept)?;
        let linked = linked_in(&lines);
        Ok(Self { lines, linked })
    }

    /// Whether `read`, at `rel` below the root, is what was judged there: `Ok(true)` for a
    /// build output, which goes whole and is not looked into; `Ok(false)` for any other entry
    /// as it was judged (a folder by its kind and inode, anything else also by its size and
    /// modification time, and its change time unless it has more than one name); `Err` for
    /// anything added or changed since.
    pub(crate) fn allows(&self, rel: &str, read: &Stat) -> io::Result<bool> {
        let differs = |why: &str| io::Error::other(format!("{rel} {why} since it was judged"));
        match self.lines.get(rel) {
            None => Err(differs("was added")),
            Some(KeptLine::Output { dev, ino }) => {
                if (read.dev, read.ino) == (*dev, *ino) {
                    Ok(true)
                } else {
                    Err(differs("is another folder"))
                }
            }
            Some(KeptLine::Entry {
                kind: was,
                size,
                ino,
                ctime,
                mtime,
            }) => {
                if kind(read.kind) != was || read.ino != *ino {
                    return Err(differs("is another entry"));
                }
                if read.kind == EntryKind::Folder {
                    return Ok(false);
                }
                let many = read.links > 1 || self.linked.contains(&read.ino);
                let ctime_moved = read.ctime_ns.to_string() != *ctime && !many;
                if read.size != *size || read.mtime_ns.to_string() != *mtime || ctime_moved {
                    return Err(differs("changed"));
                }
                Ok(false)
            }
        }
    }
}

/// A kind, as a line spells it.
fn kind(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Folder => "d",
        EntryKind::File => "f",
        EntryKind::Link => "l",
        EntryKind::Other => "o",
    }
}
