// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How big a branch folder is, and how much of it is build outputs** (D1, design §5.1-§5.3).
//!
//! - **What a build output is** ([`build_outputs`], [`build_outputs_in`]): the ignored folders
//!   [`crate::piececmd::regenerated`] passes, at any depth (`app/node_modules`,
//!   `app/src-tauri/target`), each with its [`Kind`]. `.claude/.cc-writes` passes it too, and is
//!   listed as [`Kind::Harness`]: seen by the figures, never cleared, never in "can go".
//! - **The seams** ([`Measure`], [`Volume`]). The real ones are the app's (`measure.rs` in the app
//!   host): `du` through [`du::walk`] and the disk through [`volume::free`]. The fakes
//!   ([`WalkingMeasure`], [`FixedVolume`]) are behind `e2e-clock`, which `test-support` implies.
//! - **One walk per folder** ([`du`]): one `du -kxP -d <depth>` reads the folder's and each build
//!   output's figure, so a measure starts no git and one program.
//! - **The sizes file** ([`sizes`]): the last figures per folder, kept on disk so a restart shows
//!   them before any `du`.
//!
//! **The figures are upper bounds** (R-247, D5.8, D5.10). `du` counts each inode once per run, so
//! a hard link inside one folder counts once; an APFS clone counts in full, and a hard link once
//! in each folder it appears in. No string calls a figure exact, and there is no private-size
//! helper (D22.3).

use std::io;
use std::path::{Path, PathBuf};

pub mod disks;
pub mod du;
pub mod queue;
pub mod sizes;
pub mod volume;
pub mod worker;

#[cfg(test)]
mod tests;

/// **What kind of build output a folder is**, by its last name and the build beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Cargo's `target/`, beside a `Cargo.toml`: what D3.3's pressure rule clears.
    Target,
    /// `node_modules/`, beside a `package.json` (or holding only Vite's cache).
    NodeModules,
    /// `dist/`, beside a `package.json`.
    Dist,
    /// `.claude/.cc-writes`, the harness's own bookkeeping, which a sandboxed chat cannot even
    /// delete: listed so the figures can see it, **never cleared and never in "can go"**.
    Harness,
    /// Every other folder `regenerated` passes (`.vite/`, `__pycache__/`, `.astro/`, `logs/`,
    /// Tauri's generated schemas).
    Other,
}

impl Kind {
    /// The kind of `path`, an ignored folder as git names it (`app/src-tauri/target/`), that
    /// `regenerated` passed.
    fn of(path: &str) -> Kind {
        let dir = path.trim_end_matches('/');
        if dir == HARNESS || dir.ends_with(&format!("/{HARNESS}")) {
            return Kind::Harness;
        }
        match dir.rsplit('/').next().unwrap_or(dir) {
            "target" => Kind::Target,
            "node_modules" => Kind::NodeModules,
            "dist" => Kind::Dist,
            _ => Kind::Other,
        }
    }

    /// Whether purlis may ever clear a build output of this kind: every kind but
    /// [`Kind::Harness`].
    pub fn clears(self) -> bool {
        self != Kind::Harness
    }

    /// Whether a build output of this kind counts toward "can go": as [`Kind::clears`].
    pub fn can_go(self) -> bool {
        self.clears()
    }
}

/// The harness's folder, by the end of its path.
pub(crate) const HARNESS: &str = ".claude/.cc-writes";

/// **The build outputs of `piece`** (R-008, R-233): its ignored folders that
/// [`crate::piececmd::regenerated`] passes, at any depth, each by its path and [`Kind`], in git's
/// order.
///
/// It reads the folder's `git status --ignored` itself, as
/// [`crate::worktree::standing::at_risk`] reads it ([`crate::worktree::standing::ignored`]): one
/// `git status`, after the clone's check. A reader that already holds that reading, as the sweep does, hands it to
/// [`build_outputs_in`] and starts none.
pub fn build_outputs(
    plane: &Path,
    ws: &str,
    repo: &str,
    piece: &str,
) -> Result<Vec<(PathBuf, Kind)>, String> {
    let folder =
        crate::worktree::path_for(plane, ws, repo, piece).map_err(|why| why.to_string())?;
    let ignored = crate::worktree::standing::ignored(plane, ws, repo, piece)
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("{repo} · {piece} is not there"))?
        .ok_or_else(|| format!("git would not say which files it ignores in {repo} · {piece}"))?;
    Ok(build_outputs_in(&folder, &ignored))
}

/// **The build outputs among `ignored`**, the paths git ignores in `folder` as
/// `git status --porcelain --ignored=matching` names them: no git starts.
pub fn build_outputs_in(folder: &Path, ignored: &[String]) -> Vec<(PathBuf, Kind)> {
    ignored
        .iter()
        .filter(|path| crate::piececmd::regenerated(folder, path))
        .map(|path| (folder.join(path.trim_end_matches('/')), Kind::of(path)))
        .collect()
}

/// **Where `folder` is, and its build outputs among `ignored`**, the sweep's own reading of it
/// ([`crate::sweep::Swept::ignored`]): no git starts. `None` where it names no folder purlis
/// could hold.
pub fn outputs(
    plane: &Path,
    folder: &crate::sweep::Folder,
    ignored: &[String],
) -> Option<(PathBuf, Vec<(PathBuf, Kind)>)> {
    let path = crate::worktree::path_for(plane, &folder.ws, &folder.repo, &folder.piece).ok()?;
    let outputs = build_outputs_in(&path, ignored);
    Some((path, outputs))
}

/// **How big some paths of one folder are, in KiB, from one walk** (R-243, design §5.4).
///
/// `paths[0]` is the folder; the rest are inside it. The answer has one figure per path, in
/// their order, and `None` for a path that was not measured. The real one is the app's, over
/// [`du::walk`]; [`WalkingMeasure`] is the test fake.
pub trait Measure: Send + Sync {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>>;
}

/// **How much a filesystem holds free, and its size, in bytes** (R-249, design §5.4), for the
/// filesystem holding `at`. The real one is the app's, over [`volume::free`]; [`FixedVolume`] is
/// the test fake. **Never used for `bytes_freed`** (C56): a Removed line's freed bytes are
/// measured, not read off the disk's free space, which other programs move too.
///
/// **Read per filesystem, never per folder** (R-255): [`Volume::mount`] names the filesystem a
/// folder is on, and [`disks::Disks`] reads each one's free space once per reading.
pub trait Volume: Send + Sync {
    fn free(&self, at: &Path) -> io::Result<(u64, u64)>;
    /// **The filesystem holding `at`**: what two folders on one disk share however they are
    /// reached. The real one reads `lstat` and `statfs` ([`volume::mount`]), so it starts no
    /// process.
    fn mount(&self, at: &Path) -> io::Result<Mount>;
}

/// **A filesystem, as [`Volume::mount`] names it** (R-255): its device, which every folder on
/// it shares however it is reached (a firmlink, a bind mount), and the one name the window
/// shows for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    /// The device: `st_dev`, the same for every path on the filesystem.
    pub device: u64,
    /// Where it is mounted: `statfs`'s `f_mntonname` on macOS (`/System/Volumes/Data`), else
    /// the topmost folder on the device above the path.
    pub name: PathBuf,
}

/// **One folder, measured** (R-244): its whole figure, and each build output's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    /// The folder's whole size in KiB; `None` when it was not measured.
    pub total_kb: Option<u64>,
    /// Each build output, its kind and its size in KiB; `None` when it was not measured.
    pub outputs: Vec<(PathBuf, Kind, Option<u64>)>,
}

impl Measured {
    /// The build outputs' sum in KiB, every kind; `None` while any of them is unmeasured.
    pub fn build_outputs_kb(&self) -> Option<u64> {
        self.sum(|_| true)
    }

    /// What of it can go, in KiB: every kind but [`Kind::Harness`]; `None` while any of those is
    /// unmeasured.
    pub fn can_go_kb(&self) -> Option<u64> {
        self.sum(Kind::can_go)
    }

    /// The checkout's size in KiB: the folder's figure less its build outputs' (D5.12); `None`
    /// while either is unmeasured.
    pub fn checkout_kb(&self) -> Option<u64> {
        Some(self.total_kb?.saturating_sub(self.build_outputs_kb()?))
    }

    fn sum(&self, counted: impl Fn(Kind) -> bool) -> Option<u64> {
        self.outputs
            .iter()
            .filter(|(_, kind, _)| counted(*kind))
            .try_fold(0u64, |sum, (_, _, kb)| Some(sum.saturating_add((*kb)?)))
    }

    /// **Each measured build output's bytes, by its path in `folder`** (#8206): what a clearing
    /// says it freed. One not measured is left out.
    pub fn output_bytes(&self, folder: &Path) -> std::collections::BTreeMap<String, u64> {
        self.outputs
            .iter()
            .filter_map(|(path, _, kb)| {
                let below = path.strip_prefix(folder).ok()?.to_str()?;
                Some((below.to_owned(), (*kb)?.saturating_mul(1024)))
            })
            .collect()
    }

    /// The figures the sizes file keeps, in bytes, as measured at `measured_at` (ms since the
    /// epoch, read from the injected clock).
    pub fn sizes(&self, measured_at: u64) -> sizes::FolderSizes {
        sizes::FolderSizes {
            total: self.total_kb.map(|kb| kb.saturating_mul(1024)),
            build_outputs: self.can_go_kb().map(|kb| kb.saturating_mul(1024)),
            measured_at,
            dirty: false,
        }
    }
}

/// **Measures `folder` and its `outputs` in one walk** of `measure`. It starts no git: the
/// outputs are what [`build_outputs`] or [`build_outputs_in`] already named.
pub fn folder(measure: &dyn Measure, folder: &Path, outputs: &[(PathBuf, Kind)]) -> Measured {
    let mut paths = Vec::with_capacity(outputs.len() + 1);
    paths.push(folder.to_path_buf());
    paths.extend(outputs.iter().map(|(path, _)| path.clone()));
    let mut figures = measure.kb(&paths).into_iter();
    let total_kb = figures.next().flatten();
    Measured {
        total_kb,
        outputs: outputs
            .iter()
            .map(|(path, kind)| (path.clone(), *kind, figures.next().flatten()))
            .collect(),
    }
}

/// **The test `Measure`**: walks each path itself as `du -kxP` does, never following a link and
/// staying on the path's filesystem, counting each file's allocated blocks and each inode once
/// per path. It counts the calls made of it, so a test can say none was.
#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug, Default)]
pub struct WalkingMeasure {
    calls: std::sync::atomic::AtomicUsize,
}

#[cfg(any(test, feature = "e2e-clock"))]
impl WalkingMeasure {
    /// How many times [`Measure::kb`] has been called.
    pub fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Measure for WalkingMeasure {
    fn kb(&self, paths: &[PathBuf]) -> Vec<Option<u64>> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        paths.iter().map(|path| walked_kb(path)).collect()
    }
}

/// What `du -kxP` says of `path`: its allocated bytes, each inode once, rounded up to KiB.
#[cfg(any(test, feature = "e2e-clock"))]
fn walked_kb(path: &Path) -> Option<u64> {
    let top = path.symlink_metadata().ok()?;
    let mut seen = std::collections::HashSet::new();
    let mut bytes = 0u64;
    let mut stack = vec![(path.to_path_buf(), top.clone())];
    while let Some((at, meta)) = stack.pop() {
        if !seen.insert(identity(&meta)) {
            continue;
        }
        bytes = bytes.saturating_add(allocated(&meta));
        if meta.is_dir() && same_device(&meta, &top) {
            // One that cannot be read counts itself and nothing below it, as `du` does.
            for entry in std::fs::read_dir(&at).into_iter().flatten().flatten() {
                if let Ok(meta) = entry.path().symlink_metadata() {
                    stack.push((entry.path(), meta));
                }
            }
        }
    }
    Some(bytes.div_ceil(1024))
}

#[cfg(all(any(test, feature = "e2e-clock"), unix))]
fn identity(meta: &std::fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino())
}

#[cfg(all(any(test, feature = "e2e-clock"), not(unix)))]
fn identity(_: &std::fs::Metadata) -> (u64, u64) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    (0, NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst))
}

#[cfg(all(any(test, feature = "e2e-clock"), unix))]
fn allocated(meta: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    meta.blocks().saturating_mul(512)
}

#[cfg(all(any(test, feature = "e2e-clock"), not(unix)))]
fn allocated(meta: &std::fs::Metadata) -> u64 {
    meta.len()
}

#[cfg(all(any(test, feature = "e2e-clock"), unix))]
fn same_device(meta: &std::fs::Metadata, top: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.dev() == top.dev()
}

#[cfg(all(any(test, feature = "e2e-clock"), not(unix)))]
fn same_device(_: &std::fs::Metadata, _: &std::fs::Metadata) -> bool {
    true
}

/// **The test `Volume`**: answers the free space and size it was given, for every path, so a
/// test can meet 50 GB and 15 GB without a disk that size.
#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug)]
pub struct FixedVolume {
    figures: std::sync::Mutex<(u64, u64)>,
}

#[cfg(any(test, feature = "e2e-clock"))]
impl FixedVolume {
    /// A volume with `free` of `size` bytes free.
    pub fn new(free: u64, size: u64) -> FixedVolume {
        FixedVolume {
            figures: std::sync::Mutex::new((free, size)),
        }
    }

    /// Sets the free bytes it answers from now on.
    pub fn set_free(&self, free: u64) {
        self.figures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0 = free;
    }
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Volume for FixedVolume {
    fn free(&self, _: &Path) -> io::Result<(u64, u64)> {
        Ok(*self
            .figures
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// One disk: every path is on the filesystem mounted at `/`.
    fn mount(&self, _: &Path) -> io::Result<Mount> {
        Ok(Mount {
            device: 0,
            name: PathBuf::from("/"),
        })
    }
}

/// **The test `Volume` of several disks** (D3, R-255): each disk is mounted at a folder it was
/// given, holds every path under it, and answers its own free space and size, so a test can put
/// two workspaces on two filesystems and meet 50 GB, 10% and 15 GB on each. It counts each
/// read of free space, and a disk set unreadable answers an error.
#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug, Default)]
pub struct Volumes {
    /// The device of its first disk: no two fakes of one process share a device, as no two disks
    /// of one machine do.
    first: u64,
    disks: std::sync::Mutex<Vec<FakeDisk>>,
}

#[cfg(any(test, feature = "e2e-clock"))]
#[derive(Debug)]
struct FakeDisk {
    mount: PathBuf,
    /// Other folders that reach this disk, as a firmlink or a bind mount does.
    also: Vec<PathBuf>,
    free: u64,
    size: u64,
    unreadable: bool,
    reads: usize,
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Volumes {
    /// No disk: every path is on none.
    pub fn new() -> Volumes {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Volumes {
            first: NEXT.fetch_add(1_000, std::sync::atomic::Ordering::Relaxed),
            ..Volumes::default()
        }
    }

    /// With a disk mounted at `mount`, `free` of `size` bytes free.
    #[must_use]
    pub fn disk(self, mount: &Path, free: u64, size: u64) -> Volumes {
        self.held().push(FakeDisk {
            mount: mount.to_path_buf(),
            also: Vec::new(),
            free,
            size,
            unreadable: false,
            reads: 0,
        });
        self
    }

    /// With `root` reaching the disk mounted at `mount` too: one filesystem, two folders a walk
    /// up stops at (macOS's `/Users` and `/private/tmp` on its Data volume, a bind mount).
    #[must_use]
    pub fn also(self, root: &Path, mount: &Path) -> Volumes {
        self.with(mount, |disk| disk.also.push(root.to_path_buf()));
        self
    }

    /// Sets the free bytes the disk at `mount` answers from now on.
    pub fn set_free(&self, mount: &Path, free: u64) {
        self.with(mount, |disk| disk.free = free);
    }

    /// Whether the disk at `mount` answers an error from now on.
    pub fn unreadable(&self, mount: &Path, unreadable: bool) {
        self.with(mount, |disk| disk.unreadable = unreadable);
    }

    /// How many times free space was read, on every disk.
    pub fn reads(&self) -> usize {
        self.held().iter().map(|disk| disk.reads).sum()
    }

    fn held(&self) -> std::sync::MutexGuard<'_, Vec<FakeDisk>> {
        self.disks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn with(&self, mount: &Path, change: impl FnOnce(&mut FakeDisk)) {
        if let Some(disk) = self.held().iter_mut().find(|disk| disk.mount == mount) {
            change(disk);
        }
    }

    /// The index of the disk holding `at`, and the root it is reached by: the one deepest above
    /// it.
    fn holding(disks: &[FakeDisk], at: &Path) -> io::Result<(usize, PathBuf)> {
        disks
            .iter()
            .enumerate()
            .flat_map(|(n, disk)| {
                std::iter::once(&disk.mount)
                    .chain(&disk.also)
                    .map(move |root| (n, root))
            })
            .filter(|(_, root)| at.starts_with(root))
            .max_by_key(|(_, root)| root.components().count())
            .map(|(n, root)| (n, root.clone()))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "on no disk of the fake"))
    }
}

#[cfg(any(test, feature = "e2e-clock"))]
impl Volume for Volumes {
    fn free(&self, at: &Path) -> io::Result<(u64, u64)> {
        let mut disks = self.held();
        let (n, _) = Self::holding(&disks, at)?;
        let disk = &mut disks[n];
        disk.reads += 1;
        if disk.unreadable {
            return Err(io::Error::other("the fake disk is set unreadable"));
        }
        Ok((disk.free, disk.size))
    }

    /// The disk's index, counted from the fake's first, is its device, and the folder it was mounted at its one name.
    fn mount(&self, at: &Path) -> io::Result<Mount> {
        let disks = self.held();
        let (n, _) = Self::holding(&disks, at)?;
        Ok(Mount {
            device: self.first + n as u64,
            name: disks[n].mount.clone(),
        })
    }
}
