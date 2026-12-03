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
    let mut tree = Walk::new(&outputs, &[], depth);
    tree.root(folder)?;
    Ok(digest(&tree.lines))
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
        let read = above.stat(name)?;
        if read.kind != EntryKind::Folder {
            return Err(io::Error::other(format!(
                "{} is not a folder",
                root.display()
            )));
        }
        let top = opened(&above, name, &read)?;
        self.root_dev = read.dev;
        self.line(&json!({"root": {"dev": read.dev, "ino": read.ino}}));
        // A disk mounted at the folder itself is on another device than the folder it is in:
        // named, and never walked into, as a mount below it is not.
        if read.dev != above.identity()?.0 {
            self.mounted = Some(root.to_path_buf());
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

/// A kind, as a line spells it.
fn kind(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Folder => "d",
        EntryKind::File => "f",
        EntryKind::Link => "l",
        EntryKind::Other => "o",
    }
}
