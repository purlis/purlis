// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! What this machine keeps about a project's sandbox, beside the project and never committed:
//! the answer to the one-time offer (ADR 0067 §1, ruling V21 1), how many new chats started
//! with the sandbox and without it — the opt-out rate (ADR 0067 §7, V12) — and the project's
//! hosts as this machine last told the person of them (#1341).
//!
//! **Local, and never sent** (ruling V78 d). The count is shown by `charter doctor` and
//! Settings, and nothing reads it for anything else.
//!
//! **Where (ADR 0093):** in the person's own config home,
//! `~/.config/purlis/sandbox-grants/<clone key>.json` ([`path`]), **never in the project**. A
//! file in the project's tree is one a repository can carry, and one it carried could grant
//! itself a folder, a host, a socket, or accept a dispatch grant, on every machine that opened
//! the clone. purlis's folder in the config home is denied to every chat's writes
//! ([`super::Class::HumanPowers`]), so a sandboxed chat can neither answer the offer nor change
//! what it holds. An unsandboxed chat runs as the person and can write it, as it can write
//! anything of theirs: nothing here is a boundary against that.
//!
//! **The file an older build kept in the project** (`<state>/app/sandbox.json`, [`legacy_path`])
//! is never read (the operator's decision of 2026-10-12): nothing a file in the project says can
//! tell a copy that came with the repository, a zip or a synced folder from this machine's own,
//! so after this update each project's grants and acceptances are asked about again, once.

use crate::unknownkeys::Unknown;
use std::io;
use std::path::{Path, PathBuf};

use super::{Plane, TABLE};

/// The file an older build kept, relative to the project's state folder ([`legacy_path`]).
pub const IN_STATE: &str = "app/sandbox.json";

/// The file an older build kept in the project at `root`: read once, where it is this
/// machine's, and never written again.
pub fn legacy_path(root: &Path) -> PathBuf {
    crate::names::state(root).join(IN_STATE)
}

/// The folder in purlis's config folder this machine's files are kept in, one per clone.
pub const MACHINE_GRANTS: &str = "sandbox-grants";

/// The lock every write to [`MACHINE_GRANTS`] takes: by name, with purlis's other locks, which no
/// chat's sandbox opens. A lock on the folder could be held by anything that can read it, and
/// every later chat's start and grant would wait on it.
const MACHINE_GRANTS_LOCK: &str = "sandbox-grants.lock";

/// [`crate::rewrite::update`] of a file in [`MACHINE_GRANTS`], under [`MACHINE_GRANTS_LOCK`].
fn update_kept(
    dir: &Path,
    file: &Path,
    change: impl FnOnce(Option<&str>) -> io::Result<Option<String>>,
) -> io::Result<bool> {
    let _held = config_home().map(|home| crate::machine::Lock::named(&home, MACHINE_GRANTS_LOCK));
    crate::rewrite::update_held(dir, file, change)
}

#[cfg(test)]
thread_local! {
    /// The config home a test stands in for the person's, so no test reads or writes theirs.
    pub(crate) static TEST_CONFIG_HOME: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
    /// A test on this thread reads no volume's UUID, as on a volume that has none or where the
    /// read fails ([`purlis_same_user::volume::uuid_of`]).
    pub(crate) static TEST_NO_VOLUME_UUID: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
    /// The UUID a test on this thread reads for a volume that has none of its own: the temporary
    /// folder's, where it is on an overlay (a container), a tmpfs or a btrfs subvolume (#10598).
    /// A volume that has one is still read as it is.
    pub(crate) static TEST_VOLUME_UUID_WHERE_NONE: std::cell::Cell<Option<&'static str>> =
        const { std::cell::Cell::new(None) };
}

/// **A config home of the test's own**, for as long as this value lives (#3507): for a test that
/// changes the one its binary's tests share in a way another would trip over, such as making a
/// folder of it read-only. `cargo test` runs a binary's tests on threads of one process, so
/// they all reach the same folder at once; nextest gives each test a process of its own, which
/// is why the `rust` job never saw it and the nightly `fedora` job did. Set on this thread, as
/// [`TEST_CONFIG_HOME`] is: the code a test drives here reads its config home on the test's
/// own thread.
#[cfg(test)]
pub(crate) struct OwnConfigHome {
    /// Kept for its drop: the folder goes with the value.
    _home: tempfile::TempDir,
    /// The thread's config home before this one, put back when this one goes.
    was: Option<PathBuf>,
}

#[cfg(test)]
impl OwnConfigHome {
    pub(crate) fn new() -> Self {
        let home = tempfile::tempdir().expect("a config home of the test's own");
        let was = TEST_CONFIG_HOME.with(|at| at.replace(Some(home.path().to_path_buf())));
        Self { _home: home, was }
    }
}

#[cfg(test)]
impl Drop for OwnConfigHome {
    fn drop(&mut self) {
        let was = self.was.take();
        TEST_CONFIG_HOME.with(|at| *at.borrow_mut() = was);
    }
}

/// The config home this machine's files go under: the person's, or, in a fenced build (the
/// app's tests, e2e) whose fence it is outside, one of the build's own in the temporary folder.
pub(crate) fn config_home() -> Option<PathBuf> {
    #[cfg(test)]
    {
        if let Some(home) = TEST_CONFIG_HOME.with(|home| home.borrow().clone()) {
            return Some(home);
        }
        static ONE: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        Some(
            ONE.get_or_init(|| tempfile::tempdir().expect("a config home for the tests"))
                .path()
                .to_path_buf(),
        )
    }
    #[cfg(not(test))]
    {
        let home = crate::machine::config_root_unheld()?;
        if crate::fence::FENCED && !crate::fence::inside(&home, &crate::fence::fence()) {
            // One per user and process: a run that keeps its store across launches (e2e) names
            // one inside its fence, so this is a test process's alone, never shared with another
            // test's, whatever that one does to its folders.
            let uid = rustix::process::getuid().as_raw();
            let pid = std::process::id();
            return Some(std::env::temp_dir().join(format!("purlis-fenced-config-{uid}-{pid}")));
        }
        Some(home)
    }
}

/// **The clone's key here**: its real path, and the identity of the folder and, where it is a
/// repository, of its `.git` (each its volume and inode), so a different repository cloned into
/// the same folder later is another key, and takes nothing allowed for the one before.
///
/// **The volume is named by its UUID where it has one** (#8359): macOS deals `st_dev` out as
/// volumes mount, so after a reboot the same clone had another key and every record kept for it
/// read as missing (its trust, its confirmed repos, its grants). **A volume whose UUID cannot be
/// read** ([`purlis_same_user::volume::uuid_of`]) **keeps the key it had before #8359**, its
/// `st_dev` beside each inode, so it is no weaker than it was, and takes no record kept under
/// another device number. On a volume with a UUID, records kept under the older key move to this
/// one once ([`crate::rekey`]).
pub fn clone_key(root: &Path) -> String {
    let real = super::real(root);
    key_of(&real, &real)
}

/// **The clone's key now, and the keys it had before #8359** ([`legacy_keys_of`]), from one look
/// at its folder and its `.git`. The older ones never hold the key now.
///
/// **`None` where the folder is not there or its volume's UUID cannot be read** (round 3 of
/// #8442): such a clone's key holds `st_dev` as it did before #8359, so a record under another
/// device number is another volume's and is never this clone's, and nothing is known yet of what
/// a later look, once the UUID reads, would move.
pub fn clone_keys(root: &Path) -> Option<(String, Vec<String>)> {
    let real = super::real(root);
    let (folder, git) = (seen(&real)?, seen(&real.join(".git")));
    folder.volume.as_ref()?;
    let now = key_from(&real, Some(&folder), git.as_ref());
    let older = legacy_keys_of(&real, &folder, git.as_ref())
        .into_iter()
        .filter(|key| *key != now)
        .collect();
    Some((now, older))
}

/// One folder as a key names it: its device number, its inode and its volume's UUID, all read by
/// one look at it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) dev: u64,
    pub(crate) ino: u64,
    pub(crate) volume: Option<String>,
}

impl Seen {
    /// The identity a key holds: the volume's UUID and the inode, or, on a volume with none,
    /// `st_dev` and the inode, as every key was before #8359.
    fn identity(&self) -> String {
        match &self.volume {
            Some(volume) => format!("{volume}:{}", self.ino),
            None => format!("{}:{}", self.dev, self.ino),
        }
    }
}

/// `folder` as a key names it ([`Seen`]), or `None` where it is not there to look at.
fn seen(folder: &Path) -> Option<Seen> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(folder).ok()?;
        Some(Seen {
            dev: meta.dev(),
            ino: meta.ino(),
            volume: volume_of(folder, meta.dev()),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        None
    }
}

/// The UUID of the volume `folder` is on ([`purlis_same_user::volume::uuid_of`]), `dev` its
/// `st_dev`.
#[cfg(unix)]
fn volume_of(folder: &Path, dev: u64) -> Option<String> {
    #[cfg(test)]
    if TEST_NO_VOLUME_UUID.with(std::cell::Cell::get) {
        return None;
    }
    #[cfg(test)]
    if let Some(where_none) = TEST_VOLUME_UUID_WHERE_NONE.with(std::cell::Cell::get) {
        return purlis_same_user::volume::uuid_of(folder, dev)
            .or_else(|| Some(where_none.to_owned()));
    }
    purlis_same_user::volume::uuid_of(folder, dev)
}

/// [`clone_key`] for a clone whose real path was `spelled`, its `.git` now in `at`.
fn key_of(spelled: &Path, at: &Path) -> String {
    key_from(spelled, seen(at).as_ref(), seen(&at.join(".git")).as_ref())
}

/// The key of `spelled` whose folder and `.git` are as seen (a folder not there, an empty
/// identity, as before #8359; no `.git`, none).
pub(crate) fn key_from(spelled: &Path, folder: Option<&Seen>, git: Option<&Seen>) -> String {
    let git = git.map(Seen::identity);
    key_with(
        spelled,
        &folder.map(Seen::identity).unwrap_or_default(),
        git.as_deref(),
    )
}

/// The key of `spelled` whose folder is `folder` and whose `.git` is `git` (each an identity as
/// [`Seen`] or [`legacy_keys_of`] writes it; no `.git`, none).
pub(crate) fn key_with(spelled: &Path, folder: &str, git: Option<&str>) -> String {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update(spelled.as_os_str().as_encoded_bytes());
    // The folder itself, which a rename keeps and a folder made again does not.
    hash.update(format!("\0{folder}").as_bytes());
    if let Some(git) = git {
        hash.update(format!("\0{git}").as_bytes());
    }
    let mut key = crate::extension::hex(&hash.finalize());
    key.truncate(16);
    key
}

/// **The keys the clone at `real` had before #8359**, under each device number it could have had:
/// its real path and the inodes of its folder and `.git` as they are now, with `st_dev` in place
/// of the volume. On macOS a device number is `0x01000000` plus the order the volume mounted in,
/// so the first [`LEGACY_DEVICES`] of those are tried, and the one it has now; elsewhere, only the
/// one it has now. The one it has now is first. A key here is the clone's own only where its path
/// and both inodes are this clone's: a record under any other key never matches.
fn legacy_keys_of(real: &Path, folder: &Seen, git: Option<&Seen>) -> Vec<String> {
    let now = folder.dev;
    let mut devices = vec![now];
    if cfg!(target_os = "macos") {
        devices.extend(
            (0..LEGACY_DEVICES)
                .map(|n| 0x0100_0000 + n)
                .filter(|dev| *dev != now),
        );
    }
    devices
        .into_iter()
        .map(|dev| {
            let git = git.map(|git| format!("{dev}:{}", git.ino));
            key_with(real, &format!("{dev}:{}", folder.ino), git.as_deref())
        })
        .collect()
}

/// How many of macOS's device numbers [`clone_keys`] tries: volumes mounted since boot, which
/// on a desktop are a few dozen at most.
pub const LEGACY_DEVICES: u64 = 512;

/// **This machine's file follows a project moved** from `old` (its real path then) to `new`
/// ([`crate::localproject`]): a rename keeps the `.git`, so the file it was kept under is found
/// by the old path and the folder's own `.git`. Nothing is moved over a file the new place has.
pub fn record_moved(old: &Path, new: &Path) -> io::Result<()> {
    let to = path(new);
    if to.as_os_str().is_empty() || to.exists() {
        return Ok(());
    }
    let from = to.with_file_name(format!("{}.json", key_of(old, new)));
    if from == to || !from.exists() {
        return Ok(());
    }
    std::fs::rename(from, to)
}

/// The folder [`path`] is in: what a rewrite of it is held to.
fn machine_folder(root: &Path) -> PathBuf {
    path(root)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// **This machine's file for the clone at `root`** (ADR 0093): in purlis's folder in the config
/// home, keyed by [`clone_key`]. An empty path where there is no config home: nothing is read
/// from it, and nothing can be written.
pub fn path(root: &Path) -> PathBuf {
    config_home()
        .map(|home| {
            crate::machine::dir(&home)
                .join(MACHINE_GRANTS)
                .join(format!("{}.json", clone_key(root)))
        })
        .unwrap_or_default()
}

/// The version of the file's shape this build writes.
const VERSION: u64 = 1;

/// The version of a file that says none: one a build from before the field wrote.
fn before_versions() -> u64 {
    1
}

/// Why a file's answers are not read here ([`held_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotHeld {
    /// It says a version newer than [`VERSION`]: a newer build's, read-only here whether or not
    /// its shape is one this build knows. What its fields mean may have changed, so none of them
    /// grants anything.
    Newer,
    /// It is not this shape, or its version is not a whole number.
    Unreadable,
}

impl From<NotHeld> for io::Error {
    fn from(why: NotHeld) -> Self {
        match why {
            NotHeld::Newer => Self::new(
                io::ErrorKind::InvalidData,
                "a newer purlis wrote this project's sandbox answers on this machine, so this one \
                 changes nothing in them and grants nothing from them. Update purlis, then try \
                 again",
            ),
            NotHeld::Unreadable => Self::other("this machine's file is not one purlis wrote"),
        }
    }
}

/// Whether this build reads the version `file` says: none is the first.
fn version_is_known(file: &serde_json::Value) -> Result<(), NotHeld> {
    match file.get("version").map(serde_json::Value::as_u64) {
        None => Ok(()),
        Some(Some(version)) if version <= VERSION => Ok(()),
        Some(Some(_)) => Err(NotHeld::Newer),
        Some(None) => Err(NotHeld::Unreadable),
    }
}

/// **What `text`, this machine's file, holds for this build**: the one way its answers are read.
fn held_in(text: &str) -> Result<OnDisk, NotHeld> {
    let file: serde_json::Value = serde_json::from_str(text).map_err(|_| NotHeld::Unreadable)?;
    version_is_known(&file)?;
    serde_json::from_str(text).map_err(|_| NotHeld::Unreadable)
}

/// The vault grants in `file`, where they read, whatever its other fields do.
fn vaults_in(file: &serde_json::Value) -> io::Result<Vec<VaultGrant>> {
    version_is_known(file)?;
    let Some(fields) = file.as_object() else {
        return Err(io::Error::other(
            "this machine's file is not one JSON object",
        ));
    };
    match fields.get("vaults_mine") {
        None => Ok(Vec::new()),
        Some(grants) => {
            <Vec<VaultGrant> as serde::Deserialize>::deserialize(grants).map_err(io::Error::other)
        }
    }
}

/// Adds `new` to `list`, or, where an equal entry is there, puts the keys of a newer build (`rest`)
/// `new` has on that one.
fn once_in<T: PartialEq>(list: &mut Vec<T>, rest: fn(&mut T) -> &mut Unknown, mut new: T) {
    match list.iter_mut().find(|one| **one == new) {
        Some(one) => rest(one).take_in(std::mem::take(rest(&mut new))),
        None => list.push(new),
    }
}

/// Puts `new` in `list` in place of each entry `same` names. Nothing of those stays, the keys of a
/// newer build included: they were on the answer this one replaces, and may say more than it does.
fn in_place_of<T>(list: &mut Vec<T>, same: impl Fn(&T) -> bool, new: T) {
    list.retain(|one| !same(one));
    list.push(new);
}

/// What the file holds.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct OnDisk {
    /// The version of its shape. A file of one newer than [`VERSION`] is never read into this
    /// ([`held_in`]).
    #[serde(default = "before_versions")]
    version: u64,
    /// What this person last accepted of the project's `[policy]` (Q308a): family key to mode,
    /// the least each family runs at here until they press to loosen it
    /// ([`crate::enforcement::accepted`]). Absent before the first chat start that read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    policy_accepted: Option<std::collections::BTreeMap<String, String>>,
    /// The seal of [`Self::policy_accepted`] ([`crate::secrets::seal`]), bound to this clone:
    /// an acceptance whose seal does not hold counts as none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    policy_seal: Option<String>,
    /// How many acceptances this clone has kept: in the sealed text, so an older sealed copy put
    /// back does not match the keyring's copy of the latest seal.
    #[serde(default)]
    policy_counter: u64,
    /// `"taken"` or `"kept-off"` once the offer is answered; absent before.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    offer: String,
    #[serde(default)]
    chats: Tally,
    /// The project's hosts as this machine last showed them to the person (#1341), each as
    /// [`super::hosts::Host`] spells it; absent before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hosts_seen: Option<Vec<String>>,
    /// The project's browser sites shown to the person on this machine (#2443), each as
    /// [`super::hosts::Host`] spells it: the only ones of the committed file that reach a
    /// browser here ([`super::browser_sites::in_force`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    browser_sites_seen: Vec<String>,
    /// The project's Internet access presets, and `certificate-checks` where a chat has them, as this
    /// machine last showed them to the person (#1385), each by the word the committed file
    /// names it by; absent before the first, which reads as the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    presets_seen: Option<Vec<String>>,
    /// Your own hosts for this project that you confirmed in Settings on this machine (#1341),
    /// each as [`super::hosts::Host`] spells it: the only ones of `charter.local.toml` that
    /// grant anything ([`super::hosts::personal`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hosts_mine: Vec<String>,
    /// When, and by what, each of your own hosts was added on this machine (#6172, R65): Settings'
    /// Add or a block's Allow. A host added before this record existed has none, and says so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hosts_added: Vec<HostAdded>,
    /// The folders you let every chat of this project on this machine write (#1342), each whole
    /// as [`super::grant::write`] took it: the only place a write grant of yours is kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    writes_mine: Vec<String>,
    /// The local sockets you let every chat of this project connect to (ADR 0093), each as the
    /// kernel names it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sockets_mine: Vec<String>,
    /// The system services you let every chat of this project look up by name (ADR 0093).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    services_mine: Vec<String>,
    /// The services on this Mac you let every chat of this project connect to (qw384), each by
    /// its one port.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ports_mine: Vec<u16>,
    /// The ports of this Mac's loopback you let every chat of this project listen on (#2019).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    listens_mine: Vec<u16>,
    /// What the project's committed file declared it expects (`[sandbox] expects`) when this
    /// machine last asked the person about it and was answered, each as the file writes it;
    /// absent before the first answer. **An answer, never a grant**: it only stops the same
    /// declaration being asked about twice ([`super::services::awaiting`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expects_seen: Option<Vec<String>>,
    /// The same answer, **kept by what was shown** (#1927): each declared item with every name
    /// it was shown under when the person answered ([`Answered`]). Written in place of
    /// `expects_seen`, which is still read where this is absent (an older build's record).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expects_answered: Option<Vec<Answered>>,
    /// Each grant made on this machine from a block's Notice that lasts past one chat (#1342):
    /// what Settings' Granted list says of who granted it, when, and from which chat.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    granted: Vec<Made>,
    /// The folders you listed in Settings › Sandbox as ones chats may be granted (D-1342-10):
    /// added to the allowlist a write grant must be inside, on this machine only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grantable: Vec<String>,
    /// The vaults you let a persona's chats use on this machine although the vault registry
    /// does not tag them for it (#1430): the only place such a grant is kept. Never the
    /// registry, whose shared half is committed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    vaults_mine: Vec<VaultGrant>,
    /// The dispatch grants you made for every chat of this project on this machine (#1437):
    /// the only place a dispatch grant of yours is kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_mine: Vec<DispatchPair>,
    /// **The seals of this machine's dispatch answers** (ticket T1.1-73, #6968): one entry for
    /// each grant of yours and each acceptance of the project's, sealed by the app alone
    /// ([`crate::secrets::sealed_set`]). The six lists grant and accept only what this seals,
    /// in the app ([`dispatch_sealed`]).
    #[serde(
        default,
        skip_serializing_if = "crate::secrets::sealed_set::Set::is_unwritten"
    )]
    dispatch_sealed: crate::secrets::sealed_set::Set,
    /// The project's dispatch grants as this machine last showed them to the person (#1437),
    /// each as [`crate::dispatchgrant::Pair`] is displayed; absent before the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dispatch_seen: Option<Vec<String>>,
    /// **Not this file's any more**: the nevers one dev build kept here, before they moved to
    /// `app/dispatch-never.json` ([`crate::dispatchnever`]). Carried as it was written until
    /// that module moves it ([`legacy_dispatch_nevers`], [`drop_legacy_dispatch_nevers`]), so
    /// no write of this file drops a never on the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dispatch_never: Option<serde_json::Value>,
    /// The personas whose chats you let dispatch to **any** persona, on this machine (#1503).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_any: Vec<String>,
    /// The personas whose "any persona" grant in the project's file you accepted on this
    /// machine (#1503). Kept apart from `dispatch_seen`, so nothing that acknowledges a pair
    /// puts one in force.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_any_seen: Vec<String>,
    /// The grants of yours set aside because a name in them came to be another persona's
    /// (#1504): in force for no chat until you give them back or remove each in Settings
    /// ([`crate::dispatchdormant`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_dormant: Vec<Dormant>,
    /// What this machine accepted of the project's grants for a name whose grants were set
    /// aside: taken out of `dispatch_seen` and `dispatch_any_seen` then, and put back by Give
    /// back where the file still holds it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_accepted_aside: Vec<Accepted>,
    /// The project's grants you said "Not on my machine" to (#1504), each as
    /// [`crate::dispatchgrant::Pair`] is displayed, or `<asking> -> *` for any persona. None of
    /// them is in `dispatch_seen` or `dispatch_any_seen`, which is what keeps them out of
    /// force; this list only stops them being told as new.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_declined: Vec<String>,
    /// What this machine knows of each persona a grant names (#1504): its definition as it
    /// was when a dispatch was last judged with it there, and whether it has been seen gone
    /// since ([`crate::dispatchdormant`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_known: Vec<Known>,
    /// The dispatch grants of yours that hold in one workspace only (#1505), a pair or "any
    /// persona". **A key of their own, never a field on `dispatch_mine` or a name in
    /// `dispatch_any`**: a build that does not know the condition reads those two as holding
    /// everywhere, and does not read this key at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_mine_in: Vec<DispatchIn>,
    /// **Your grants for a dispatch that names a pool** (#9677): a persona's chats, for work in
    /// one workspace, may start on one pool. A key of its own, so a build that does not know it
    /// reads no grant, never a wider one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_pool: Vec<PoolIn>,
    /// The project's grants limited to one workspace that you accepted on this machine
    /// (#1505). Kept apart from `dispatch_seen` and `dispatch_any_seen`, so accepting a grant
    /// for one workspace never accepts the same pair for every workspace, or the reverse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_seen_in: Vec<DispatchIn>,
    /// What this machine knows of each workspace a limited grant names (#1505): how many
    /// times the name was seen to be no workspace of the project
    /// ([`crate::dispatchwithin`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_workspaces: Vec<KnownWorkspace>,
    /// **What the acceptances and declines above are bound to** (#1506): the commit of the
    /// project's history through which this machine has checked that no commit took any of
    /// them out of the project's file ([`crate::dispatcharrival::settle`]). Absent where
    /// nothing is accepted or declined, or the project is in no git repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dispatch_seen_at: Option<String>,
    /// The project's grants you accepted here whose acceptance was dropped (#1506), each with
    /// why: a commit took it out, or the history could not be read. One a commit took out is
    /// told once as taken away. One the file holds waits for a new yes, and is said to have
    /// been accepted before, with the reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dispatch_gone: Vec<Gone>,
    /// Each persona whose committed hosts you allowed on this machine (#1362), with the digest
    /// of the list you were shown ([`super::persona::digest`]): the only place such an Allow is
    /// kept. A list that changed since grants nothing until it is allowed again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    persona_hosts_mine: Vec<PersonaHostsAllowed>,
    /// **Always for this persona** on a chat's browser Ask (#2241): what every chat running as
    /// each persona in this project on this machine may have its browser reach, without being
    /// asked. The only place it is kept, where no chat writes; one per persona.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    browsers_mine: Vec<BrowserAlways>,
    /// The browser sites you let every chat's browser of this project reach on this machine
    /// (#2018, ruled 2026-10-17), each `host:port`: the browser's alone, never read by a chat's
    /// own commands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    browser_sites_mine: Vec<String>,
    /// Your own sandbox levels for this project, and for its personas, as you set or confirmed
    /// them in Settings on this machine (#2071, ADR 0096 §7): what `purlis.local.toml`'s
    /// `[sandbox] level` and `[sandbox.personas]` are honoured down to
    /// ([`super::personal::in_force`]). A chat can write that file; it cannot write this one.
    #[serde(
        default,
        skip_serializing_if = "super::personal::Personal::is_unwritten"
    )]
    levels_mine: super::personal::Personal,
    /// Your answer to the project's sandbox off (#2071, SO-8; #2156): what `[sandbox] mode =
    /// "off"` in the committed file does on this machine, for the off as purlis saw it, until
    /// purlis sees it leave. Kept here, where no chat writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team_off: Option<TeamOffAnswer>,
    /// The upstream commit purlis's own fetch of the project found (#2156), as the remote named
    /// it: what an off is checked against before the ask names its commit and author. Kept
    /// here, where no chat writes, never read from the clone's own refs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upstream_fetched: Option<String>,
    /// The name of the file this one took the place of because it could not be read (#10239),
    /// beside this one as it was; the newest where there were several. What it held is not known,
    /// a refusal of a persona's tool line among it, so while this is here a line with no answer
    /// is never armed on another machine's word ([`answers_unread`]). Nothing takes it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answers_set_aside: Option<String>,
    /// Whether the person has answered everything that waited since then, once
    /// ([`say_answered_again`]): the window no longer asks them to answer again
    /// ([`answers_to_give_again`]). It arms nothing, and a file set aside later starts without it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    answered_again: bool,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    rest: Unknown,
}

/// One dispatch grant that holds in one workspace only (#1505), as this file keeps it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DispatchIn {
    pub asking: String,
    /// The target persona's name; `*` where [`DispatchIn::any`].
    pub target: String,
    /// Whether it is "any persona". Said by this key and never by `target`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any: bool,
    /// The workspace it holds in, by the name its folder has.
    pub workspace: String,
    /// How many times this machine had seen that name gone when the grant was made or last
    /// confirmed ([`KnownWorkspace::gone`]). The grant counts only while the two are equal, so
    /// a workspace made later under the name of one that was removed inherits nothing.
    #[serde(default)]
    pub seen: u32,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl DispatchIn {
    /// Whether this is the grant of `asking` to `target` (`any`: any persona) in `workspace`.
    pub fn is(&self, asking: &str, target: &str, any: bool, workspace: &str) -> bool {
        self.asking == asking
            && self.any == any
            && (any || self.target == target)
            && self.workspace == workspace
    }
}

/// One grant for a dispatch that names a pool (#9677), as this file keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PoolIn {
    pub asking: String,
    pub workspace: String,
    pub pool: String,
    #[serde(default)]
    pub seen: u32,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl PoolIn {
    fn is(&self, asking: &str, workspace: &str, pool: &str) -> bool {
        self.asking == asking && self.workspace == workspace && self.pool == pool
    }
}

/// What this machine knows of one workspace a limited dispatch grant names (#1505).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KnownWorkspace {
    pub name: String,
    /// How many times the name was seen to be no workspace of the project, having been one or
    /// not been looked at before.
    #[serde(default)]
    pub gone: u32,
    /// Whether it was gone when last looked at.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// One grant of yours set aside because a name in it came to be another persona's (#1504):
/// `was` is that name.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Dormant {
    pub asking: String,
    /// The target persona's name; `*` where [`Dormant::any`].
    pub target: String,
    /// Whether it was "any persona". **Said by this key and never by `target`**: a `*` someone
    /// wrote as the target of a named grant granted nothing, and set aside it is still a pair
    /// nobody can be given.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any: bool,
    /// Empty where a hand-edit dropped it: the entry is then nobody's to be given back.
    #[serde(default)]
    pub was: String,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// One of the project's grants whose acceptance on this machine was dropped (#1506).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Gone {
    /// The grant, as `dispatch_declined` spells one.
    pub said: String,
    /// [`Gone::REMOVED`] or [`Gone::UNREAD`]. Any other word is read as the second: nothing
    /// is said to have been taken away that purlis did not see taken away.
    #[serde(default)]
    pub why: String,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl Gone {
    /// A commit of the project's history took the grant out of its file.
    pub const REMOVED: &'static str = "removed";
    /// The project's history since the acceptance could not be read.
    pub const UNREAD: &'static str = "unread";
}

/// One of the project's grants this machine had accepted, set aside with the grants of the
/// name `was` (#1504).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Accepted {
    /// The grant, as `dispatch_declined` spells one: a pair as it is displayed, or
    /// `<asking> -> *`.
    pub said: String,
    #[serde(default)]
    pub was: String,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// What this machine knows of one persona a dispatch grant names (#1504).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Known {
    pub name: String,
    /// The SHA-256 of its definition, in hex, as it was when a dispatch was last judged with
    /// it there. Empty where none was, or where purlis itself removed the persona.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hash: String,
    /// Whether the name has been seen to be no persona of the project since: **the absence
    /// mark**. While it stands and the name is a persona again, its grants are not in force
    /// until the same definition is back or the person says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub away: bool,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// One persona whose hosts you allowed on this machine (#1362): its name, the digest of what
/// the Notice showed you, and whether that has been seen to change since — after which it
/// grants nothing, even should the list come back (D-1362-13).
///
/// **Two shapes** (#10138, spec #10133). Kept before tool lines had states of their own,
/// `lines` is absent and `digest` is of the persona's hosts and tools together
/// ([`super::persona::digest_of`]): while it matches, every line reads as allowed. Kept since,
/// `lines` is present, `digest` and `changed` are of its hosts alone
/// ([`super::persona::digest`]), and each tool line has a state of its own, bound to that line
/// ([`super::persona::line_digest`]). A line with no entry waits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonaHostsAllowed {
    pub persona: String,
    pub digest: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub changed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<PersonaLineKept>>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// **One tool line's state, as this machine keeps it** (#10138): allowed, or with `refused`
/// refused, for the line whose digest is `digest` ([`super::persona::line_digest`]). A line
/// changed since has another digest, and waits.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonaLineKept {
    pub tool: String,
    pub digest: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
    /// When the person pressed it (#10177), in seconds since 1970: the Allowed list's "when".
    /// It decides nothing. Absent on a line kept before times were, or carried over from an
    /// Allow of the whole list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// One persona whose chats' browser you allowed always (#2241), and what it reaches: this
/// project's sites and its dev servers, and with `open_web` the open web too.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BrowserAlways {
    pub persona: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_web: bool,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// What a [`Made`] record and the audit call your Always for a persona's browser (#2241).
pub const BROWSER: &str = "browser";

/// What a [`Made`] record and the audit call your Allow of a persona's hosts (#1362).
pub const PERSONA_HOSTS: &str = "persona-hosts";

/// One dispatch grant of yours, as the file keeps it: chats running as `asking` may dispatch
/// to `target`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct DispatchPair {
    asking: String,
    target: String,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    rest: Unknown,
}

/// One vault you let one persona's chats use on this machine (#1430), beside whatever the vault
/// registry tags it for.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VaultGrant {
    pub vault: String,
    pub persona: String,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl VaultGrant {
    /// The grant as the Granted list and the audit name it: `<vault> for <persona>`.
    pub fn target(&self) -> String {
        format!("{} for {}", self.vault, self.persona)
    }
}

/// What a [`Made`] record and the audit call a vault grant.
pub const VAULT: &str = "vault";

/// One grant made on this machine that lasts past its chat (#1342), as `app/sandbox.json` keeps
/// it: what Settings' Granted list says of it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Made {
    /// `host`, `write`, `vault` or `persona-hosts`.
    pub what: String,
    /// The host or the folder, as the sandbox writes it; a vault and the persona it was allowed
    /// for, as [`VaultGrant::target`] says them; the persona whose hosts were allowed.
    pub target: String,
    /// `you` or `project`.
    pub level: String,
    /// When, in seconds since 1970.
    pub at: u64,
    /// The chat it was granted from, by the name its tab showed, where it came from one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

fn read(root: &Path) -> OnDisk {
    read_or_why(root).unwrap_or_default()
}

/// [`read`], or why the file's answers are not read. None there holds no answer.
fn read_or_why(root: &Path) -> Result<OnDisk, NotHeld> {
    let file = path(root);
    if file.as_os_str().is_empty() {
        return Ok(OnDisk::default());
    }
    std::fs::read_to_string(&file).map_or_else(|_| Ok(OnDisk::default()), |text| held_in(&text))
}

/// **Whether an answer can be kept for the project at `root`**, asked before one is audited:
/// refused where a newer build wrote the file, which no write here changes ([`write_new`]).
pub fn takes_answers(root: &Path) -> io::Result<()> {
    match read_or_why(root) {
        Err(why @ NotHeld::Newer) => Err(why.into()),
        _ => Ok(()),
    }
}

/// What this machine's file for the project at `root` says of the persona answers kept in it.
enum Kept {
    /// It reads, or none was ever kept.
    Read(Box<OnDisk>),
    /// It cannot be read, or a newer build wrote it; or there is none, with one set aside beside
    /// it, so what took its place was never written.
    Lost,
}

fn kept(root: &Path) -> Kept {
    let file = path(root);
    if file.as_os_str().is_empty() {
        return Kept::Read(Box::default());
    }
    match std::fs::read_to_string(&file) {
        Ok(text) => held_in(&text).map_or(Kept::Lost, |held| Kept::Read(Box::new(held))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => match all_set_aside(&file) {
            Ok(beside) if beside.is_empty() => Kept::Read(Box::default()),
            _ => Kept::Lost,
        },
        Err(_) => Kept::Lost,
    }
}

/// **Whether answers were kept for the project at `root` that this machine cannot read** (#10239):
/// its file does not read now, or one that did not was set aside ([`write_new`]). Then a
/// persona's tool line with no answer here may be one the person refused: it waits until it is
/// answered here, and no desktop's word arms it ([`super::persona::tools_its_desktop_allowed`]).
pub fn answers_unread(root: &Path) -> bool {
    match kept(root) {
        Kept::Read(held) => held.answers_set_aside.is_some(),
        Kept::Lost => true,
    }
}

/// **Whether the person is still to answer again what [`answers_unread`] lost**: until everything
/// that waited has been answered once. A line listed after that is new, and is asked about as any
/// other, though the word of a desktop still never arms it.
pub fn answers_to_give_again(root: &Path) -> bool {
    match kept(root) {
        Kept::Read(held) => held.answers_set_aside.is_some() && !held.answered_again,
        Kept::Lost => true,
    }
}

/// Keeps that nothing the person was to answer again waits now ([`answers_to_give_again`]).
pub(super) fn say_answered_again(root: &Path) -> io::Result<()> {
    change(root, |held| {
        held.answered_again = held.answers_set_aside.is_some();
    })
}

/// What a write keeps of this machine's file where the whole does not read (#5906): **the vault
/// grants alone**, where they read on their own as [`try_granted_vaults`] reads them, so the next
/// write never takes away a grant the window shows and `authorise` honours. Nothing else is kept:
/// some fields only hold beside another (a dispatch grant beside what this machine knows of its
/// persona, its workspace or the commit it is bound to), and keeping one without the other would put
/// back in force what the other kept out (review of #5934). The nevers an earlier build left are
/// carried as before.
fn salvaged(text: &str) -> OnDisk {
    let vaults_mine = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|file| vaults_in(&file).ok())
        .unwrap_or_default();
    OnDisk {
        vaults_mine,
        // What starts again never takes a never an earlier build left here with it.
        dispatch_never: legacy_nevers_in(text),
        ..OnDisk::default()
    }
}

/// Reads this machine's file, changes it and writes it back, under purlis's named lock for them.
fn change(root: &Path, how: impl FnOnce(&mut OnDisk)) -> io::Result<()> {
    change_sealing(root, &[], how)
}

/// [`change`], sealing `adds` too: each a dispatch answer the person gave just now
/// ([`DispatchKind`] and its text), on their press in the window. **In the app every write keeps
/// the dispatch seals in step with the lists** ([`reseal`]): an answer a write takes out of its
/// list loses its seal, an answer a write moves from one list to another of the same level keeps
/// it, and nothing else is sealed. Refused, with nothing written, where the app cannot seal.
fn change_sealing(
    root: &Path,
    adds: &[(DispatchKind, String)],
    how: impl FnOnce(&mut OnDisk),
) -> io::Result<()> {
    change_or_not(root, adds, |held| {
        how(held);
        Ok(())
    })
}

/// [`change_sealing`], where `how` may refuse: nothing is written then. It runs under the lock,
/// on the file as it is there, and never on one a newer build wrote.
fn change_or_not(
    root: &Path,
    adds: &[(DispatchKind, String)],
    how: impl FnOnce(&mut OnDisk) -> io::Result<()>,
) -> io::Result<()> {
    let file = path(root);
    if file.as_os_str().is_empty() {
        return Err(io::Error::other(
            "this machine has no config home to keep it in",
        ));
    }
    let anchor = anchor_key(root);
    if crate::secrets::sealed_set::decides() && crate::secrets::seal::can_seal() {
        mark_sealed(&anchor)?;
    }
    write_new(&file, |held| {
        let before = dispatch_answers(held);
        how(held)?;
        if crate::secrets::sealed_set::decides() {
            reseal(held, &anchor, &before, adds)?;
        }
        Ok(())
    })
}

/// [`change`] on `file`, which this machine keeps: its folder made `0700`.
///
/// **A file that cannot be read is set aside, never written over** (#10239): the bytes are not
/// this shape, or this user may not read them. A new one starts in its place, so the count starts
/// again rather than refusing every chat start that would add to it, with its vault grants kept
/// (#5906) and the name of the file set aside in it ([`OnDisk::answers_set_aside`]). Any other
/// failure to read, such as the disk's, writes nothing. **A file that says a newer version is
/// read-only here** (#10696): the write is refused before `how` runs, and the file is neither
/// written nor set aside.
fn write_new(file: &Path, how: impl FnOnce(&mut OnDisk) -> io::Result<()>) -> io::Result<()> {
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir)?;
    let _held = config_home().map(|home| crate::machine::Lock::named(&home, MACHINE_GRANTS_LOCK));
    let (mut held, unread) = match std::fs::read(file) {
        Ok(bytes) => {
            // Bytes that are not text hold no vault grant that reads either.
            let text = String::from_utf8(bytes).unwrap_or_default();
            match held_in(&text) {
                Ok(held) => (held, false),
                Err(why @ NotHeld::Newer) => return Err(why.into()),
                Err(NotHeld::Unreadable) => (salvaged(&text), true),
            }
        }
        // One set aside and nothing in its place: purlis stopped between the two.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let lost = all_set_aside(file)?.pop();
            let held = OnDisk {
                answers_set_aside: lost.map(|newest| newest.name_beside(file)),
                ..OnDisk::default()
            };
            (held, false)
        }
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => (OnDisk::default(), true),
        Err(e) => return Err(e),
    };
    how(&mut held)?;
    if !unread {
        return put(&dir, file, &held, crate::rewrite::Mode::Kept);
    }
    let aside = start_again(&dir, file, held)?;
    tracing::warn!(
        "purlis: this machine's sandbox file could not be read; it was set aside as {} and starts \
         again, keeping the vault grants that read",
        aside.display()
    );
    drop_the_oldest_set_aside(file);
    Ok(())
}

impl OnDisk {
    /// It as its file holds it, at this build's version.
    fn text(&self) -> serde_json::Result<String> {
        let held = Self {
            version: VERSION,
            ..self.clone()
        };
        serde_json::to_string_pretty(&held).map(|text| format!("{text}\n"))
    }
}

/// Writes `held` as `file` in `dir`, whole.
fn put(dir: &Path, file: &Path, held: &OnDisk, mode: crate::rewrite::Mode) -> io::Result<()> {
    let text = held.text().map_err(io::Error::other)?;
    crate::rewrite::replace(dir, file, text.as_bytes(), mode)
}

/// How many files set aside are kept beside one file, the newest.
const MOST_SET_ASIDE: usize = 5;

/// How many names a write tries for the file it sets aside.
const MOST_NAMES_TRIED: u32 = 100;

/// **A file set aside**, as its name says: `<file's name>.unread-<seconds since 1970>`, with `-2`,
/// `-3` … after it where that second had one already. Ordered oldest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Aside {
    at: u64,
    nth: u32,
}

impl Aside {
    fn of(name: &str) -> Option<Self> {
        let (at, nth) = name.split_once('-').unwrap_or((name, "1"));
        Some(Self {
            at: at.parse().ok()?,
            nth: nth.parse().ok()?,
        })
    }

    fn name_beside(self, file: &Path) -> String {
        let Self { at, nth } = self;
        let before = set_aside_prefix(file);
        if nth == 1 {
            format!("{before}{at}")
        } else {
            format!("{before}{at}-{nth}")
        }
    }
}

fn set_aside_prefix(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}.unread-")
}

/// Every file set aside beside `file`, oldest first.
fn all_set_aside(file: &Path) -> io::Result<Vec<Aside>> {
    let before = set_aside_prefix(file);
    let beside = match std::fs::read_dir(file.parent().unwrap_or(Path::new("."))) {
        Ok(beside) => beside,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for one in beside {
        let name = one?.file_name();
        found.extend(
            name.to_string_lossy()
                .strip_prefix(&before)
                .and_then(Aside::of),
        );
    }
    found.sort_unstable();
    Ok(found)
}

/// Keeps the newest [`MOST_SET_ASIDE`] files set aside beside `file`, the one its mark names among
/// them. One that cannot be removed is left.
fn drop_the_oldest_set_aside(file: &Path) {
    let found = all_set_aside(file).unwrap_or_default();
    for old in found.iter().rev().skip(MOST_SET_ASIDE) {
        let _ = std::fs::remove_file(file.with_file_name(old.name_beside(file)));
    }
}

/// **Puts `held` in the place of `file`, which does not read, and keeps that one beside it as it
/// was**, under a name no file has yet, which `held` is told. Answers where it is kept.
///
/// The new file is whole before the old one's name is given up, so there is no moment without one:
/// the old one is given a second name first, or, where it can have none, the new one is written
/// under that name and the two are swapped in one step. Only a file system with neither has the old
/// one moved first; what reads the store then takes the one beside it as answers lost ([`kept`]).
/// Where the new one cannot be written, the old one is where it was.
fn start_again(dir: &Path, file: &Path, mut held: OnDisk) -> io::Result<PathBuf> {
    // Private: the file it replaces may be one nobody can read, and its mode must not carry over.
    let private = crate::rewrite::Mode::Private;
    crate::contain::no_link_on_the_way(dir, file)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    // After every one there is, so the newest is the last by name though the clock went back.
    let first = match all_set_aside(file)?.pop() {
        Some(newest) if newest.at >= now => Aside {
            nth: newest.nth.saturating_add(1),
            ..newest
        },
        _ => Aside { at: now, nth: 1 },
    };
    for more in 0..MOST_NAMES_TRIED {
        let name = Aside {
            nth: first.nth.saturating_add(more),
            ..first
        }
        .name_beside(file);
        let aside = file.with_file_name(&name);
        held.answers_set_aside = Some(name);
        match second_name(file, &aside) {
            Ok(()) => {
                return match put(dir, file, &held, private) {
                    Ok(()) => Ok(aside),
                    Err(why) => {
                        let _ = std::fs::remove_file(&aside);
                        Err(why)
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => {}
        }
        // Made only where there is none, so the name is this write's from here on.
        match std::fs::File::create_new(&aside) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        if let Err(why) = put(dir, &aside, &held, private) {
            let _ = std::fs::remove_file(&aside);
            return Err(why);
        }
        if swap(&aside, file).is_ok() {
            // Best effort, as for every write's folder ([`crate::rewrite::replace`]).
            #[cfg(unix)]
            if let Ok(dir) = std::fs::File::open(dir) {
                let _ = dir.sync_all();
            }
            return Ok(aside);
        }
        if let Err(why) = std::fs::rename(file, &aside) {
            let _ = std::fs::remove_file(&aside);
            return Err(why);
        }
        return match put(dir, file, &held, private) {
            Ok(()) => Ok(aside),
            Err(why) => {
                if let Err(e) = std::fs::rename(&aside, file) {
                    tracing::warn!("purlis: {} was not put back ({e})", aside.display());
                }
                Err(why)
            }
        };
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "purlis found no free name to set this machine's sandbox file aside under",
    ))
}

/// Gives `file` the second name `aside`, never one a file has already.
fn second_name(file: &Path, aside: &Path) -> io::Result<()> {
    #[cfg(test)]
    if LACKS.get() != Lacks::Nothing {
        return Err(io::ErrorKind::Unsupported.into());
    }
    std::fs::hard_link(file, aside)
}

/// Swaps the names of two files in one step, where the file system can.
fn swap(one: &Path, other: &Path) -> io::Result<()> {
    #[cfg(test)]
    if LACKS.get() == Lacks::LinksAndSwaps {
        return Err(io::ErrorKind::Unsupported.into());
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, one, CWD, other, RenameFlags::EXCHANGE)?;
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (one, other);
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// What a test's file system cannot do.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lacks {
    Nothing,
    /// A second name for a file, as Linux refuses one of another user's file.
    Links,
    LinksAndSwaps,
}

#[cfg(test)]
thread_local! {
    static LACKS: std::cell::Cell<Lacks> = const { std::cell::Cell::new(Lacks::Nothing) };
}

/// Runs `f` with this thread's store on a file system that lacks `what`.
#[cfg(test)]
pub(crate) fn lacking(what: Lacks, f: impl FnOnce()) {
    LACKS.set(what);
    f();
    LACKS.set(Lacks::Nothing);
}

// ---- the one-time offer ----------------------------------------------------------------------

/// The operator's answer to the offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Turn the sandbox on for this project: `[sandbox] mode = "on"` in `charter.toml`.
    TurnOn,
    /// Keep running chats as before. Nothing in the project changes.
    KeepItOff,
}

/// Whether the project at `root` is offered the sandbox: it is a project, no sandbox is in
/// force in it (it has not turned the sandbox on, and no policy requires it here, D-1423-1:
/// an offer to turn on what is on already would ask nothing), and nobody on this machine has
/// answered the offer. So only a project made before the sandbox existed is offered it.
///
/// **A project charter makes is not** (Q231): it leaves the level to each person (Q114, Q201),
/// and its protection is chosen at setup or in Settings (Q115). It is known by its own
/// `charter.toml`, whose `[sandbox]` table names no `mode`
/// ([`Plane::leaves_the_level_to_each_person`]): no project made before the sandbox has a
/// `[sandbox]` table, and one made between wrote `mode = "on"`. The mark is in the committed file
/// rather than on this machine, because a mark kept on this machine is keyed by the clone's
/// `.git` ([`clone_key`]), which the app makes only after the scaffold (`createproject`), and it
/// would not follow a clone to another machine. No sandboxed chat writes the project's manifest
/// ([`super::manifests_held`]), so none can mark a project to keep the offer from its person.
///
/// A `charter.toml` charter cannot read is never offered anything: what it says about the
/// sandbox is unknown, and every chat in it is refused until it is fixed.
pub fn offer_due(root: &Path) -> bool {
    let plane = Plane::read(root);
    offer_due_read_as(root, &plane, &super::policy::Locks::of_plane(&plane))
}

/// [`offer_due`], with the project's manifest read as `plane` and its locks as `locks` (#7900).
pub fn offer_due_read_as(root: &Path, plane: &Plane, locks: &super::policy::Locks) -> bool {
    crate::names::has_manifest(root)
        && !plane.unreadable()
        && !plane.leaves_the_level_to_each_person()
        && plane.in_force(locks).is_none()
        && read(root).offer.is_empty()
}

/// Answers the offer for the project at `root`, once: turning the sandbox on writes it into
/// `charter.toml` first, so an answer is never recorded for a file that did not change.
pub fn answer(root: &Path, answer: Answer) -> io::Result<()> {
    if answer == Answer::TurnOn {
        // A `charter.toml` the sandbox cannot read — a link, a device, over the cap, not TOML —
        // already refuses every chat. It is never edited into a file that reads as on.
        if Plane::read(root).unreadable() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "charter.toml is not a file purlis reads (a link, a special file, too large, or \
                 not TOML), so nothing was changed. Fix it, and every chat in this project starts \
                 again.",
            ));
        }
        turn_on(root)?;
    }
    change(root, |held| {
        held.offer = match answer {
            Answer::TurnOn => "taken",
            Answer::KeepItOff => "kept-off",
        }
        .to_owned();
    })
}

/// Writes `mode = "on"` into the project's `charter.toml`, keeping every line already there:
/// the whole block with the default egress where the file has no `sandbox` at all, the mode
/// alone where it has a `[sandbox]` table already.
///
/// **What was written is read back before it is kept.** The mode is set by a text edit, and a
/// `[sandbox]` or `mode =` line can sit inside a multi-line string, where the edit would land
/// in the string and leave the table as it was. So the result is parsed again, and kept only
/// if the sandbox now reads as on and nothing more is refused than before. Any other form is
/// refused, and nothing is written: an answer is never recorded for a sandbox still off.
///
/// **Only a regular `charter.toml` at the project root**, never a link's target: the text is
/// read with the sandbox's own reader ([`super::read_plane_file`]), which refuses anything else,
/// and must be the text the write is made against.
fn turn_on(root: &Path) -> io::Result<()> {
    let target = crate::names::manifest(root);
    let dir = root.to_path_buf();
    let unedited = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "charter.toml's {TABLE} is written in a form purlis does not edit, so nothing \
                 was changed. Add mode = \"on\" to its [{TABLE}] table by hand to turn the \
                 sandbox on."
            ),
        )
    };
    crate::rewrite::update(&dir, &target, |now| {
        let Some(now) = now else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} is not there", target.display()),
            ));
        };
        // Under the write's lock: still a regular file holding exactly this text.
        if super::read_plane_file(&target).ok().flatten().as_deref() != Some(now) {
            return Err(unedited());
        }
        let Ok(top) = now.parse::<toml::Table>() else {
            return Err(unedited());
        };
        let header = format!("[{TABLE}]");
        let next = match top.get(TABLE) {
            None => {
                let gap = if now.is_empty() || now.ends_with("\n\n") {
                    ""
                } else if now.ends_with('\n') {
                    "\n"
                } else {
                    "\n\n"
                };
                format!("{now}{gap}{}", super::on_block())
            }
            Some(toml::Value::Table(_)) if now.lines().any(|line| line.trim() == header) => {
                crate::scaffold::planefile::edited(now, TABLE, "mode", "on")
            }
            Some(_) => return Err(unedited()),
        };
        // Never a file that would refuse every chat: what is kept must read, and read as on.
        let before = Plane::of(Some(now)).said();
        let written = Plane::of(Some(&next));
        let after = written.said();
        // A `[[forge]]` host the sandbox does not let through is said once it is on (#1405):
        // a consequence of turning it on, not a sign the edit missed.
        let edit_refused = |said: &super::Said| -> Vec<super::Refusal> {
            said.refused
                .iter()
                .filter(|refusal| !matches!(refusal, super::Refusal::ForgeHost(..)))
                .cloned()
                .collect()
        };
        if written.unreadable()
            || after.policy.is_none()
            || edit_refused(&after) != edit_refused(&before)
        {
            return Err(unedited());
        }
        Ok(Some(next))
    })
    .map(|_| ())
}

// ---- the project's hosts, told once per change (#1341) --------------------------------------

/// The project's own hosts as they changed since this machine last told the person: what was
/// added, what was taken away, and the whole list now — what acknowledging it records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostsChange {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub now: Vec<String>,
}

/// **How the project's hosts changed since this machine last told the person** — its own
/// `[sandbox] hosts` and the `[[forge]]` hosts the `forge` preset lets every chat reach (ADR 0067 §1 as
/// amended: each teammate sees a one-time Notice naming what changed). `None` when nothing did,
/// and in a project whose chats are not sandboxed, where its hosts reach nothing. A project
/// first seen on this machine with hosts is a change: nothing widens unseen. Order is no change.
///
/// A persona's own hosts (#1362) are not told here: they reach nothing on this machine until
/// the person allows them, which their own Notice asks ([`super::persona::shown`]).
///
/// **Held to an administrator's policy** (#1423): a host policy locks out reaches no chat, so
/// the Notice never names it as one that does. A policy that comes to lock a host out, or lets
/// one back in, is a change to what chats reach, and is told as one.
pub fn hosts_changed(root: &Path) -> Option<HostsChange> {
    let plane = Plane::read(root);
    hosts_changed_read_as(root, &plane, &super::policy::Locks::of_plane(&plane))
}

/// [`hosts_changed`], with the project's manifest read as `plane` and its locks as `locks`
/// (#7900).
pub fn hosts_changed_read_as(
    root: &Path,
    plane: &Plane,
    locks: &super::policy::Locks,
) -> Option<HostsChange> {
    // Only the hosts a chat reaches: none an administrator's policy locks out (#1423).
    plane.in_force(locks)?;
    let now = plane.granted_hosts(locks);
    // A host never holds a space: an entry that does is an older purlis's `<host> for <persona>
    // chats`, from before a persona's hosts were asked for apart (D-1362-7), and is no host of
    // the project's to say was taken away.
    let seen: Vec<String> = read(root)
        .hosts_seen
        .unwrap_or_default()
        .into_iter()
        .filter(|one| !one.contains(' '))
        .collect();
    let added: Vec<String> = now
        .iter()
        .filter(|one| !seen.contains(one))
        .cloned()
        .collect();
    let removed: Vec<String> = seen
        .iter()
        .filter(|one| !now.contains(one))
        .cloned()
        .collect();
    (!added.is_empty() || !removed.is_empty()).then_some(HostsChange {
        added,
        removed,
        now,
    })
}

/// Records that the person was told of `shown`, the project's hosts as the Notice showed them:
/// a change after it was shown is told again ([`hosts_changed`]).
pub fn acknowledge_hosts(root: &Path, shown: &[String]) -> io::Result<()> {
    change(root, |held| held.hosts_seen = Some(shown.to_vec()))
}

// ---- the project's Internet access presets, told once per change (#1385) ---------------------

/// The project's Internet access presets as they changed since this machine last told the
/// person: each named as the window names it, what each one turned on widens past its hosts,
/// and the whole set now — what acknowledging it records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetsChange {
    /// Turned on: each preset's title ([`super::Preset::title`]), and `Certificate checks`.
    pub added: Vec<String>,
    /// Turned off, named the same way.
    pub removed: Vec<String>,
    /// One sentence for each of `added` that widens what a chat may do past the hosts it
    /// reaches (spec #1330's coupled widenings, #1337): the package caches, the certificate
    /// check.
    pub widens: Vec<String>,
    /// The whole set now, each by the word the committed file names it by.
    pub now: Vec<String>,
}

/// What the window calls the certificate check where it lists it beside the presets.
const CERTIFICATE_CHECKS_TITLE: &str = "Certificate checks";

/// **How the project's Internet access presets changed since this machine last told the
/// person** — its `[sandbox] egress` presets and its `certificate-checks` (ADR 0067 §1 as
/// amended, spec #1330: each teammate sees a one-time Notice naming what changed, so nothing
/// widens unseen). `None` when nothing did, and where chats here are not sandboxed.
///
/// Told as [`hosts_changed`] tells the hosts, with one difference: a machine that has seen
/// nothing yet has seen **the defaults** a project starts with ([`super::Preset::DEFAULT`],
/// less any an administrator's policy turns off, certificate checks on unless policy locks
/// them: R1, 2026-10-13), so a project on the defaults tells nothing on first sight, and one
/// that differs is told once — a narrowed one too, so that turning a preset back on later is
/// a change from what was seen.
pub fn presets_changed(root: &Path) -> Option<PresetsChange> {
    let plane = Plane::read(root);
    presets_changed_read_as(root, &plane, &super::policy::Locks::of_plane(&plane))
}

/// [`presets_changed`], with the project's manifest read as `plane` and its locks as `locks`
/// (#7900).
pub fn presets_changed_read_as(
    root: &Path,
    plane: &Plane,
    locks: &super::policy::Locks,
) -> Option<PresetsChange> {
    presets_change(plane, locks, read(root).presets_seen.as_deref())
}

/// [`presets_changed`] of `plane` under `locks`, where this machine last showed `seen`.
///
/// **Only what a chat reaches** (#1423): a preset an administrator's policy turns off reaches
/// no chat, so it is not named, as the hosts Notice names no host policy locks out.
pub fn presets_change(
    plane: &Plane,
    locks: &super::policy::Locks,
    seen: Option<&[String]>,
) -> Option<PresetsChange> {
    use super::Preset;
    let policy = plane.in_force(locks)?;
    let mut now: Vec<String> = locks
        .presets(&policy.egress)
        .into_iter()
        .map(|preset| preset.word().to_owned())
        .collect();
    // Certificate checks only where a chat has them: not under policy's lock (R1).
    if super::CertificateChecks::of(&policy, locks).is_on() {
        now.push(super::CERTIFICATE_CHECKS.to_owned());
    }
    // The defaults as they reach a chat here: a preset policy turns off was never on to see,
    // and certificate checks are on by default since R1 (2026-10-13), policy allowing.
    let mut defaults: Vec<String> = locks
        .presets(&Preset::DEFAULT)
        .into_iter()
        .map(|preset| preset.word().to_owned())
        .collect();
    if !locks.forbids_socket_grants() {
        defaults.push(super::CERTIFICATE_CHECKS.to_owned());
    }
    let seen = seen.unwrap_or(&defaults);
    let title = |word: &str| {
        Preset::ALL
            .into_iter()
            .find(|preset| preset.word() == word)
            .map_or(CERTIFICATE_CHECKS_TITLE, Preset::title)
            .to_owned()
    };
    let added: Vec<&String> = now.iter().filter(|one| !seen.contains(one)).collect();
    let removed: Vec<String> = seen
        .iter()
        .filter(|one| !now.contains(one))
        // A word no preset is any more was shown once; it is named as it was written.
        .map(|one| {
            if one == super::CERTIFICATE_CHECKS || Preset::ALL.iter().any(|p| p.word() == one) {
                title(one)
            } else {
                one.clone()
            }
        })
        .collect();
    if added.is_empty() && removed.is_empty() {
        return None;
    }
    let widens = added
        .iter()
        .filter_map(|word| widening(word))
        .map(str::to_owned)
        .collect();
    Some(PresetsChange {
        added: added.iter().map(|word| title(word)).collect(),
        removed,
        widens,
        now,
    })
}

/// What turning on the preset or setting called `word` widens past the hosts it lets a chat
/// reach, in one sentence; `None` for one that widens nothing else.
fn widening(word: &str) -> Option<&'static str> {
    if word == super::Preset::Toolchains.word() {
        Some("Package registries also lets chats write the project's own package caches.")
    } else if word == super::CERTIFICATE_CHECKS {
        Some(
            "Certificate checks let programs such as gh verify a host's certificate through \
             the system on macOS, which then fetches addresses a certificate names, outside \
             the hosts chats may reach.",
        )
    } else {
        None
    }
}

/// Records that the person was told of `shown`, the project's presets as the Notice showed
/// them: a change after it was shown is told again ([`presets_changed`]).
pub fn acknowledge_presets(root: &Path, shown: &[String]) -> io::Result<()> {
    change(root, |held| held.presets_seen = Some(shown.to_vec()))
}

/// Whether this machine has told the person anything of the project at `root`'s sandbox: its
/// hosts, its browser sites, its presets or its dispatch grants. What the first-open baseline
/// (#5648) reads as a seen record.
pub fn told_any(root: &Path) -> bool {
    let held = read(root);
    held.hosts_seen.is_some()
        || held.presets_seen.is_some()
        || held.dispatch_seen.is_some()
        || !held.browser_sites_seen.is_empty()
}

/// **The first-open baseline** (#5648, ADR 0119): the project's hosts and Internet access
/// presets as they stand count as told, so a fresh clone does not tell a teammate's past
/// change as new; a change after this is told. Neither grants anything: what a chat reaches is
/// the committed file's either way. Browser sites and dispatch grants are not touched, since
/// recording them seen would put them in force.
pub fn told_as_it_stands(root: &Path) -> io::Result<()> {
    if let Some(hosts) = hosts_changed(root) {
        acknowledge_hosts(root, &hosts.now)?;
    }
    if let Some(presets) = presets_changed(root) {
        acknowledge_presets(root, &presets.now)?;
    }
    Ok(())
}

/// A change to the presets made in this machine's own Settings is one this machine has seen —
/// unless another was still waiting to be told (`pending`, [`presets_changed`] read before the
/// write), which the Notice then tells with it. Best effort: a record that cannot be written
/// leaves the Notice to say it once more.
///
/// **What is recorded is what this window wrote** (`written`, the whole shared file as it was
/// written), never a read of the disk after it (#1550): a pull that lands between the write and
/// the record is a teammate's change, and is told. Where the file on disk no longer says what
/// was written, nothing is recorded, and the Notice tells what is there.
pub fn presets_seen_by_you(root: &Path, pending: bool, written: &str) {
    if pending {
        return;
    }
    let locks = super::policy::Locks::of(root);
    let seen = read(root).presets_seen;
    let wrote = presets_change(&Plane::of(Some(written)), &locks, seen.as_deref());
    let disk = presets_change(&Plane::read(root), &locks, seen.as_deref());
    if let (Some(wrote), Some(disk)) = (wrote, disk)
        && wrote.now == disk.now
    {
        let _ = acknowledge_presets(root, &wrote.now);
    }
}

/// The project's hosts made in this machine's own Settings are ones this machine has seen, as
/// [`presets_seen_by_you`] records the presets: unless another change was waiting (`pending`,
/// [`hosts_changed`] read before the write), and only as `written` says them, where the file
/// on disk still says the same.
pub fn hosts_seen_by_you(root: &Path, pending: bool, written: &str) {
    if pending {
        return;
    }
    let locks = super::policy::Locks::of(root);
    let hosts_of = |plane: Plane| plane.in_force(&locks).map(|_| plane.granted_hosts(&locks));
    let wrote = hosts_of(Plane::of(Some(written)));
    if wrote.is_some()
        && wrote == hosts_of(Plane::read(root))
        && let Some(now) = wrote
        && hosts_changed(root).is_some()
    {
        let _ = acknowledge_hosts(root, &now);
    }
}

// ---- your own hosts, as you confirmed them (#1341) -------------------------------------------

/// Your own hosts for the project at `root` that you confirmed in Settings on this machine.
pub fn confirmed_hosts(root: &Path) -> Vec<String> {
    read(root).hosts_mine
}

/// Records `host` as one you confirmed: Settings' Confirm, never a chat (a sandboxed chat cannot
/// write this file). Settings' Add and a block's Allow record it with when ([`add_host`]).
pub fn confirm_host(root: &Path, host: &str) -> io::Result<()> {
    change(root, |held| {
        if !held.hosts_mine.iter().any(|one| one == host) {
            held.hosts_mine.push(host.to_owned());
        }
    })
}

/// Takes `host` off the record, and when it was added with it: Settings' Remove.
pub fn unconfirm_host(root: &Path, host: &str) -> io::Result<()> {
    change(root, |held| {
        held.hosts_mine.retain(|one| one != host);
        held.hosts_added.retain(|one| one.host != host);
    })
}

/// **What added one of your own hosts** (#6172, R65).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddedBy {
    /// You, with Settings' Add.
    You,
    /// A block's Allow, in a chat.
    Block,
}

impl AddedBy {
    /// The word the record and the window say it by.
    pub fn word(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Block => "block",
        }
    }
}

/// When, and by what, one of your own hosts was added on this machine (#6172).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HostAdded {
    /// The host, as [`super::hosts::Host`] spells it.
    pub host: String,
    /// When, in seconds since 1970.
    pub at: u64,
    /// What added it.
    pub by: AddedBy,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// **Records `host` as one you added now, by `by`**: confirmed ([`confirm_host`]) and when it was
/// added, in one write, so a host is never confirmed without its when. An earlier record of when
/// is replaced.
pub fn add_host(root: &Path, host: &str, by: AddedBy) -> io::Result<()> {
    let at = crate::halt::now();
    change(root, |held| {
        if !held.hosts_mine.iter().any(|one| one == host) {
            held.hosts_mine.push(host.to_owned());
        }
        let added = HostAdded {
            host: host.to_owned(),
            at,
            by,
            rest: Unknown::default(),
        };
        in_place_of(&mut held.hosts_added, |one| one.host == host, added);
    })
}

/// When, and by what, each of your own hosts at `root` was added, where that is recorded.
pub fn hosts_added(root: &Path) -> Vec<HostAdded> {
    read(root).hosts_added
}

/// **Takes off the record each host of yours that `local`, this machine's settings file as
/// Settings read or wrote it (`None`: there is none), no longer lists** (#1405), so the record
/// cannot grow without end, and a host taken out of the file by hand and written there again
/// later grants nothing until it is confirmed again.
///
/// Never a live grant: a host grants only while the file lists it and the record holds it
/// ([`super::hosts::personal`]), and only hosts the file does not list go. A file that is not
/// TOML lists nothing purlis can tell, grants nothing while it is so, and takes nothing off.
/// The record is written only when a host goes. Answers how many went.
pub fn forget_hosts_not_in(root: &Path, local: Option<&str>) -> io::Result<usize> {
    let listed: Vec<String> = match local.map(str::parse::<toml::Table>) {
        None => Vec::new(),
        Some(Ok(table)) => super::hosts::of_table(Some(&table))
            .iter()
            .map(ToString::to_string)
            .collect(),
        Some(Err(_)) => return Ok(0),
    };
    let goes = |held: &OnDisk| {
        held.hosts_mine
            .iter()
            .filter(|one| !listed.contains(one))
            .count()
    };
    let held = read(root);
    if goes(&held) == 0
        && held
            .hosts_added
            .iter()
            .all(|one| listed.contains(&one.host))
    {
        return Ok(0);
    }
    let mut gone = 0;
    change(root, |held| {
        gone = goes(held);
        held.hosts_mine.retain(|one| listed.contains(one));
        held.hosts_added.retain(|one| listed.contains(&one.host));
    })?;
    Ok(gone)
}

// ---- your own levels, as you set or confirmed them (#2071) ------------------------------------

/// **Your answer to the project's sandbox off** (#2071, SO-8; #2156): whether you accepted
/// it or kept the sandbox on. It is for the off as purlis saw it, never for a commit.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TeamOffAnswer {
    pub accepted: bool,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// Your answer to the project's sandbox off at `root`, where you gave one.
pub fn team_off_answer(root: &Path) -> Option<TeamOffAnswer> {
    read(root).team_off
}

/// Keeps your answer to the project's sandbox off: the window's Accept, Keep it on for me, or a
/// change of mind in Settings, never a chat (a sandboxed chat cannot write this file).
pub fn answer_team_off(root: &Path, answer: TeamOffAnswer) -> io::Result<()> {
    change(root, |held| held.team_off = Some(answer))
}

/// Lets your answer to the project's sandbox off go: purlis read the project's file not turning
/// the sandbox off, so an off that comes back is asked again.
pub fn forget_team_off(root: &Path) -> io::Result<()> {
    change(root, |held| held.team_off = None)
}

/// The kind an accepted policy is sealed as.
const POLICY_KIND: &str = "policy-accepted";

/// An accepted policy as its seal covers it: its counter, then `family=mode` pairs in key
/// order.
fn policy_text(counter: u64, accepted: &std::collections::BTreeMap<String, String>) -> String {
    let pairs = accepted
        .iter()
        .map(|(family, mode)| format!("{family}={mode}"))
        .collect::<Vec<_>>()
        .join(",");
    format!("{counter};{pairs}")
}

/// **What the keyring anchors a plane's sealed answers by**: a digest of its path alone (the M75
/// review, round 3). Never the clone key, which carries the identity of `.git`: a chat that
/// copies `.git` aside and back would get a new clone key, no anchor, and read as a fresh
/// install. Under the same path, a clone key with no record is a record gone.
///
/// **The path as the plane is reached, its last folder not followed** ([`anchored_path`], the
/// review of #7113): the folders above it are resolved, so one plane spelled two ways is one
/// anchor, but a plane moved away and a link left at its old path keeps the old path's anchor.
/// So the anchor of every answer sealed there is still asked for, and a record taken away with
/// the move reads as broken, never as a fresh install. A plane moved with no link left is
/// another path, which no anchor speaks for: what a stable plane id and a machine-level registry
/// of anchored planes close (#7015).
pub fn anchor_key(root: &Path) -> String {
    use sha2::Digest;
    let path = anchored_path(root);
    let mut key = crate::extension::hex(&sha2::Sha256::digest(path.as_os_str().as_encoded_bytes()));
    key.truncate(32);
    key
}

/// The path [`anchor_key`] digests: `root`'s parent resolved, then its own name, never followed.
/// A root with no name of its own (`/`, or one ending in `..`) is resolved whole.
fn anchored_path(root: &Path) -> std::path::PathBuf {
    let absolute = std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf());
    match (absolute.parent(), absolute.file_name()) {
        (Some(parent), Some(name)) if !absolute.ends_with("..") => super::real(parent).join(name),
        _ => super::real(root),
    }
}

/// **What this machine keeps of the person's acceptance of the project's `[policy]`** (Q308a,
/// Q308b, and the review of #6992).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyAccepted {
    /// Nothing was ever kept for this clone: the shipped default stands.
    Never,
    /// What they accepted, its seal holding, and the keyring's copy of the seal too.
    Held(std::collections::BTreeMap<String, String>),
    /// One was kept, and what is here now is not it: gone, edited, an older copy put back, a
    /// newer build's file, or a process that cannot verify it. Read as `strict` until the person
    /// accepts again.
    Broken,
}

/// **This person's acceptance of the project's `[policy]` at `root`.** The file's own seal must
/// hold, and so must the copy of that seal the app keeps in the keyring
/// ([`crate::secrets::seal::keep`]): an older sealed record put back (its counter is behind) or
/// one removed reads as [`PolicyAccepted::Broken`] wherever the keyring remembers one was kept.
pub fn policy_accepted_record(root: &Path) -> PolicyAccepted {
    policy_accepted_as_read(root).0
}

/// [`policy_accepted_record`], and **the record's counter from the same read** (the review of
/// #8700): what a tightening decided over this record is kept only over it
/// ([`keep_tightening`]), so a press that lands after this read is never sealed over.
pub fn policy_accepted_as_read(root: &Path) -> (PolicyAccepted, u64) {
    // A tightening the keyring did not take, kept again first where its time has come (#8684).
    keep_unkept_again(root);
    // Never half-way through a keep ([`KEEPING`]): taken after the try above, which keeps. A
    // keep that panicked leaves the lock poisoned and is read past: the seals below still decide,
    // so a half-made keep reads as Broken, which is strict, never as accepted.
    let _settled = KEEPING
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let as_read = accepted_now(root);
    if as_read.0 != PolicyAccepted::Broken || !crate::secrets::seal::can_seal() {
        return as_read;
    }
    // The window and the project's session host each keep and read acceptances (#10617), and
    // [`KEEPING`] settles only this process: a Broken read is read again once no other process is
    // half-way through a keep.
    let _alone = keep_lock();
    accepted_now(root)
}

/// The lock a keep holds against purlis's other processes ([`keep_over`]).
const KEEP_LOCK: &str = "policy-accepted.lock";

fn keep_lock() -> Option<crate::machine::Lock> {
    config_home().map(|home| crate::machine::Lock::named(&home, KEEP_LOCK))
}

/// [`policy_accepted_as_read`]'s read, under [`KEEPING`].
fn accepted_now(root: &Path) -> (PolicyAccepted, u64) {
    let held = match read_or_why(root) {
        // What was accepted is in a file this build does not read: strict, whether or not the
        // keyring kept one (#10696).
        Err(NotHeld::Newer) => return (PolicyAccepted::Broken, 0),
        held => held.unwrap_or_default(),
    };
    let counter = held.policy_counter;
    // A seal key another program made seals nothing (the re-review of #6992, S4).
    if crate::secrets::seal::key_is_foreign() {
        return (PolicyAccepted::Broken, counter);
    }
    let clone = anchor_key(root);
    let sealed = match (&held.policy_accepted, &held.policy_seal) {
        (Some(accepted), Some(seal)) => {
            let text = policy_text(held.policy_counter, accepted);
            crate::secrets::seal::holds(seal, POLICY_KIND, &clone, &text).then_some(text)
        }
        _ => None,
    };
    let kept = sealed.as_deref().map_or_else(
        || crate::secrets::seal::kept_holds(POLICY_KIND, &clone, ""),
        |text| crate::secrets::seal::kept_holds(POLICY_KIND, &clone, text),
    );
    let record = match (sealed, kept, held.policy_accepted) {
        // Sealed, and the keyring keeps this very one. A sealed record with no anchor is one
        // the keyring never saw kept, or whose anchor was taken away: broken (the re-review of
        // #6992), since the app keeps the anchor before it writes any record.
        (Some(_), Some(true), Some(accepted)) => {
            note_sealed(&clone);
            PolicyAccepted::Held(accepted)
        }
        // Nothing here, and the keyring never kept one either. Where the key does not read,
        // nothing verifies and the keyring's marker alone says whether one was kept (#7153): a
        // record taken away then is broken, never the shipped default, so no accepted deny is
        // dropped.
        // A plane whose acceptance was sealed with a key purlis has replaced since is never
        // read as never accepted (#7714): its anchor went with the old key. The list counts
        // here whether or not it holds, since it can only keep a plane broken.
        (None, None, None)
            if !crate::secrets::seal::replaced().lists(&[POLICY_KIND], &clone)
                && (crate::secrets::seal::can_seal()
                    || no_keyring_at(root)
                    || !crate::secrets::seal::kept_exists(POLICY_KIND, &clone)) =>
        {
            PolicyAccepted::Never
        }
        _ => PolicyAccepted::Broken,
    };
    (record, counter)
}

/// [`policy_accepted_record`]'s held acceptance, where there is one.
pub fn policy_accepted(root: &Path) -> Option<std::collections::BTreeMap<String, String>> {
    match policy_accepted_record(root) {
        PolicyAccepted::Held(accepted) => Some(accepted),
        PolicyAccepted::Never | PolicyAccepted::Broken => None,
    }
}

/// **Whether the app found no keyring as it started and the plane at `root` says none was ever
/// used here** (#7153): no sealed record on this machine, this file's or the nevers'
/// ([`crate::dispatchnever::sealed_here`]). Only then is nothing kept, a declared gap the
/// window says. Where a sealed record is there, a keyring was used, so no keyring now is one
/// whose start-up failed (keyring 4 does not try again in the same process): what it may hold
/// is unknown, never none.
///
/// What this does not catch: every sealed record taken away along with the keyring's start-up
/// failing, which reads as a machine that never had a keyring.
pub fn no_keyring_at(root: &Path) -> bool {
    crate::secrets::seal::no_keyring()
        && !sealed_here(root)
        && !crate::dispatchnever::sealed_here(root)
}

/// The folder of the markers [`mark_sealed`] leaves, in this machine's purlis folder.
const SEALED_MARKERS: &str = "sealed-planes";

/// The marker for the plane at `root`: one empty file named by [`anchor_key`], which, unlike the
/// clone key, a chat that moves `.git` aside and back does not change (#7164). `None` where
/// there is no config home.
pub(crate) fn sealed_marker(root: &Path) -> Option<PathBuf> {
    marker_for(&anchor_key(root))
}

fn marker_for(anchor: &str) -> Option<PathBuf> {
    config_home().map(|home| crate::machine::dir(&home).join(SEALED_MARKERS).join(anchor))
}

/// **Notes on this machine that a seal was kept for the plane anchored by `anchor`** (#7164):
/// before a seal is made (by [`accept_policy`], [`change_sealing`] and the nevers' own write), so
/// a keyring that did not start later is read as one that failed, wherever `.git` has been.
/// Refused where it cannot be written: nothing is sealed that the evidence would not follow.
pub(crate) fn mark_sealed(anchor: &str) -> io::Result<()> {
    let Some(marker) = marker_for(anchor) else {
        return Ok(());
    };
    if matches!(marker.try_exists(), Ok(true)) {
        return Ok(());
    }
    if let Some(folder) = marker.parent() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
        }
        #[cfg(not(unix))]
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&marker, b"")
}

/// **Whether the plane at `root` had its acceptance sealed with a seal key purlis has replaced
/// since** (#7714), and has not been accepted again: the kept fact that its acceptance broke
/// because purlis replaced its key, never because something edited its record. Only where the
/// keyring's list holds under the key of now ([`crate::secrets::seal::Replaced::holds_for`]): a
/// list that does not hold, or that another program made, gives no plane these words. The
/// person's next acceptance takes the plane off the list, so a record edited after that reads as
/// edited again. Enforced as broken all the same.
///
/// What this does not catch: a record of such a plane edited before it is accepted again, which
/// no key here can tell from one sealed with the old key, which is gone.
pub fn broken_by_a_new_key(root: &Path) -> bool {
    !crate::secrets::seal::key_is_foreign()
        && crate::secrets::seal::replaced().vouches(&[POLICY_KIND], &anchor_key(root))
        && policy_accepted_record(root) == PolicyAccepted::Broken
}

/// **The seal's key replaced where it is another program's** (#7714): the window's press, before
/// it accepts. Every plane whose acceptance or nevers the keyring anchors is kept on the list of
/// planes the old key anchored before any anchor goes, so each reads as broken because of the
/// new key, and none as never accepted or as no nevers (#7734's review, F2 and F3); then every
/// item under the seal's service is replaced and a new key made
/// ([`crate::secrets::seal::renew_key`]), which macOS may ask the person to allow. `Ok(false)`
/// where the key is the app's own, and nothing is replaced. A press refused or cut short is safe
/// to press again: the old key goes last.
pub fn renew_seal_key() -> io::Result<bool> {
    let [live, whole] = crate::dispatchnever::ANCHOR_KINDS;
    // The kept pool answers too, so each says why it asks again (#9741).
    let pools = crate::poollogins::ANCHOR_KIND;
    crate::secrets::seal::renew_key(&[POLICY_KIND, live, whole, pools]).map_err(io::Error::other)
}

/// [`mark_sealed`] where a seal has just been read and verified with the key, so a plane sealed
/// before markers existed gets its own at its first verified read (#7164). Best effort: a read
/// that cannot write one (a sandboxed chat's) is not refused, and the next verified read tries
/// again.
pub(crate) fn note_sealed(anchor: &str) {
    let _ = mark_sealed(anchor);
}

/// Whether this machine's file for the project at `root` carries a seal the app made: an
/// acceptance of `[policy]`, or a set of dispatch answers sealed at least once. A file that is
/// there and does not read may carry one.
fn sealed_here(root: &Path) -> bool {
    // The marker follows the plane's path, so a `.git` moved aside and back, which changes the
    // clone key and with it the file below, does not take the evidence away (#7164).
    if sealed_marker(root).is_some_and(|marker| !matches!(marker.try_exists(), Ok(false))) {
        return true;
    }
    let file = path(root);
    if file.as_os_str().is_empty() {
        return false;
    }
    let Ok(text) = std::fs::read_to_string(&file) else {
        return file.exists();
    };
    held_in(&text).map_or(true, |held| {
        held.policy_seal.is_some()
            || held.policy_counter > 0
            || held.dispatch_sealed.generation > 0
            || !held.dispatch_sealed.is_empty()
    })
}

/// **Whether an acceptance was kept for `root` that does not hold now** (Q308b): edited, removed,
/// copied from another clone, an older copy put back, or written by something other than the
/// app. What a Notice says; never re-sealed in bulk, only replaced by the person's press.
pub fn policy_unsealed(root: &Path) -> bool {
    policy_accepted_record(root) == PolicyAccepted::Broken
}

/// Keeps `accepted` as what this person accepted of the project's `[policy]` at `root`, sealed,
/// its counter one past the last, and the seal's copy kept in the keyring: at a chat start or any
/// read in the app for a tightening, which needs no press, and at the window's press for a
/// loosening. Refused where this process cannot seal (it is not the app), so nothing is kept that
/// would not hold. Never a chat (a sandboxed chat cannot write this file).
pub fn accept_policy(
    root: &Path,
    accepted: std::collections::BTreeMap<String, String>,
) -> io::Result<()> {
    keep_over(root, accepted, None).map(|_| ())
}

/// [`accept_policy`], and where `over` names a counter, **only over the record that has it**
/// (the review of #8700): the counter is read again under [`KEEPING`], so a press or another
/// keep made since, on any thread, is never sealed over, and the tightening noted for a later
/// try at that counter is dropped. Whether it was kept.
fn keep_over(
    root: &Path,
    accepted: std::collections::BTreeMap<String, String>,
    over: Option<u64>,
) -> io::Result<bool> {
    // One at a time in this process (#8684): the keyring item is made again by a delete and an
    // add, so two keeps of the same anchor at once (two reads at a launch) can each find the
    // other's item in the way, and both fail with the anchor gone.
    let _keeping = KEEPING
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // And one at a time across purlis's processes (#10617), taken after, as a read does.
    let _alone = keep_lock();
    let clone = anchor_key(root);
    if let Some(counter) = over
        && read(root).policy_counter != counter
    {
        let mut unkept = unkept();
        if unkept.get(&clone).is_some_and(|was| was.counter == counter) {
            unkept.remove(&clone);
        }
        return Ok(false);
    }
    keep_accepted(root, &clone, accepted)?;
    unkept().remove(&clone);
    Ok(true)
}

/// [`accept_policy`]'s body, under [`KEEPING`].
fn keep_accepted(
    root: &Path,
    clone: &str,
    accepted: std::collections::BTreeMap<String, String>,
) -> io::Result<()> {
    // The key read again where it was not the app's own (#7073): one another program made, which
    // the person has deleted since, or a keyring that answers now. Where it is still another
    // program's, the sentence offers the press that replaces it (#7714).
    crate::secrets::seal::ready_to_seal().map_err(io::Error::other)?;
    just_before(Keep::Lock);
    // The whole keep under the file's lock, which refuses a newer build's file first: an anchor
    // kept for a record this build then does not write would leave that build's own record behind
    // it (#10696).
    change_or_not(root, &[], |held| {
        let counter = held.policy_counter + 1;
        let text = policy_text(counter, &accepted);
        let seal = crate::secrets::seal::sealed(POLICY_KIND, clone, &text).ok_or_else(|| {
            io::Error::other("only purlis's app can accept a policy, and it could not seal it")
        })?;
        // Noted before the seal is kept, and only where one can be (#7164).
        mark_sealed(clone)?;
        // The anchor first (the M75 review, round 2): the newest the app has seen is in the
        // keyring before the record says it, so a record that does not reach it, or one restored
        // from before, reads as strict.
        if let Err(why) = crate::secrets::seal::keep(POLICY_KIND, clone, &text) {
            return Err(io::Error::other(format!(
                "{NOT_KEPT}, so nothing was accepted (the keyring said: {why})"
            )));
        }
        just_before(Keep::Record);
        held.policy_accepted = Some(accepted);
        held.policy_seal = Some(seal);
        held.policy_counter = counter;
        Ok(())
    })?;
    // Sealed with the key of now: a record that does not hold from here on is said as edited
    // (#7714). Best effort, as the acceptance is kept already.
    if let Err(why) = crate::secrets::seal::unlist_replaced(&[POLICY_KIND], clone) {
        tracing::warn!("purlis: the plane was not taken off the list of the old seal key ({why})");
    }
    Ok(())
}

/// What [`accept_policy`] says where the keyring did not take the acceptance's seal.
const NOT_KEPT: &str = "purlis could not keep the acceptance's seal in the keyring";

/// Keeps [`accept_policy`] to one at a time in this process (#8684), and **keeps every read of
/// the acceptance from landing half-way through one** ([`policy_accepted_as_read`]): a keep
/// writes the keyring's anchor before the record, and a read between the two finds an anchor
/// with no record to match, which is Broken. A chat that started on that read ran `strict` for
/// its life, every dispatch denied (#8801's scenario host). Reads share it; a keep holds it
/// alone. No read path keeps while it holds it: [`keep_unkept_again`] runs before it is taken.
static KEEPING: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// **A tightening the app kept as accepted and the keyring did not take** (#8684): what is kept
/// again on a later read ([`keep_tightening`], [`keep_unkept_again`]).
struct Unkept {
    /// What was to be kept as accepted.
    accepted: std::collections::BTreeMap<String, String>,
    /// The record's counter when it was not kept: a record that moved since was kept by
    /// something else (the person's press), and this is dropped.
    counter: u64,
    /// What the keyring said.
    why: String,
    /// How many times it was not kept.
    tries: u32,
    /// When it is kept again at the earliest.
    next: std::time::Instant,
}

/// Each tightening not kept, by the plane's anchor ([`anchor_key`]): in the app's memory only,
/// for its run, so no store (ADR 0069).
static UNKEPT: std::sync::Mutex<std::collections::BTreeMap<String, Unkept>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn unkept() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Unkept>> {
    UNKEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Keeps `accepted` as accepted where it tightens what was, with no press** ([`accept_policy`]),
/// and where the keyring does not take it, **keeps it again on a later read** (#8684): a keychain
/// that was locked at the launch, or refused an access a moment, is reached once it answers, and
/// the acceptance holds again without a press. The keyring's item is made again by a delete and
/// an add, so one it refused may have taken the anchor that held with it: the acceptance reads
/// as Broken, which is strict, until the keep goes through, and the window says why
/// ([`seal_not_kept`]).
///
/// Never for the person's press, whose failure is said to them at once, and which is never
/// made later behind their back.
///
/// `counter` is the record's as `accepted` was decided over it ([`policy_accepted_as_read`]):
/// kept only over that record (the review of #8700), so a press or another keep made since
/// stands, and nothing is kept or tried again.
pub fn keep_tightening(
    root: &Path,
    accepted: std::collections::BTreeMap<String, String>,
    counter: u64,
) -> io::Result<()> {
    just_before(Keep::Tightening);
    match keep_over(root, accepted.clone(), Some(counter)) {
        Ok(true) => Ok(()),
        Ok(false) => {
            tracing::info!(
                "purlis: the accepted policy was kept since it was read; the tightening read \
                 before it is not kept over it"
            );
            Ok(())
        }
        Err(why) => {
            note_unkept(root, accepted, counter, why.to_string());
            Err(why)
        }
    }
}

/// Notes a tightening the keyring did not take over the record at `counter`, for
/// [`keep_unkept_again`].
fn note_unkept(
    root: &Path,
    accepted: std::collections::BTreeMap<String, String>,
    counter: u64,
    why: String,
) {
    let clone = anchor_key(root);
    let mut unkept = unkept();
    let tries = unkept
        .get(&clone)
        .filter(|was| was.counter == counter)
        .map_or(0, |was| was.tries)
        + 1;
    unkept.insert(
        clone,
        Unkept {
            accepted,
            counter,
            why,
            tries,
            next: std::time::Instant::now() + crate::secrets::seal::backoff(tries),
        },
    );
}

/// **The tightening the keyring did not take for the plane at `root`, kept again where its
/// backoff has passed** (#8684), before the acceptance is read. Dropped where the record moved
/// since (the person's press kept another). Nothing where none waits, so every process but the
/// app, which never notes one, reads as before.
fn keep_unkept_again(root: &Path) {
    // Nothing to look up on the way of every read where nothing waits.
    if unkept().is_empty() {
        return;
    }
    let clone = anchor_key(root);
    let (accepted, counter) = {
        let unkept = unkept();
        match unkept.get(&clone) {
            Some(was) if std::time::Instant::now() >= was.next => {
                (was.accepted.clone(), was.counter)
            }
            _ => return,
        }
    };
    just_before(Keep::Retry);
    match keep_over(root, accepted.clone(), Some(counter)) {
        Ok(false) => tracing::info!(
            "purlis: the accepted policy was kept since a tightening was not; that tightening is \
             not kept over it"
        ),
        Ok(true) => tracing::info!(
            "purlis: the accepted policy was kept on a later try, after the keyring had not taken \
             its seal; the acceptance holds again"
        ),
        Err(why) => {
            tracing::warn!(
                "purlis: the accepted policy was not kept again ({why}); it is tried again later"
            );
            note_unkept(root, accepted, counter, why.to_string());
        }
    }
}

/// **Why this machine's acceptance of the project at `root` is not kept** (#8684): what the
/// keyring said where it did not take a tightening's seal, until it is kept on a later try or
/// the person accepts again. What the window says beside Broken. None in any process but the
/// app.
pub fn seal_not_kept(root: &Path) -> Option<String> {
    if unkept().is_empty() {
        return None;
    }
    unkept().get(&anchor_key(root)).map(|was| was.why.clone())
}

/// **Which keep a test's step runs just before** ([`run_just_before_for_this_test`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Keep {
    /// [`keep_tightening`]'s keep, after the read its tightening was resolved from.
    Tightening,
    /// [`keep_unkept_again`]'s keep of a tightening not kept before.
    Retry,
    /// Any keep, before it takes the file's lock ([`keep_accepted`]).
    Lock,
    /// Any keep's record, written once the keyring holds its anchor ([`keep_accepted`]).
    Record,
}

#[cfg(test)]
type Step = (Keep, Box<dyn FnOnce()>);

#[cfg(test)]
thread_local! {
    static JUST_BEFORE: std::cell::RefCell<Option<Step>> = const { std::cell::RefCell::new(None) };
}

/// **Runs `step` once, on this thread, just before the next keep of kind `keep`** (the review
/// of #8700): what another thread of the app (the person's press, another read's keep) could do
/// at that moment, made to happen there every time.
#[cfg(test)]
pub(crate) fn run_just_before_for_this_test(keep: Keep, step: impl FnOnce() + 'static) {
    JUST_BEFORE.with_borrow_mut(|was| *was = Some((keep, Box::new(step))));
}

/// The test's step for `keep`, where one waits ([`run_just_before_for_this_test`]). Taken before
/// it runs, so a keep the step makes runs no step.
#[cfg(test)]
fn just_before(keep: Keep) {
    let step = JUST_BEFORE.with_borrow_mut(|was| {
        if was.as_ref().is_some_and(|(at, _)| *at == keep) {
            was.take().map(|(_, step)| step)
        } else {
            None
        }
    });
    if let Some(step) = step {
        step();
    }
}

/// Nothing runs outside tests.
#[cfg(not(test))]
fn just_before(_: Keep) {}

/// **A test's backoff has passed** for the plane at `root`: its next read keeps it again.
#[cfg(test)]
pub(crate) fn backoff_passed_for_this_test(root: &Path) {
    if let Some(was) = unkept().get_mut(&anchor_key(root)) {
        was.next = std::time::Instant::now();
    }
}

/// The upstream commit purlis's own fetch of the project at `root` found, where one was kept.
pub fn fetched_upstream(root: &Path) -> Option<String> {
    read(root).upstream_fetched
}

/// Keeps `commit` as the upstream commit purlis's own fetch of the project found: the fetch's,
/// never a chat's (a sandboxed chat cannot write this file).
pub fn keep_fetched_upstream(root: &Path, commit: &str) -> io::Result<()> {
    if fetched_upstream(root).as_deref() == Some(commit) {
        return Ok(());
    }
    change(root, |held| held.upstream_fetched = Some(commit.to_owned()))
}

/// Your own levels for the project at `root` that you set or confirmed in Settings on this
/// machine.
pub fn confirmed_levels(root: &Path) -> super::personal::Personal {
    read(root).levels_mine
}

/// Changes the record of your levels: Settings' save and Confirm, never a chat (a sandboxed
/// chat cannot write this file).
pub fn change_levels(
    root: &Path,
    how: impl FnOnce(&mut super::personal::Personal),
) -> io::Result<()> {
    change(root, |held| how(&mut held.levels_mine))
}

// ---- the folders you let every chat write (#1342) --------------------------------------------

/// The folders you let every chat of the project at `root` write on this machine, as granted.
/// [`super::Compiled::granted`] judges each again before a start compiles it in.
pub fn granted_writes(root: &Path) -> Vec<std::path::PathBuf> {
    read(root)
        .writes_mine
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect()
}

/// Lets every chat of the project at `root` write `folder` on this machine: a block's Notice,
/// never a chat (a sandboxed chat cannot write this file). `folder` is one
/// [`super::grant::write`] took.
pub fn grant_write(root: &Path, folder: &Path) -> io::Result<()> {
    let folder = folder.display().to_string();
    change(root, |held| {
        if !held.writes_mine.contains(&folder) {
            held.writes_mine.push(folder);
        }
    })
}

/// Takes `folder` off what you let every chat write: Settings' Revoke.
pub fn revoke_write(root: &Path, folder: &Path) -> io::Result<()> {
    let folder = folder.display().to_string();
    change(root, |held| {
        held.writes_mine.retain(|one| *one != folder);
        held.granted
            .retain(|made| !(made.what == "write" && made.target == folder));
    })
}

// ---- the sockets and services you let every chat reach (D-sock-2) ---------------------------

/// The local sockets you let every chat of the project at `root` connect to on this machine.
/// [`super::Compiled::granted`] judges each again before a start compiles it in.
pub fn granted_sockets(root: &Path) -> Vec<std::path::PathBuf> {
    read(root)
        .sockets_mine
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect()
}

/// Lets every chat of the project at `root` connect to `socket` on this machine: a block's
/// Notice, never a chat (a sandboxed chat cannot write the config home). `socket` is one
/// [`super::services::socket`] took.
pub fn grant_socket(root: &Path, socket: &Path) -> io::Result<()> {
    let socket = socket.display().to_string();
    change(root, |held| {
        if !held.sockets_mine.contains(&socket) {
            held.sockets_mine.push(socket);
        }
    })
}

/// Takes `socket` off what you let every chat connect to: Settings' Remove.
pub fn revoke_socket(root: &Path, socket: &Path) -> io::Result<()> {
    let socket = socket.display().to_string();
    change(root, |held| {
        held.sockets_mine.retain(|one| *one != socket);
        held.granted
            .retain(|made| !(made.what == "socket" && made.target == socket));
    })
}

/// The system services you let every chat of the project at `root` look up on this machine.
pub fn granted_services(root: &Path) -> Vec<String> {
    read(root).services_mine
}

/// Lets every chat of the project at `root` look up `service` on this machine. `service` is
/// one [`super::services::service`] took.
pub fn grant_service(root: &Path, service: &str) -> io::Result<()> {
    change(root, |held| {
        if !held.services_mine.iter().any(|one| one == service) {
            held.services_mine.push(service.to_owned());
        }
    })
}

/// Takes `service` off what you let every chat look up: Settings' Remove.
pub fn revoke_service(root: &Path, service: &str) -> io::Result<()> {
    change(root, |held| {
        held.services_mine.retain(|one| one != service);
        held.granted
            .retain(|made| !(made.what == "service" && made.target == service));
    })
}

/// The services on this Mac you let every chat of the project at `root` connect to, each by its
/// port (qw384). [`super::Compiled::granted`] judges each again before a start compiles it in.
pub fn granted_ports(root: &Path) -> Vec<u16> {
    read(root).ports_mine
}

/// Lets every chat of the project at `root` connect to the service on this Mac at `port`: a
/// block's Notice, never a chat. `port` is one [`super::localport::port`] took.
pub fn grant_port(root: &Path, port: u16) -> io::Result<()> {
    change(root, |held| {
        if !held.ports_mine.contains(&port) {
            held.ports_mine.push(port);
        }
    })
}

/// Takes `port` off what you let every chat connect to: Settings' Remove.
pub fn revoke_port(root: &Path, port: u16) -> io::Result<()> {
    let target = port.to_string();
    change(root, |held| {
        held.ports_mine.retain(|one| *one != port);
        held.granted
            .retain(|made| !(made.what == "port" && made.target == target));
    })
}

/// The ports of this Mac's loopback you let every chat of the project at `root` listen on
/// (#2019). [`super::Compiled::granted`] judges each again before a start compiles it in.
pub fn granted_listens(root: &Path) -> Vec<u16> {
    read(root).listens_mine
}

/// Lets every chat of the project at `root` listen on `port` of this Mac's loopback: a block's
/// Notice, never a chat. `port` is one [`super::localport::port`] took.
pub fn grant_listen(root: &Path, port: u16) -> io::Result<()> {
    change(root, |held| {
        if !held.listens_mine.contains(&port) {
            held.listens_mine.push(port);
        }
    })
}

/// Takes `port` off what you let every chat listen on: Settings' Remove.
pub fn revoke_listen(root: &Path, port: u16) -> io::Result<()> {
    let target = port.to_string();
    change(root, |held| {
        held.listens_mine.retain(|one| *one != port);
        held.granted
            .retain(|made| !(made.what == "listen" && made.target == target));
    })
}

// ---- what the project expects, as this machine was asked about it ---------------------------

/// **One declared item the person here answered about** (#1927): the item as the committed
/// file writes it, and each name it was shown under when they answered (the socket as the
/// kernel named it then, links resolved; a service's own name). A declared path can come to
/// lead to another socket, and an answer is to what was shown: under a name never answered it
/// is asked about again. **An answer, never a grant.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Answered {
    pub written: String,
    /// Oldest first, at most [`MOST_NAMES_ANSWERED`].
    #[serde(default)]
    pub named: Vec<String>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

/// The most names kept for one declared path: enough that a path moving between a few
/// sockets asks once for each, and few enough that what a repository's link can make this
/// machine keep stays small. Past it the oldest goes, and is asked about again.
pub const MOST_NAMES_ANSWERED: usize = 8;

/// What the person here answered about what the project at `root` expects: empty before the
/// first answer. An older build's record, of the declared items alone, reads as each answered
/// under the name it is written by.
pub fn expects_answered(root: &Path) -> Vec<Answered> {
    let held = read(root);
    held.expects_answered.unwrap_or_else(|| {
        held.expects_seen
            .unwrap_or_default()
            .into_iter()
            .map(|written| Answered {
                named: vec![written.clone()],
                written,
                rest: Default::default(),
            })
            .collect()
    })
}

/// The declared items the person here answered about, each as the file writes it.
pub fn expects_seen(root: &Path) -> Vec<String> {
    expects_answered(root)
        .into_iter()
        .map(|one| one.written)
        .collect()
}

/// Records that the person answered the question about `shown`: each item as the committed
/// file writes it, with the name it was shown under. An item not among them is forgotten, so
/// one declared later is asked about; an item answered before keeps the names it was answered
/// under ([`MOST_NAMES_ANSWERED`]), so a path that goes back to a socket already answered is
/// not asked about twice. Nothing is granted.
pub fn acknowledge_expects(root: &Path, shown: &[(String, String)]) -> io::Result<()> {
    change(root, |held| {
        let before = held.expects_answered.take().unwrap_or_else(|| {
            held.expects_seen
                .take()
                .unwrap_or_default()
                .into_iter()
                .map(|written| Answered {
                    named: vec![written.clone()],
                    written,
                    rest: Default::default(),
                })
                .collect()
        });
        held.expects_seen = None;
        let mut now: Vec<Answered> = Vec::new();
        for (written, named) in shown {
            let at = now
                .iter()
                .position(|one| one.written == *written)
                .unwrap_or_else(|| {
                    let was = before.iter().find(|one| one.written == *written);
                    now.push(was.cloned().unwrap_or_else(|| Answered {
                        written: written.clone(),
                        named: Vec::new(),
                        rest: Unknown::default(),
                    }));
                    now.len() - 1
                });
            let names = &mut now[at].named;
            names.retain(|one| one != named);
            names.push(named.clone());
            if names.len() > MOST_NAMES_ANSWERED {
                names.drain(..names.len() - MOST_NAMES_ANSWERED);
            }
        }
        held.expects_answered = Some(now);
    })
}

// ---- the sockets and services you let every project's chats reach (R2) ----------------------

/// The name of this machine's one file for every project, beside the files kept per clone
/// ([`MACHINE_GRANTS`]). A clone's key is sixteen hex characters, so no clone's file is it.
pub const EVERY_PROJECT: &str = "every-project.json";

/// **This machine's file of what you allowed for every project** (the operator's ruling R2 of
/// 2026-10-13, ADR 0093 as amended): the local sockets and system services every sandboxed
/// chat here may reach, whichever project it is in, one opened later too. In purlis's folder
/// in the config home, which every chat is denied writing and no repository brings. An empty
/// path where there is no config home.
pub fn everywhere_path() -> PathBuf {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(file) = TEST_EVERYWHERE.with(|file| file.borrow().clone()) {
        return file;
    }
    config_home()
        .map(|home| {
            crate::machine::dir(&home)
                .join(MACHINE_GRANTS)
                .join(EVERY_PROJECT)
        })
        .unwrap_or_default()
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// A test's seam: the file [`everywhere_path`] answers on this thread, so a test that
    /// allows something for every project writes a file of its own, and no other test's
    /// project takes it. Only a test build has it.
    static TEST_EVERYWHERE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// **A test's file for what is allowed for every project**, on this thread, in place of this
/// machine's; `None` puts the machine's back. Only in a test build.
#[cfg(any(test, feature = "test-support"))]
pub fn everywhere_for_this_test(file: Option<PathBuf>) {
    TEST_EVERYWHERE.with(|held| *held.borrow_mut() = file);
}

/// What [`everywhere_path`] holds.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Everywhere {
    /// The local sockets, each as the kernel names it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sockets: Vec<String>,
    /// The system services, each by its whole name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    services: Vec<String>,
    /// When each was allowed and from which chat, as Settings' Allowed list says it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    granted: Vec<Made>,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    rest: Unknown,
}

fn read_everywhere() -> Everywhere {
    let file = everywhere_path();
    if file.as_os_str().is_empty() {
        return Everywhere::default();
    }
    std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn change_everywhere(how: impl FnOnce(&mut Everywhere)) -> io::Result<()> {
    let file = everywhere_path();
    if file.as_os_str().is_empty() {
        return Err(io::Error::other(
            "this machine has no config home to keep it in",
        ));
    }
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir)?;
    update_kept(&dir, &file, |now| {
        // A file that is not this shape reads as empty, as [`read_everywhere`] reads it: it
        // grants nothing, and the next Allow starts it again.
        let mut held: Everywhere = now
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        how(&mut held);
        serde_json::to_string_pretty(&held)
            .map(|text| Some(format!("{text}\n")))
            .map_err(io::Error::other)
    })
    .map(|_| ())
}

/// The local sockets you let every project's chats connect to on this machine. A start judges
/// each again, for the project it starts in ([`super::Compiled::granted`]).
pub fn sockets_everywhere() -> Vec<PathBuf> {
    read_everywhere()
        .sockets
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

/// The system services you let every project's chats look up on this machine.
pub fn services_everywhere() -> Vec<String> {
    read_everywhere().services
}

/// Lets every project's chats connect to `socket` on this machine, recorded as `made`.
/// `socket` is one [`super::services::socket`] took.
pub fn grant_socket_everywhere(socket: &Path, made: Option<Made>) -> io::Result<()> {
    let socket = socket.display().to_string();
    change_everywhere(|held| {
        if !held.sockets.contains(&socket) {
            held.sockets.push(socket.clone());
        }
        record_everywhere(held, made);
    })
}

/// Lets every project's chats look up `service` on this machine, recorded as `made`.
/// `service` is one [`super::services::service`] took.
pub fn grant_service_everywhere(service: &str, made: Option<Made>) -> io::Result<()> {
    change_everywhere(|held| {
        if !held.services.iter().any(|one| one == service) {
            held.services.push(service.to_owned());
        }
        record_everywhere(held, made);
    })
}

fn record_everywhere(held: &mut Everywhere, made: Option<Made>) {
    if let Some(made) = made {
        let (what, target) = (made.what.clone(), made.target.clone());
        in_place_of(
            &mut held.granted,
            |one| one.what == what && one.target == target,
            made,
        );
    }
}

/// Takes `socket` off what you let every project's chats connect to: Settings' Remove.
pub fn revoke_socket_everywhere(socket: &Path) -> io::Result<()> {
    let socket = socket.display().to_string();
    change_everywhere(|held| {
        held.sockets.retain(|one| *one != socket);
        held.granted
            .retain(|made| !(made.what == "socket" && made.target == socket));
    })
}

/// Takes `service` off what you let every project's chats look up: Settings' Remove.
pub fn revoke_service_everywhere(service: &str) -> io::Result<()> {
    change_everywhere(|held| {
        held.services.retain(|one| one != service);
        held.granted
            .retain(|made| !(made.what == "service" && made.target == service));
    })
}

/// When each grant for every project was made, as recorded.
pub fn made_everywhere() -> Vec<Made> {
    read_everywhere().granted
}

/// The folders you listed as ones chats in the project at `root` may be granted (D-1342-10).
pub fn grantable_folders(root: &Path) -> Vec<std::path::PathBuf> {
    read(root)
        .grantable
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect()
}

/// Lists `folder` as one chats may be granted: Settings, never a chat. `folder` is one
/// [`super::grant::grantable`] took.
pub fn list_grantable(root: &Path, folder: &Path) -> io::Result<()> {
    let folder = folder.display().to_string();
    change(root, |held| {
        if !held.grantable.contains(&folder) {
            held.grantable.push(folder);
        }
    })
}

/// Takes `folder` off that list. A grant already made inside it is judged again at the next
/// start, and no longer reaches a chat.
pub fn unlist_grantable(root: &Path, folder: &Path) -> io::Result<()> {
    let folder = folder.display().to_string();
    change(root, |held| held.grantable.retain(|one| *one != folder))
}

/// Records that `made` was granted here, replacing an earlier record of the same grant.
pub fn record_made(root: &Path, made: Made) -> io::Result<()> {
    change(root, |held| {
        let is = made.clone();
        in_place_of(
            &mut held.granted,
            |one| one.what == is.what && one.target == is.target && one.level == is.level,
            made,
        );
    })
}

/// Takes the record of a grant off, once it is revoked.
pub fn forget_made(root: &Path, what: &str, target: &str, level: &str) -> io::Result<()> {
    change(root, |held| {
        held.granted
            .retain(|one| !(one.what == what && one.target == target && one.level == level));
    })
}

/// Every grant made on this machine that lasts past its chat, as recorded.
pub fn made(root: &Path) -> Vec<Made> {
    read(root).granted
}

// ---- the folders this file names, when the project moves (#1698) ----------------------------

/// **Every folder this file names by its whole path**, as written: your write grants, the
/// folders you listed as ones chats may be granted, and the Granted list's records of write
/// grants. Read through no link, as [`folders_moved`] writes; `Err` with why where the file is
/// reached through one. A file that is not this shape names nothing, as [`read`] reads it.
pub fn folders_named(root: &Path) -> Result<Vec<String>, String> {
    let held = read(root);
    let mut out: Vec<String> = Vec::new();
    for folder in held.writes_mine.into_iter().chain(held.grantable).chain(
        held.granted
            .into_iter()
            .filter(|made| made.what == "write")
            .map(|made| made.target),
    ) {
        if !out.contains(&folder) {
            out.push(folder);
        }
    }
    Ok(out)
}

/// **Each folder this file names that `moved` maps, named as it maps it** (#1698), in the write
/// grants, the listed folders and the Granted list's write records alike, in one write under
/// the file's lock. Only for the local project's move ([`crate::localproject`]), which decides
/// what a folder maps to; one `moved` answers `None` for is left exactly as it is. The file is
/// read and written through no link, and one [`held_in`] does not read is left as it is. How many
/// entries changed.
pub fn folders_moved(root: &Path, moved: impl Fn(&str) -> Option<String>) -> io::Result<usize> {
    let file = path(root);
    let mut changed = 0;
    // This machine's file, in the config home (ADR 0093): held to its own folder.
    update_kept(&machine_folder(root), &file, |now| {
        let Some(mut held) = now.and_then(|text| held_in(text).ok()) else {
            return Ok(None);
        };
        let mut point = |folder: &mut String| {
            if let Some(now) = moved(folder) {
                *folder = now;
                changed += 1;
            }
        };
        held.writes_mine.iter_mut().for_each(&mut point);
        held.grantable.iter_mut().for_each(&mut point);
        held.granted
            .iter_mut()
            .filter(|made| made.what == "write")
            .for_each(|made| point(&mut made.target));
        if changed == 0 {
            return Ok(None);
        }
        held.text().map(Some).map_err(io::Error::other)
    })?;
    Ok(changed)
}

// ---- the vaults you let a persona's chats use (#1430) ---------------------------------------

/// The vaults you let a persona's chats use in the project at `root` on this machine, beside
/// what the vault registry tags. A file that cannot be read grants nothing. Read as
/// [`try_granted_vaults`] reads them (#5857): a field beside them that is off its shape takes none
/// away, so what `authorise` allows is what a link's judge read.
pub fn granted_vaults(root: &Path) -> Vec<VaultGrant> {
    try_granted_vaults(root).unwrap_or_default()
}

/// [`granted_vaults`], or why this machine's file can't be read (#5795): for a judge that must
/// not take "not known" as "none". No file yet, or no config home to keep one in, grants nothing
/// and is no error; a file that is there and does not read, is not one JSON object, or whose vault
/// grants are not their shape, is one. An empty file is one too: purlis never writes one, so it is
/// a file cut short, where `read` would take it as no grants. So is one whose version is newer or
/// is no version ([`version_is_known`]). Beside that only the vault grants are read (#5857): a
/// field beside them that is off its shape says nothing of them.
pub fn try_granted_vaults(root: &Path) -> io::Result<Vec<VaultGrant>> {
    let file = path(root);
    if file.as_os_str().is_empty() {
        return Ok(Vec::new());
    }
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    vaults_in(&serde_json::from_str(&text).map_err(io::Error::other)?)
}

/// Lets `persona`'s chats in the project at `root` use `vault` on this machine: a refused
/// vault's Notice, never a chat (a sandboxed chat cannot write this file, and no line on the
/// hook channel reaches this).
pub fn grant_vault(root: &Path, vault: &str, persona: &str) -> io::Result<()> {
    let grant = VaultGrant {
        vault: vault.to_owned(),
        persona: persona.to_owned(),
        rest: Default::default(),
    };
    change(root, |held| {
        if !held.vaults_mine.contains(&grant) {
            held.vaults_mine.push(grant);
        }
    })
}

// ---- the persona hosts you allowed here (#1362) ----------------------------------------------

/// Each persona whose hosts you allowed in the project at `root` on this machine, with the
/// digest of what you allowed. A file that cannot be read allows nothing.
pub fn allowed_persona_hosts(root: &Path) -> Vec<PersonaHostsAllowed> {
    read(root).persona_hosts_mine
}

/// Marks your Allow of `persona`'s hosts, kept as `digest`, as one whose list has changed
/// since: it grants nothing from now on, and stays listed, with Revoke, until it is allowed anew
/// or revoked. An Allow kept since as another digest, a press made after the read that judged
/// it, is left as it is.
pub fn persona_hosts_changed(root: &Path, persona: &str, digest: &str) -> io::Result<()> {
    change(root, |held| {
        for one in &mut held.persona_hosts_mine {
            if one.persona == persona && one.digest == digest {
                one.changed = true;
            }
        }
    })
}

/// Records that you allowed `persona`'s hosts as the list whose digest is `digest`, replacing
/// any Allow of an older list: the arrival Notice's Allow, checked by
/// [`super::persona::shown_now`] first, never a chat (a sandboxed chat cannot write this file,
/// and no line on the hook channel reaches this).
pub fn allow_persona_hosts(root: &Path, persona: &str, digest: &str) -> io::Result<()> {
    change(root, |held| {
        let allowed = PersonaHostsAllowed {
            persona: persona.to_owned(),
            digest: digest.to_owned(),
            changed: false,
            lines: None,
            rest: Unknown::default(),
        };
        in_place_of(
            &mut held.persona_hosts_mine,
            |one| one.persona == persona,
            allowed,
        );
    })
}

/// **Changes your Allow of `persona`'s hosts and tool lines as it stands** (#10138), in one
/// read and write under the file's lock: `how` is given the Allow kept for it now, if any, and
/// answers what to keep in its place, or `None` to leave it as it is. So a write never rebuilds
/// the entry from an earlier read, and a press made in between is never lost or undone. Answers
/// whether it wrote. The window's press alone, through [`super::persona::keep_line`],
/// [`super::persona::keep_hosts`], [`super::persona::allow_all`], [`super::persona::allow_written`]
/// or [`super::persona::revoke_unlisted`], and the carry-over of a consent already given into the
/// shape of lines; never a chat (a sandboxed chat cannot write this file, and no line on the
/// hook channel reaches this).
pub fn edit_persona_allow(
    root: &Path,
    persona: &str,
    how: impl FnOnce(Option<&PersonaHostsAllowed>) -> Option<PersonaHostsAllowed>,
) -> io::Result<bool> {
    let mut wrote = false;
    change(root, |held| {
        let at = held
            .persona_hosts_mine
            .iter()
            .position(|one| one.persona == persona);
        let Some(kept) = how(at.map(|at| &held.persona_hosts_mine[at])) else {
            return;
        };
        in_place_of(
            &mut held.persona_hosts_mine,
            |one| one.persona == persona,
            kept,
        );
        wrote = true;
    })?;
    Ok(wrote)
}

/// **Drops the Allows kept for `persona`'s tool lines in `gone`** (#10138), each a line's name
/// and the digest it was kept as: a line taken out of the project's file, or changed since, so
/// that it waits, and a line put back later is asked about again. A Refuse stays: it is of that
/// very line, whenever it is listed. A state kept since as another digest, a press made after the
/// read that judged it, stays. An Allow kept in the shape before lines is left as it is.
pub fn drop_persona_lines(root: &Path, persona: &str, gone: &[(String, String)]) -> io::Result<()> {
    change(root, |held| {
        for one in &mut held.persona_hosts_mine {
            if one.persona == persona
                && let Some(lines) = &mut one.lines
            {
                lines.retain(|line| {
                    line.refused
                        || !gone
                            .iter()
                            .any(|(tool, digest)| *tool == line.tool && *digest == line.digest)
                });
            }
        }
    })
}

/// Takes back your Allow of `persona`'s hosts: Settings' Revoke. Answers whether there was one.
/// A chat already running keeps what it started with until it starts again.
pub fn revoke_persona_hosts(root: &Path, persona: &str) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.persona_hosts_mine.len();
        held.persona_hosts_mine.retain(|one| one.persona != persona);
        was = held.persona_hosts_mine.len() != before;
        held.granted
            .retain(|made| !(made.what == PERSONA_HOSTS && made.target == persona));
    })?;
    Ok(was)
}

// ---- Always for a persona's browser (#2241) -----------------------------------------------------

/// Every Always for a persona's browser kept here (#2241), whether or not policy holds it.
pub fn browsers_always(root: &Path) -> Vec<BrowserAlways> {
    read(root).browsers_mine
}

/// **Always for `persona`'s browser**, as kept here (#2241): whether it reaches the open web
/// too. `None` where none is kept. Whether policy holds it is [`browser_always_here`]'s.
pub fn browser_always(root: &Path, persona: &str) -> Option<bool> {
    read(root)
        .browsers_mine
        .into_iter()
        .find(|one| one.persona == persona)
        .map(|one| one.open_web)
}

/// [`browser_always`] **in force under `locks`**: none while an administrator's
/// `allow-scopes` leaves out `you`, the scope it is kept at; it stays kept meanwhile.
pub fn browser_always_here(
    root: &Path,
    persona: &str,
    locks: &super::policy::Locks,
) -> Option<bool> {
    if locks.scope_removed(super::grant::Level::You).is_some() {
        return None;
    }
    browser_always(root, persona)
}

/// Keeps **Always for `persona`'s browser**, reaching the open web too with `open_web`, in place
/// of any kept before (#2241). Whether policy allows it is the caller's to have checked.
pub fn keep_browser_always(root: &Path, persona: &str, open_web: bool) -> io::Result<()> {
    change(root, |held| {
        let always = BrowserAlways {
            persona: persona.to_owned(),
            open_web,
            rest: Unknown::default(),
        };
        in_place_of(
            &mut held.browsers_mine,
            |one| one.persona == persona,
            always,
        );
    })
}

/// Removes **Always for `persona`'s browser** and its Granted record (#2241). Answers whether
/// one was kept.
pub fn revoke_browser_always(root: &Path, persona: &str) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.browsers_mine.len();
        held.browsers_mine.retain(|one| one.persona != persona);
        was = held.browsers_mine.len() != before;
        held.granted
            .retain(|made| !(made.what == BROWSER && made.target == persona));
    })?;
    Ok(was)
}

// ---- browser sites (#2018) ----------------------------------------------------------------------

/// What a [`Made`] record and the audit call a browser site (#2018).
pub const BROWSER_SITE: &str = "browser-site";

/// **The browser sites you allowed for every chat's browser of the project at `root`** (#2018,
/// ruled 2026-10-17): read by the browser's judge and its reach proxy alone, never by a chat's
/// own commands. One this build cannot read is left out, and said in the host's log.
pub fn browser_sites(root: &Path) -> Vec<super::browser_reach::Site> {
    read(root)
        .browser_sites_mine
        .iter()
        .filter_map(|written| match super::browser_reach::Site::parse(written) {
            Ok(site) => Some(site),
            Err(why) => {
                tracing::warn!("purlis: a kept browser site reaches nothing: {why}");
                None
            }
        })
        .collect()
}

/// **Why policy holds the browser site `site` kept at `you`**, where it does (#2018): an
/// administrator's `allow-scopes` leaves `you` out, or never allows its host, though it was
/// allowed before. Held, it reaches no browser and stays kept, as a host kept at a scope is.
pub fn browser_site_held(
    site: &super::browser_reach::Site,
    locks: &super::policy::Locks,
) -> Option<String> {
    browser_site_held_at(site, super::grant::Level::You, locks)
}

/// **Why policy holds the browser site `site` kept at `level`**, where it does: the scope is
/// left out, or its host is never allowed there. A chat's own (#2364) is held as yours is.
pub fn browser_site_held_at(
    site: &super::browser_reach::Site,
    level: super::grant::Level,
    locks: &super::policy::Locks,
) -> Option<String> {
    locks.scope_removed(level).or_else(|| {
        let host = super::hosts::Host::parse(&site.to_string()).ok()?;
        locks.refuses_grant(&super::grant::What::Host(host), level)
    })
}

/// The browser sites kept here that policy leaves in force (#2018): [`browser_sites`], less
/// each one [`browser_site_held`] holds.
pub fn browser_sites_in_force(
    root: &Path,
    locks: &super::policy::Locks,
) -> Vec<super::browser_reach::Site> {
    browser_sites(root)
        .into_iter()
        .filter(|site| browser_site_held(site, locks).is_none())
        .collect()
}

/// Lets every chat's browser of the project at `root` reach `site` on this machine (#2018):
/// a browser's Ask, never a chat.
pub fn grant_browser_site(root: &Path, site: &super::browser_reach::Site) -> io::Result<()> {
    let written = site.to_string();
    change(root, |held| {
        if !held.browser_sites_mine.contains(&written) {
            held.browser_sites_mine.push(written);
        }
    })
}

/// Takes `site` off what you let every chat's browser reach, and its Granted record: Settings'
/// Remove. Answers whether it was kept.
pub fn revoke_browser_site(root: &Path, site: &super::browser_reach::Site) -> io::Result<bool> {
    let written = site.to_string();
    let mut was = false;
    change(root, |held| {
        let before = held.browser_sites_mine.len();
        held.browser_sites_mine.retain(|one| *one != written);
        was = held.browser_sites_mine.len() != before;
        held.granted
            .retain(|made| !(made.what == BROWSER_SITE && made.target == written));
    })?;
    Ok(was)
}

/// The project's browser sites shown to the person on this machine (#2443).
pub fn browser_sites_seen(root: &Path) -> Vec<String> {
    read(root).browser_sites_seen
}

/// Records `seen` as the project's browser sites shown to the person on this machine (#2443).
pub fn keep_browser_sites_seen(root: &Path, seen: Vec<String>) -> io::Result<()> {
    change(root, |held| held.browser_sites_seen = seen)
}

// ---- the seals of the dispatch answers (ticket T1.1-73, #6968) -------------------------------

/// The store the dispatch answers' sealed set is anchored as.
const DISPATCH_STORE: &str = "dispatch-answers";

/// **Which list a dispatch answer is kept in**, as its seal names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchKind {
    /// A pair of yours (`dispatch_mine`), `asking -> target`.
    Mine,
    /// "Any persona" of yours (`dispatch_any`), `asking -> *`.
    Any,
    /// A grant of yours for one workspace (`dispatch_mine_in`).
    MineIn,
    /// A grant of yours for a dispatch that names a pool (`dispatch_pool`, #9677).
    MinePool,
    /// A pair of the project's this machine accepted (`dispatch_seen`).
    Seen,
    /// "Any persona" of the project's this machine accepted (`dispatch_any_seen`).
    AnySeen,
    /// A grant of the project's for one workspace this machine accepted (`dispatch_seen_in`).
    SeenIn,
    /// A grant of yours set aside (`dispatch_dormant`), until Give back.
    Dormant,
    /// An acceptance set aside (`dispatch_accepted_aside`), until Give back.
    Aside,
}

impl DispatchKind {
    const ALL: [DispatchKind; 9] = [
        DispatchKind::Mine,
        DispatchKind::Any,
        DispatchKind::MineIn,
        DispatchKind::MinePool,
        DispatchKind::Seen,
        DispatchKind::AnySeen,
        DispatchKind::SeenIn,
        DispatchKind::Dormant,
        DispatchKind::Aside,
    ];

    /// The kind as its seal names it.
    pub fn word(self) -> &'static str {
        match self {
            DispatchKind::Mine => "mine",
            DispatchKind::Any => "any",
            DispatchKind::MineIn => "mine-in",
            DispatchKind::MinePool => "mine-pool",
            DispatchKind::Seen => "seen",
            DispatchKind::AnySeen => "any-seen",
            DispatchKind::SeenIn => "seen-in",
            DispatchKind::Dormant => "dormant",
            DispatchKind::Aside => "aside",
        }
    }

    /// Whether it is the person's own answer (a grant), or this machine's acceptance of the
    /// project's: a seal moves only between kinds of the same side.
    fn yours(self) -> bool {
        matches!(
            self,
            DispatchKind::Mine
                | DispatchKind::Any
                | DispatchKind::MineIn
                | DispatchKind::MinePool
                | DispatchKind::Dormant
        )
    }
}

/// `asking -> target`, `asking -> *` or either `in <workspace>`: a dispatch answer's text.
fn answer_text(asking: &str, target: &str, any: bool, workspace: Option<&str>) -> String {
    let target = if any {
        crate::dispatchgrant::ANY
    } else {
        target
    };
    match workspace {
        Some(workspace) => format!("{asking} -> {target} in {workspace}"),
        None => format!("{asking} -> {target}"),
    }
}

/// The text of a grant limited to one workspace, with what this machine had seen of that
/// workspace when it was made ([`DispatchIn::seen`]), so the count is sealed with the grant (the
/// review of #7113): a count raised by hand to match a workspace made again is a text no seal
/// holds for.
fn limited_text(one: &DispatchIn) -> String {
    format!(
        "{} #{}",
        answer_text(&one.asking, &one.target, one.any, Some(&one.workspace)),
        one.seen
    )
}

/// The pair an answer's text names, with no workspace: what a seal moving between kinds keeps.
fn core_of(text: &str) -> &str {
    text.split_once(" in ").map_or(text, |(core, _)| core)
}

/// **Whether a seal on `from` may follow its answer to `to`** (the review of #7113): the same
/// answer, or one that holds in any workspace narrowed to one. Never wider: an answer limited to
/// one workspace moved to hold in every workspace, or to another, is the person's answer of
/// just now or no sealed one.
fn narrows(from: &str, to: &str) -> bool {
    from == to || (!from.contains(" in ") && core_of(to) == from)
}

/// **Every dispatch answer `held` lists**, each by kind and text.
fn dispatch_answers(held: &OnDisk) -> Vec<(DispatchKind, String)> {
    let mut out = Vec::new();
    for pair in &held.dispatch_mine {
        out.push((
            DispatchKind::Mine,
            answer_text(&pair.asking, &pair.target, false, None),
        ));
    }
    for asking in &held.dispatch_any {
        out.push((DispatchKind::Any, answer_text(asking, "", true, None)));
    }
    for one in &held.dispatch_mine_in {
        out.push((DispatchKind::MineIn, limited_text(one)));
    }
    for one in &held.dispatch_pool {
        out.push((DispatchKind::MinePool, pool_text(one)));
    }
    for said in held.dispatch_seen.iter().flatten() {
        out.push((DispatchKind::Seen, said.clone()));
    }
    for asking in &held.dispatch_any_seen {
        out.push((DispatchKind::AnySeen, answer_text(asking, "", true, None)));
    }
    for one in &held.dispatch_seen_in {
        out.push((DispatchKind::SeenIn, limited_text(one)));
    }
    for one in &held.dispatch_dormant {
        out.push((
            DispatchKind::Dormant,
            answer_text(&one.asking, &one.target, one.any, None),
        ));
    }
    for one in &held.dispatch_accepted_aside {
        out.push((DispatchKind::Aside, one.said.clone()));
    }
    out
}

/// **Keeps `held`'s dispatch seals in step with its lists**, after a write of the app's
/// (ticket T1.1-73): `before` is what the lists held before the write, `adds` what the person
/// answered just now. From what verified before the write ([`crate::secrets::sealed_set::Set::rewrite`]):
///
/// - an answer the write took out of its list loses its seal;
/// - an answer the write put in a list is sealed only where the person answered it just now
///   (`adds`), or where the write moved it from another list of the same side (a grant set
///   aside, given back, or moved to one workspace) **and** its seal held there. So a pair a
///   chat wrote into a list is never sealed by a later write of the app's.
fn reseal(
    held: &mut OnDisk,
    anchor: &str,
    before: &[(DispatchKind, String)],
    adds: &[(DispatchKind, String)],
) -> io::Result<()> {
    use crate::secrets::sealed_set::Standing;
    let after = dispatch_answers(held);
    let verified = held.dispatch_sealed.verify(DISPATCH_STORE, anchor);
    let sealed_before = |kind: DispatchKind, text: &str| verified.holds(kind.word(), text);
    // One answer the write took from a list of the same side, whose own seal held there, and
    // which the new one is no wider than: never a seal borrowed from another answer of the same
    // pair, such as a grant limited to one workspace for one written to hold in all.
    let moved = |kind: DispatchKind, text: &str| {
        DispatchKind::ALL.into_iter().any(|from| {
            from.yours() == kind.yours()
                && before
                    .iter()
                    .any(|(k, t)| *k == from && narrows(t, text) && verified.holds(from.word(), t))
        })
    };
    let mut new: Vec<(&str, String)> = Vec::new();
    for (kind, text) in &after {
        let answered = adds.iter().any(|(k, t)| k == kind && t == text);
        let added_here = !before.iter().any(|(k, t)| k == kind && t == text);
        if answered || (added_here && !sealed_before(*kind, text) && moved(*kind, text)) {
            new.push((kind.word(), text.clone()));
        }
    }
    if verified.standing == Standing::Unverifiable {
        // The key does not read here: nothing counts anyway, and a write of anything else goes
        // ahead. Only the person's answer of just now is refused, since it would not hold.
        if !new.is_empty() {
            return Err(io::Error::other(
                "purlis could not read the key it seals your answers with, so the grant was \
                 not kept. Open purlis again and allow it to use its key in the keychain, \
                 then answer again.",
            ));
        }
        // **An answer taken out loses its seal even so** (the review of #7113): its entry, and
        // its seal in the live list, go, so a row put back once the key reads again is sealed
        // by nothing. The anchor cannot follow without the key, so the set then reads as
        // broken, and no answer counts until the person gives them again: closed, never open.
        let gone =
            |kind: &str, text: &str| !after.iter().any(|(k, t)| k.word() == kind && t == text);
        let set = &mut held.dispatch_sealed;
        let taken: Vec<String> = set
            .entries
            .iter()
            .filter(|entry| gone(&entry.kind, &entry.text))
            .map(|entry| entry.mac.clone())
            .collect();
        if !taken.is_empty() {
            set.entries.retain(|entry| !taken.contains(&entry.mac));
            set.live.retain(|mac| !taken.contains(mac));
        }
        return Ok(());
    }
    let still = |kind: &str, text: &str| after.iter().any(|(k, t)| k.word() == kind && t == text);
    if new.is_empty()
        && !matches!(verified.standing, Standing::Broken | Standing::Unanchored)
        && verified.holding.iter().all(|(k, t)| still(k, t))
        && verified.dropped.is_empty()
    {
        return Ok(());
    }
    let new: Vec<(&str, &str)> = new.iter().map(|(k, t)| (*k, t.as_str())).collect();
    held.dispatch_sealed
        .rewrite(DISPATCH_STORE, anchor, still, &new)
}

/// **What counts of the dispatch answers kept for the project at `root`**, or `None` where the
/// seals do not decide here (a process that is not the app, a test build of another crate):
/// there the lists are read as they are written, as before ticket T1.1-73.
fn sealed_dispatch(root: &Path, held: &OnDisk) -> Option<crate::secrets::sealed_set::Verified> {
    crate::secrets::sealed_set::decides().then(|| {
        let anchor = anchor_key(root);
        let verified = held.dispatch_sealed.verify(DISPATCH_STORE, &anchor);
        if verified.standing == crate::secrets::sealed_set::Standing::Holds {
            note_sealed(&anchor);
        }
        verified
    })
}

/// **The dispatch answers kept for the project at `root` that do not count**: each by its kind
/// and text, written by something other than the app, edited, copied from another clone or put
/// back after it was taken away (ticket T1.1-73). Settings shows them read-only; a pair is
/// granted again only through the ordinary per-pair ask.
pub fn dispatch_unsealed(root: &Path) -> Vec<(DispatchKind, String)> {
    let held = read(root);
    let Some(verified) = sealed_dispatch(root, &held) else {
        return Vec::new();
    };
    dispatch_answers(&held)
        .into_iter()
        .filter(|(kind, text)| !verified.holds(kind.word(), text))
        .collect()
}

/// Whether the seals of the dispatch answers for the project at `root` cannot be read here,
/// where they decide: no grant of yours and no acceptance counts, and the window says why.
pub fn dispatch_seals_unread(root: &Path) -> bool {
    let held = read(root);
    sealed_dispatch(root, &held).is_some_and(|verified| {
        verified.standing == crate::secrets::sealed_set::Standing::Unverifiable
            && !dispatch_answers(&held).is_empty()
    })
}

/// `held`'s answers of `kind` that count here: each whose text `text_of` gives is sealed, where
/// the seals decide.
fn counting<T>(
    root: &Path,
    held: &OnDisk,
    kind: DispatchKind,
    items: Vec<T>,
    text_of: impl Fn(&T) -> String,
) -> Vec<T> {
    match sealed_dispatch(root, held) {
        None => items,
        Some(verified) => items
            .into_iter()
            .filter(|item| verified.holds(kind.word(), &text_of(item)))
            .collect(),
    }
}

// ---- your dispatch grants, and the project's as you were told of them (#1437) ----------------

/// The dispatch grants you made for every chat of the project at `root` on this machine, each
/// as asking persona and target persona. [`crate::dispatchgrant::yours`] reads them as pairs.
pub fn granted_dispatch(root: &Path) -> Vec<(String, String)> {
    let held = read(root);
    let mine = held.dispatch_mine.clone();
    counting(root, &held, DispatchKind::Mine, mine, |pair| {
        answer_text(&pair.asking, &pair.target, false, None)
    })
    .into_iter()
    .map(|pair| (pair.asking, pair.target))
    .collect()
}

/// Lets every chat of the project at `root` that runs as `asking` dispatch to `target`, on
/// this machine: the grant Notice's Allow, never a chat (a sandboxed chat cannot write this
/// file).
pub fn grant_dispatch(root: &Path, asking: &str, target: &str) -> io::Result<()> {
    let pair = DispatchPair {
        asking: asking.to_owned(),
        target: target.to_owned(),
        rest: Default::default(),
    };
    let text = answer_text(asking, target, false, None);
    change_sealing(root, &[(DispatchKind::Mine, text)], |held| {
        if !held.dispatch_mine.contains(&pair) {
            held.dispatch_mine.push(pair);
        }
    })
}

/// Takes `vault` off what `persona`'s chats may use here: Settings' Revoke. The next brokered
/// run reads it, so nothing restarts.
pub fn revoke_vault(root: &Path, vault: &str, persona: &str) -> io::Result<()> {
    let grant = VaultGrant {
        vault: vault.to_owned(),
        persona: persona.to_owned(),
        rest: Default::default(),
    };
    let target = grant.target();
    change(root, |held| {
        held.vaults_mine.retain(|one| *one != grant);
        held.granted
            .retain(|made| !(made.what == VAULT && made.target == target));
    })
}

/// Takes that grant back: Settings' Revoke. Answers whether there was one.
pub fn revoke_dispatch(root: &Path, asking: &str, target: &str) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.dispatch_mine.len();
        held.dispatch_mine
            .retain(|pair| !(pair.asking == asking && pair.target == target));
        was = held.dispatch_mine.len() != before;
    })?;
    Ok(was)
}

/// **Every dispatch grant this machine holds for the project at `root`, cleared** (#7852): your
/// grants, a pair, "any persona" or one limited to a workspace; this machine's yes to each of the
/// project's grants; and what was set aside to give back. Then every dispatch across personas asks
/// the person until they grant it again. The project's committed file is never touched, so a
/// teammate keeps its grants and this machine is told of them as new; what you declined and said
/// never to stays, since each only refuses.
///
/// **Their seals go with them, whatever the file holds** (#7952's round 2): in the app the sealed
/// set is always written again, empty, at a counter one past the last and anchored so. A seal a
/// program hid before the press (its entry taken out, the live list and counter left) is never
/// one that counts once put back: the live list it was on is gone. Refused, with nothing
/// written, where the app cannot seal.
pub fn clear_dispatch_grants(root: &Path) -> io::Result<()> {
    let file = path(root);
    if file.as_os_str().is_empty() {
        return Err(io::Error::other(
            "this machine has no config home to keep it in",
        ));
    }
    let anchor = anchor_key(root);
    let seals = crate::secrets::sealed_set::decides();
    if seals && crate::secrets::seal::can_seal() {
        mark_sealed(&anchor)?;
    }
    write_new(&file, |held| {
        held.dispatch_mine.clear();
        held.dispatch_any.clear();
        held.dispatch_mine_in.clear();
        held.dispatch_pool.clear();
        held.dispatch_seen = Some(Vec::new());
        held.dispatch_any_seen.clear();
        held.dispatch_seen_in.clear();
        held.dispatch_dormant.clear();
        held.dispatch_accepted_aside.clear();
        if seals {
            held.dispatch_sealed
                .rewrite(DISPATCH_STORE, &anchor, |_, _| false, &[])?;
        }
        Ok(())
    })
}

/// The project's dispatch grants as this machine last told the person of them; `None` before
/// the first.
pub fn dispatch_seen(root: &Path) -> Option<Vec<String>> {
    let held = read(root);
    let seen = held.dispatch_seen.clone()?;
    Some(counting(
        root,
        &held,
        DispatchKind::Seen,
        seen,
        Clone::clone,
    ))
}

/// Records that the person was told of `shown`, the project's dispatch grants as the Notice
/// showed them.
pub fn acknowledge_dispatch(root: &Path, shown: &[String]) -> io::Result<()> {
    let adds: Vec<(DispatchKind, String)> = shown
        .iter()
        .map(|said| (DispatchKind::Seen, said.clone()))
        .collect();
    change_sealing(root, &adds, |held| {
        held.dispatch_seen = Some(shown.to_vec());
        // A yes is the newer answer: what is allowed here is no longer declined here, and is
        // no longer one that was taken away.
        held.dispatch_declined.retain(|one| !shown.contains(one));
        held.dispatch_gone.retain(|one| !shown.contains(&one.said));
    })
}

// ---- any persona, and what an earlier build left of nevers (#1503) -----------------------

/// What `text`, this file, holds under the key one dev build kept nevers in, whatever else in
/// the file reads or does not.
fn legacy_nevers_in(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("dispatch_never")
        .cloned()
}

/// **The nevers an earlier build left in this file**, for [`crate::dispatchnever`] to move:
/// each as asking persona and target persona. Empty where there are none; `None` where the
/// key is there and is not a list of pairs, so what it refused is unknown.
pub fn legacy_dispatch_nevers(root: &Path) -> Option<Vec<(String, String)>> {
    let Some(left) = std::fs::read_to_string(path(root))
        .ok()
        .as_deref()
        .and_then(legacy_nevers_in)
    else {
        return Some(Vec::new());
    };
    crate::dispatchnever::pairs_of(&left)
}

/// Takes that key out of this file, once what it held is kept where it belongs. Every other
/// key stays as it is written, read by this build or not. A newer build's file keeps it.
pub fn drop_legacy_dispatch_nevers(root: &Path) -> io::Result<()> {
    update_kept(&machine_folder(root), &path(root), |now| {
        let Some(file) = now.and_then(|text| serde_json::from_str(text).ok()) else {
            return Ok(None);
        };
        if version_is_known(&file) == Err(NotHeld::Newer) {
            return Ok(None);
        }
        let serde_json::Value::Object(mut whole) = file else {
            return Ok(None);
        };
        if whole.remove("dispatch_never").is_none() {
            return Ok(None);
        }
        serde_json::to_string_pretty(&whole)
            .map(|text| Some(format!("{text}\n")))
            .map_err(io::Error::other)
    })
    .map(|_| ())
}

/// The personas whose chats you let dispatch to any persona in the project at `root`, on this
/// machine, as the file spells them. [`crate::dispatchgrant::any_yours`] keeps the names.
pub fn granted_dispatch_any(root: &Path) -> Vec<String> {
    let held = read(root);
    let any = held.dispatch_any.clone();
    counting(root, &held, DispatchKind::Any, any, |asking| {
        answer_text(asking, "", true, None)
    })
}

/// Lets every chat of the project at `root` that runs as `asking` dispatch to any persona, on
/// this machine: Settings, never a Notice's answer and never a chat.
pub fn grant_dispatch_any(root: &Path, asking: &str) -> io::Result<()> {
    let text = answer_text(asking, "", true, None);
    change_sealing(root, &[(DispatchKind::Any, text)], |held| {
        if !held.dispatch_any.iter().any(|one| one == asking) {
            held.dispatch_any.push(asking.to_owned());
        }
    })
}

/// Takes that back: Settings' Revoke. Answers whether there was one.
pub fn revoke_dispatch_any(root: &Path, asking: &str) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.dispatch_any.len();
        held.dispatch_any.retain(|one| one != asking);
        was = held.dispatch_any.len() != before;
    })?;
    Ok(was)
}

/// The personas whose "any persona" grant in the project's file you accepted on this machine.
pub fn dispatch_any_seen(root: &Path) -> Vec<String> {
    let held = read(root);
    let seen = held.dispatch_any_seen.clone();
    counting(root, &held, DispatchKind::AnySeen, seen, |asking| {
        answer_text(asking, "", true, None)
    })
}

/// Records that you accepted the project's "any persona" grant for `asking` on this machine.
pub fn acknowledge_dispatch_any(root: &Path, asking: &str) -> io::Result<()> {
    let text = answer_text(asking, "", true, None);
    change_sealing(root, &[(DispatchKind::AnySeen, text)], |held| {
        if !held.dispatch_any_seen.iter().any(|one| one == asking) {
            held.dispatch_any_seen.push(asking.to_owned());
        }
        let said = format!("{asking} -> {}", crate::dispatchgrant::ANY);
        held.dispatch_declined.retain(|one| *one != said);
        held.dispatch_gone.retain(|one| one.said != said);
    })
}

/// Takes `asking` off what you accepted of the project's "any persona" grants.
pub fn forget_dispatch_any(root: &Path, asking: &str) -> io::Result<()> {
    change(root, |held| {
        held.dispatch_any_seen.retain(|one| one != asking)
    })
}

// ---- a persona that goes away, what was set aside, and what was declined (#1504) -------------

/// The asking and target names of a pair as [`crate::dispatchgrant::Pair`] is displayed.
fn sides(said: &str) -> Option<(&str, &str)> {
    said.split_once(" -> ")
}

/// Every name the records in force hold: the personas of your grants, of "any persona", and
/// of what this machine accepted of the project's.
fn granted_names(held: &OnDisk) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        if name != crate::dispatchgrant::ANY && !names.iter().any(|one| one == name) {
            names.push(name.to_owned());
        }
    };
    for pair in &held.dispatch_mine {
        add(&pair.asking);
        add(&pair.target);
    }
    for name in held.dispatch_any.iter().chain(&held.dispatch_any_seen) {
        add(name);
    }
    for said in held.dispatch_seen.iter().flatten() {
        if let Some((asking, target)) = sides(said) {
            add(asking);
            add(target);
        }
    }
    for one in held.dispatch_mine_in.iter().chain(&held.dispatch_seen_in) {
        add(&one.asking);
        if !one.any {
            add(&one.target);
        }
    }
    // A pool grant names its asking persona too (#9677): one removed and made again under the
    // name holds none of what the old one was given.
    for one in &held.dispatch_pool {
        add(&one.asking);
    }
    names
}

/// Every name a dispatch grant in force on this machine holds, in the project at `root`.
pub fn dispatch_granted_names(root: &Path) -> Vec<String> {
    granted_names(&read(root))
}

/// What this machine knows of the personas its dispatch grants name.
pub fn dispatch_known(root: &Path) -> Vec<Known> {
    read(root).dispatch_known
}

/// **Marks each of `names` as seen gone**, in one write: the absence mark. With `forget`, what
/// was known of its definition is dropped too, so nothing that comes back under the name is
/// taken for it (purlis's own removal). Nothing is written where each is marked already.
pub fn mark_dispatch_away(root: &Path, names: &[String], forget: bool) -> io::Result<()> {
    let known = read(root).dispatch_known;
    let marked = |name: &String| {
        known
            .iter()
            .any(|one| one.name == *name && one.away && !(forget && !one.hash.is_empty()))
    };
    if names.iter().all(marked) {
        return Ok(());
    }
    change(root, |held| {
        for name in names {
            match held.dispatch_known.iter_mut().find(|one| one.name == *name) {
                Some(one) => {
                    one.away = true;
                    if forget {
                        one.hash.clear();
                    }
                }
                None => held.dispatch_known.push(Known {
                    name: name.clone(),
                    hash: String::new(),
                    away: true,
                    rest: Default::default(),
                }),
            }
        }
    })
}

/// **Records each name of `seen` as there, with its definition's hash**, in one write: the
/// absence mark of each is lifted. Nothing is written where each is known so already.
pub fn know_dispatch_personas(root: &Path, seen: &[(String, String)]) -> io::Result<()> {
    let known = read(root).dispatch_known;
    let same = |(name, hash): &(String, String)| {
        known
            .iter()
            .any(|one| one.name == *name && one.hash == *hash && !one.away)
    };
    if seen.iter().all(same) {
        return Ok(());
    }
    change(root, |held| {
        for (name, hash) in seen {
            match held.dispatch_known.iter_mut().find(|one| one.name == *name) {
                Some(one) => {
                    one.hash.clone_from(hash);
                    one.away = false;
                }
                None => held.dispatch_known.push(Known {
                    name: name.clone(),
                    hash: hash.clone(),
                    away: false,
                    rest: Default::default(),
                }),
            }
        }
    })
}

/// The grants of yours set aside in the project at `root`, oldest first.
pub fn dormant_dispatch(root: &Path) -> Vec<Dormant> {
    read(root).dispatch_dormant
}

/// What this machine accepted of the project's grants and set aside, in the project at `root`.
pub fn accepted_aside_dispatch(root: &Path) -> Vec<Accepted> {
    read(root).dispatch_accepted_aside
}

/// What [`set_aside_dispatch`] took out of force.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetAside {
    /// Your grants, as they are now kept.
    pub grants: Vec<Dormant>,
    /// What this machine had accepted of the project's grants.
    pub accepted: Vec<Accepted>,
    /// Your grants limited to one workspace, and what this machine had accepted of the
    /// project's such grants (#1505): **ended, not set aside**. They are in no record now and
    /// are made again by asking.
    pub ended: Vec<(crate::sandbox::grant::Level, DispatchIn)>,
}

impl SetAside {
    /// Whether nothing was.
    pub fn is_empty(&self) -> bool {
        self.grants.is_empty() && self.accepted.is_empty() && self.ended.is_empty()
    }
}

/// **Sets aside every grant of yours that names a name `gone` says changed hands**, in one
/// write: each pair of `dispatch_mine` and each name of `dispatch_any` goes to
/// `dispatch_dormant`, and what this machine accepted of the project's grants for the name
/// goes from `dispatch_seen` and `dispatch_any_seen` to `dispatch_accepted_aside`, so a pair
/// the project's file still holds waits for a yes again. **Nothing is lost**: what the
/// Granted record says of each (when, and from which chat) stays, for Give back. Answers what
/// was set aside. Nothing is written where nothing names such a name.
pub fn set_aside_dispatch(root: &Path, gone: &dyn Fn(&str) -> bool) -> io::Result<SetAside> {
    if !granted_names(&read(root)).iter().any(|name| gone(name)) {
        return Ok(SetAside::default());
    }
    let mut out = SetAside::default();
    change(root, |held| {
        out = SetAside::default();
        let mut keep = Vec::new();
        for pair in std::mem::take(&mut held.dispatch_mine) {
            let was = if gone(&pair.asking) {
                Some(pair.asking.clone())
            } else if gone(&pair.target) {
                Some(pair.target.clone())
            } else {
                None
            };
            match was {
                Some(was) => out.grants.push(Dormant {
                    asking: pair.asking,
                    target: pair.target,
                    any: false,
                    was,
                    rest: pair.rest,
                }),
                None => keep.push(pair),
            }
        }
        held.dispatch_mine = keep;
        for asking in std::mem::take(&mut held.dispatch_any) {
            if gone(&asking) {
                out.grants.push(Dormant {
                    was: asking.clone(),
                    asking,
                    target: crate::dispatchgrant::ANY.to_owned(),
                    any: true,
                    rest: Default::default(),
                });
            } else {
                held.dispatch_any.push(asking);
            }
        }
        for asking in std::mem::take(&mut held.dispatch_any_seen) {
            if gone(&asking) {
                out.accepted.push(Accepted {
                    said: format!("{asking} -> {}", crate::dispatchgrant::ANY),
                    was: asking,
                    rest: Default::default(),
                });
            } else {
                held.dispatch_any_seen.push(asking);
            }
        }
        if let Some(seen) = held.dispatch_seen.as_mut() {
            for said in std::mem::take(seen) {
                let was = sides(&said).and_then(|(asking, target)| {
                    [asking, target]
                        .into_iter()
                        .find(|side| gone(side))
                        .map(str::to_owned)
                });
                match was {
                    Some(was) => out.accepted.push(Accepted {
                        said,
                        was,
                        rest: Default::default(),
                    }),
                    None => seen.push(said),
                }
            }
        }
        // A grant limited to one workspace that names the name ends: the record of what is
        // set aside keeps no condition, and one given back without it would hold everywhere.
        let names = |one: &DispatchIn| gone(&one.asking) || (!one.any && gone(&one.target));
        for (level, list) in [
            (
                crate::sandbox::grant::Level::You,
                &mut held.dispatch_mine_in,
            ),
            (
                crate::sandbox::grant::Level::Project,
                &mut held.dispatch_seen_in,
            ),
        ] {
            for one in std::mem::take(list) {
                if names(&one) {
                    out.ended.push((level, one));
                } else {
                    list.push(one);
                }
            }
        }
        // A pool grant (#9677) names no condition a record set aside could keep, so it ends.
        held.dispatch_pool.retain(|one| !gone(&one.asking));
        for one in &out.grants {
            once_in(&mut held.dispatch_dormant, |one| &mut one.rest, one.clone());
        }
        for said in &out.accepted {
            once_in(
                &mut held.dispatch_accepted_aside,
                |one| &mut one.rest,
                said.clone(),
            );
        }
    })?;
    Ok(out)
}

/// Takes one grant off what was set aside: Settings' Remove. `any` says which is meant, the
/// one set aside as "any persona" or the pair, so one press takes one entry. Answers whether
/// it was there.
pub fn forget_dormant_dispatch(
    root: &Path,
    asking: &str,
    target: &str,
    any: bool,
) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.dispatch_dormant.len();
        held.dispatch_dormant
            .retain(|one| !(one.asking == asking && one.target == target && one.any == any));
        was = held.dispatch_dormant.len() != before;
    })?;
    Ok(was)
}

/// **Gives `name` back what was set aside for it**, in one write: Settings' own action, on
/// the person's press. Each grant set aside for the name that `ok` passes is in force again,
/// each acceptance set aside for it that `holds` says the project's file still has is
/// accepted again, and the name's absence mark is lifted with `hash` as what is known of it.
/// What `ok` does not pass stays set aside; an acceptance the file no longer has is dropped.
/// Answers what came back.
pub fn give_back_dispatch(
    root: &Path,
    name: &str,
    hash: &str,
    ok: &dyn Fn(&Dormant) -> bool,
    holds: &dyn Fn(&str) -> bool,
) -> io::Result<SetAside> {
    let mut back = SetAside::default();
    change(root, |held| {
        back = SetAside::default();
        for one in std::mem::take(&mut held.dispatch_dormant) {
            if one.was != name || !ok(&one) {
                held.dispatch_dormant.push(one);
                continue;
            }
            if one.any {
                if !held.dispatch_any.contains(&one.asking) {
                    held.dispatch_any.push(one.asking.clone());
                }
            } else {
                let pair = DispatchPair {
                    asking: one.asking.clone(),
                    target: one.target.clone(),
                    rest: one.rest.clone(),
                };
                if !held.dispatch_mine.contains(&pair) {
                    held.dispatch_mine.push(pair);
                }
            }
            back.grants.push(one);
        }
        for one in std::mem::take(&mut held.dispatch_accepted_aside) {
            if one.was != name {
                held.dispatch_accepted_aside.push(one);
                continue;
            }
            if !holds(&one.said) || held.dispatch_declined.contains(&one.said) {
                continue;
            }
            let said = one.said.clone();
            match sides(&said) {
                Some((asking, target)) if target == crate::dispatchgrant::ANY => {
                    if !held.dispatch_any_seen.iter().any(|one| one == asking) {
                        held.dispatch_any_seen.push(asking.to_owned());
                    }
                }
                _ => {
                    let seen = held.dispatch_seen.get_or_insert_with(Vec::new);
                    if !seen.contains(&said) {
                        seen.push(said.clone());
                    }
                }
            }
            back.accepted.push(one);
        }
        match held.dispatch_known.iter_mut().find(|one| one.name == name) {
            Some(one) => {
                hash.clone_into(&mut one.hash);
                one.away = false;
            }
            None => held.dispatch_known.push(Known {
                name: name.to_owned(),
                hash: hash.to_owned(),
                away: false,
                rest: Default::default(),
            }),
        }
    })?;
    Ok(back)
}

/// The project's grants you said "Not on my machine" to in the project at `root`.
pub fn dispatch_declined(root: &Path) -> Vec<String> {
    read(root).dispatch_declined
}

/// **Not on my machine**, for the project's grant `said` (a pair as it is displayed, or
/// `<asking> -> *`): this machine's acceptance of it goes, and it is remembered as declined,
/// in one write.
pub fn decline_dispatch(root: &Path, said: &str) -> io::Result<()> {
    change(root, |held| {
        if let Some(seen) = held.dispatch_seen.as_mut() {
            seen.retain(|one| one != said);
        }
        if let Some((asking, target)) = sides(said)
            && target == crate::dispatchgrant::ANY
        {
            held.dispatch_any_seen.retain(|one| one != asking);
        }
        held.dispatch_accepted_aside.retain(|one| one.said != said);
        if !held.dispatch_declined.iter().any(|one| one == said) {
            held.dispatch_declined.push(said.to_owned());
        }
        // Answered: it is no longer one to say was accepted before.
        held.dispatch_gone.retain(|one| one.said != said);
    })
}

// ---- what an acceptance is bound to (#1506) --------------------------------------------------

/// What this machine keeps of the project's grants, as [`crate::dispatcharrival`] reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispatchBound {
    /// The pairs accepted here, each as [`crate::dispatchgrant::Pair`] is displayed.
    pub seen: Vec<String>,
    /// The asking personas whose "any persona" grant was accepted here.
    pub any_seen: Vec<String>,
    /// The grants declined here, a pair as it is displayed or `<asking> -> *`.
    pub declined: Vec<String>,
    /// The commit the acceptances and declines were last checked through.
    pub at: Option<String>,
    /// The grants whose acceptance was dropped, with why.
    pub gone: Vec<Gone>,
    /// The project's grants limited to one workspace accepted here (#1505), each as
    /// [`crate::dispatchwithin::Limited`] is displayed: bound to the history as pairs are.
    pub seen_in: Vec<String>,
    /// What was accepted of the project's grants for a name whose grants are set aside
    /// (#1504): bound too, so a Give back never restores one a commit took out meanwhile.
    pub aside: Vec<String>,
}

/// A limited grant of the project's as [`DispatchBound::seen_in`] spells it.
fn limited_said(one: &DispatchIn) -> String {
    let target = if one.any {
        crate::dispatchgrant::ANY
    } else {
        one.target.as_str()
    };
    format!("{} -> {target} in {}", one.asking, one.workspace)
}

/// What this machine keeps of the project's grants in the project at `root`.
pub fn dispatch_bound(root: &Path) -> DispatchBound {
    let held = read(root);
    DispatchBound {
        seen: held.dispatch_seen.unwrap_or_default(),
        any_seen: held.dispatch_any_seen,
        declined: held.dispatch_declined,
        at: held.dispatch_seen_at,
        gone: held.dispatch_gone,
        seen_in: held.dispatch_seen_in.iter().map(limited_said).collect(),
        aside: held
            .dispatch_accepted_aside
            .iter()
            .map(|one| one.said.clone())
            .collect(),
    }
}

/// **Records that the person accepted the project's grant `said`** (a pair as it is displayed,
/// or `<asking> -> *`), in one write: it is added to what was accepted, and is no longer
/// declined, dropped, or set aside. `holds` is asked **inside the write** whether the
/// project's file holds the grant now; where it does not, nothing is written and the answer is
/// `false`. Nothing is read first and written back whole, so a drop made meanwhile stays made.
pub fn accept_dispatch(root: &Path, said: &str, holds: &dyn Fn() -> bool) -> io::Result<bool> {
    let mut kept = false;
    let adds = match sides(said) {
        Some((asking, target)) if target == crate::dispatchgrant::ANY => {
            vec![(DispatchKind::AnySeen, answer_text(asking, "", true, None))]
        }
        _ => vec![(DispatchKind::Seen, said.to_owned())],
    };
    change_sealing(root, &adds, |held| {
        if !holds() {
            return;
        }
        kept = true;
        match sides(said) {
            Some((asking, target)) if target == crate::dispatchgrant::ANY => {
                if !held.dispatch_any_seen.iter().any(|one| one == asking) {
                    held.dispatch_any_seen.push(asking.to_owned());
                }
            }
            _ => {
                let seen = held.dispatch_seen.get_or_insert_with(Vec::new);
                if !seen.iter().any(|one| one == said) {
                    seen.push(said.to_owned());
                }
            }
        }
        held.dispatch_declined.retain(|one| one != said);
        held.dispatch_gone.retain(|one| one.said != said);
        held.dispatch_accepted_aside.retain(|one| one.said != said);
    })?;
    Ok(kept)
}

/// One settling of what this machine keeps of the project's grants
/// ([`crate::dispatcharrival::settle`]), written at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DispatchSettled {
    /// The acceptances that no longer hold, each with why: each leaves `dispatch_seen` or
    /// `dispatch_any_seen` and is remembered in `dispatch_gone`.
    pub dropped: Vec<Gone>,
    /// The declines whose grant a commit took out of the project's file: forgotten.
    pub undeclined: Vec<String>,
    /// The commit the acceptances are checked through now; none where no commit could be
    /// read.
    pub at: Option<String>,
}

/// Writes `settled`, in one write. Only ever narrows what is in force.
pub fn settle_dispatch(root: &Path, settled: &DispatchSettled) -> io::Result<()> {
    change(root, |held| {
        for gone in &settled.dropped {
            let said = &gone.said;
            let mut was = false;
            match sides(said) {
                Some((asking, target)) if target == crate::dispatchgrant::ANY => {
                    let before = held.dispatch_any_seen.len();
                    held.dispatch_any_seen.retain(|one| one != asking);
                    was = held.dispatch_any_seen.len() != before;
                }
                _ => {
                    if let Some(seen) = held.dispatch_seen.as_mut() {
                        let before = seen.len();
                        seen.retain(|one| one != said);
                        was = seen.len() != before;
                    }
                }
            }
            // A grant limited to one workspace, and one set aside for a name that changed
            // hands, are dropped the same way.
            let (in_before, aside_before) = (
                held.dispatch_seen_in.len(),
                held.dispatch_accepted_aside.len(),
            );
            held.dispatch_seen_in
                .retain(|one| limited_said(one) != *said);
            held.dispatch_accepted_aside.retain(|one| one.said != *said);
            was |= held.dispatch_seen_in.len() != in_before
                || held.dispatch_accepted_aside.len() != aside_before;
            if was {
                held.dispatch_gone.retain(|one| one.said != *said);
                held.dispatch_gone.push(gone.clone());
            }
        }
        held.dispatch_declined
            .retain(|one| !settled.undeclined.contains(one));
        let bound = held
            .dispatch_seen
            .as_ref()
            .is_some_and(|seen| !seen.is_empty())
            || !held.dispatch_any_seen.is_empty()
            || !held.dispatch_declined.is_empty()
            || !held.dispatch_seen_in.is_empty()
            || !held.dispatch_accepted_aside.is_empty();
        held.dispatch_seen_at = settled.at.clone().filter(|_| bound);
    })
}

/// Forgets that `said`, grants accepted here, were taken away: the person was told.
pub fn forget_dispatch_gone(root: &Path, said: &[String]) -> io::Result<()> {
    change(root, |held| {
        held.dispatch_gone.retain(|one| !said.contains(&one.said))
    })
}

// ---- a grant limited to one workspace (#1505) ------------------------------------------------

/// Your dispatch grants that hold in one workspace only, in the project at `root`, as the
/// file spells them. [`crate::dispatchwithin`] says which of them count.
pub fn dispatch_mine_in(root: &Path) -> Vec<DispatchIn> {
    let held = read(root);
    let mine = held.dispatch_mine_in.clone();
    counting(root, &held, DispatchKind::MineIn, mine, limited_text)
}

/// The project's grants limited to one workspace that you accepted on this machine.
pub fn dispatch_seen_in(root: &Path) -> Vec<DispatchIn> {
    let held = read(root);
    let seen = held.dispatch_seen_in.clone();
    counting(root, &held, DispatchKind::SeenIn, seen, limited_text)
}

/// Your grants for a dispatch that names a pool (#9677) that count here: each whose seal
/// holds where seals decide.
pub fn dispatch_mine_pool(root: &Path) -> Vec<PoolIn> {
    let held = read(root);
    let mine = held.dispatch_pool.clone();
    counting(root, &held, DispatchKind::MinePool, mine, pool_text)
}

/// Keeps `grant` among your pool grants, in one write, sealed as the person's answer of now.
pub fn keep_dispatch_pool(root: &Path, grant: &PoolIn) -> io::Result<()> {
    change_sealing(
        root,
        &[(DispatchKind::MinePool, pool_text(grant))],
        |held| {
            in_place_of(
                &mut held.dispatch_pool,
                |one| one.is(&grant.asking, &grant.workspace, &grant.pool),
                grant.clone(),
            );
        },
    )
}

/// Takes the pool grant of `asking` in `workspace` for `pool` away. Whether it was there.
pub fn drop_dispatch_pool(
    root: &Path,
    asking: &str,
    workspace: &str,
    pool: &str,
) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let before = held.dispatch_pool.len();
        held.dispatch_pool
            .retain(|one| !one.is(asking, workspace, pool));
        was = held.dispatch_pool.len() != before;
    })?;
    Ok(was)
}

/// Takes every grant for `pool` away, in every workspace and for every persona: a pool removed
/// and added again under its name inherits none of them (#9677). How many went.
pub fn drop_dispatch_pool_named(root: &Path, pool: &str) -> io::Result<usize> {
    if !read(root).dispatch_pool.iter().any(|one| one.pool == pool) {
        return Ok(0);
    }
    let mut gone = 0;
    change(root, |held| {
        let before = held.dispatch_pool.len();
        held.dispatch_pool.retain(|one| one.pool != pool);
        gone = before - held.dispatch_pool.len();
    })?;
    Ok(gone)
}

/// The text a pool grant is sealed as, with the count of times its workspace was seen gone.
fn pool_text(one: &PoolIn) -> String {
    format!(
        "{} -> pool {} in {} #{}",
        one.asking, one.pool, one.workspace, one.seen
    )
}

/// What this machine knows of the workspaces limited grants name.
pub fn dispatch_workspaces(root: &Path) -> Vec<KnownWorkspace> {
    read(root).dispatch_workspaces
}

/// Which of the two records of limited grants is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limited {
    /// Yours: `dispatch_mine_in`.
    Mine,
    /// What you accepted of the project's: `dispatch_seen_in`.
    Accepted,
}

fn limited(held: &mut OnDisk, which: Limited) -> &mut Vec<DispatchIn> {
    match which {
        Limited::Mine => &mut held.dispatch_mine_in,
        Limited::Accepted => &mut held.dispatch_seen_in,
    }
}

/// **Keeps `grant` in `which` record**, in one write: where the same grant is there already,
/// what it had seen of its workspace is brought up to `grant.seen`, which is how the person
/// confirms it again.
pub fn keep_dispatch_in(root: &Path, which: Limited, grant: &DispatchIn) -> io::Result<()> {
    let kind = match which {
        Limited::Mine => DispatchKind::MineIn,
        Limited::Accepted => DispatchKind::SeenIn,
    };
    change_sealing(root, &[(kind, limited_text(grant))], |held| {
        let list = limited(held, which);
        in_place_of(
            list,
            |one| one.is(&grant.asking, &grant.target, grant.any, &grant.workspace),
            grant.clone(),
        );
    })
}

/// Takes the grant of `asking` to `target` (`any`: any persona) in `workspace` out of `which`
/// record. Answers whether it was there.
pub fn drop_dispatch_in(
    root: &Path,
    which: Limited,
    asking: &str,
    target: &str,
    any: bool,
    workspace: &str,
) -> io::Result<bool> {
    let mut was = false;
    change(root, |held| {
        let list = limited(held, which);
        let before = list.len();
        list.retain(|one| !one.is(asking, target, any, workspace));
        was = list.len() != before;
    })?;
    Ok(was)
}

/// **Changes where your grant of `asking` to `target` (`any`: any persona) holds**, in one
/// write: `from` is the workspace it holds in now (`None`: any workspace), `to` the one it is
/// to hold in, with what this machine has seen of that name (`None`: any workspace). Answers
/// whether the grant was there as `from` says; where it was not, nothing is written.
///
/// **Widening to any workspace takes the pair's other limited grants with it**: they are
/// covered by the one that now holds everywhere.
pub fn move_dispatch_mine(
    root: &Path,
    asking: &str,
    target: &str,
    any: bool,
    from: Option<&str>,
    to: Option<(&str, u32)>,
) -> io::Result<bool> {
    // The person's press in Settings: where the grant holds now is their answer of just now,
    // and sealed as one, since a seal never follows a grant to a wider or another workspace
    // ([`narrows`]). Only for a grant that is there.
    let there = |held: &OnDisk| match from {
        Some(workspace) => held
            .dispatch_mine_in
            .iter()
            .any(|one| one.is(asking, target, any, workspace)),
        None if any => held.dispatch_any.iter().any(|one| one == asking),
        None => held
            .dispatch_mine
            .iter()
            .any(|pair| pair.asking == asking && pair.target == target),
    };
    if !there(&read(root)) {
        return Ok(false);
    }
    let now = match to {
        Some((workspace, seen)) => (
            DispatchKind::MineIn,
            limited_text(&DispatchIn {
                asking: asking.to_owned(),
                target: target.to_owned(),
                any,
                workspace: workspace.to_owned(),
                seen,
                rest: Default::default(),
            }),
        ),
        None if any => (DispatchKind::Any, answer_text(asking, "", true, None)),
        None => (DispatchKind::Mine, answer_text(asking, target, false, None)),
    };
    let mut was = false;
    change_sealing(root, &[now], |held| {
        was = there(held);
        if !was {
            return;
        }
        match from {
            Some(workspace) => held
                .dispatch_mine_in
                .retain(|one| !one.is(asking, target, any, workspace)),
            None if any => held.dispatch_any.retain(|one| one != asking),
            None => held
                .dispatch_mine
                .retain(|pair| pair.asking != asking || pair.target != target),
        }
        match to {
            Some((workspace, seen)) => {
                let moved = DispatchIn {
                    asking: asking.to_owned(),
                    target: target.to_owned(),
                    any,
                    workspace: workspace.to_owned(),
                    seen,
                    rest: Unknown::default(),
                };
                in_place_of(
                    &mut held.dispatch_mine_in,
                    |one| one.is(asking, target, any, workspace),
                    moved,
                );
            }
            None => {
                held.dispatch_mine_in.retain(|one| {
                    !(one.asking == asking && one.any == any && (any || one.target == target))
                });
                if any {
                    if !held.dispatch_any.iter().any(|one| one == asking) {
                        held.dispatch_any.push(asking.to_owned());
                    }
                } else {
                    let pair = DispatchPair {
                        asking: asking.to_owned(),
                        target: target.to_owned(),
                        rest: Unknown::default(),
                    };
                    if !held.dispatch_mine.contains(&pair) {
                        held.dispatch_mine.push(pair);
                    }
                }
            }
        }
    })?;
    Ok(was)
}

/// **Records which of `names` is a workspace of the project now** (`there`), in one write:
/// a name that is gone, and was not when last looked at, has its count of times seen gone
/// raised by one. **The one thing reading the limited grants writes**, and it only ever takes
/// grants out of force. Nothing is written where nothing changed.
pub fn note_dispatch_workspaces(
    root: &Path,
    names: &[String],
    there: &dyn Fn(&str) -> bool,
) -> io::Result<()> {
    let known = read(root).dispatch_workspaces;
    let same = |name: &String| {
        let now = there(name);
        match known.iter().find(|one| one.name == *name) {
            Some(one) => one.away != now,
            None => now,
        }
    };
    if names.iter().all(same) {
        return Ok(());
    }
    change(root, |held| {
        for name in names {
            let now = there(name);
            match held
                .dispatch_workspaces
                .iter_mut()
                .find(|one| one.name == *name)
            {
                Some(one) => {
                    if !now && !one.away {
                        one.gone = one.gone.saturating_add(1);
                    }
                    one.away = !now;
                }
                None if now => {}
                None => held.dispatch_workspaces.push(KnownWorkspace {
                    name: name.clone(),
                    gone: 1,
                    away: true,
                    rest: Default::default(),
                }),
            }
        }
    })
}

// ---- the opt-out count -----------------------------------------------------------------------

/// How a new chat in a sandboxed project started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    /// Under the sandbox.
    Sandboxed,
    /// Without it, because a person turned it off for that chat.
    OptedOut,
    /// Without it, because this machine has no sandbox backend (Windows, ruling V21 3).
    NoBackend,
}

/// How many new chats in a sandboxed project started each way on this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tally {
    #[serde(default)]
    pub sandboxed: u64,
    #[serde(default)]
    pub opted_out: u64,
    #[serde(default)]
    pub no_backend: u64,
    /// The keys a newer build put here ([`Unknown`]).
    #[serde(flatten)]
    pub rest: Unknown,
}

impl Tally {
    /// The opt-outs among the chats a person could have run sandboxed, as a whole percent
    /// rounded up, so a rate is never shown under the bar when it is not; `None` before the
    /// first such chat. A chat on a machine with no backend was never a choice, so it is not
    /// in the rate.
    pub fn rate_percent(&self) -> Option<u64> {
        let chose = self.sandboxed + self.opted_out;
        (chose > 0).then(|| (self.opted_out * 100).div_ceil(chose))
    }

    /// One sentence: the rate, and the bar it is held to (V12).
    pub fn said(&self) -> String {
        let chose = self.sandboxed + self.opted_out;
        let mut parts = Vec::new();
        if let Some(rate) = self.rate_percent() {
            parts.push(format!(
                "{} of {chose} {} started without the sandbox on this machine ({rate}%); the \
                 bar is under 10%",
                self.opted_out,
                chats(chose)
            ));
        }
        if self.no_backend > 0 {
            parts.push(format!(
                "{} {} started without the sandbox because this machine has no sandbox backend",
                self.no_backend,
                chats(self.no_backend)
            ));
        }
        if parts.is_empty() {
            return "no chat has started under this project's sandbox on this machine yet"
                .to_owned();
        }
        parts.join("; ")
    }
}

fn chats(n: u64) -> &'static str {
    if n == 1 { "chat" } else { "chats" }
}

/// What this machine counted for the project at `root`. A file that cannot be read counts
/// nothing.
pub fn tally(root: &Path) -> Tally {
    read(root).chats
}

/// Counts one new chat in the project at `root`.
pub fn count(root: &Path, started: Started) -> io::Result<()> {
    change(root, |held| {
        let n = match started {
            Started::Sandboxed => &mut held.chats.sandboxed,
            Started::OptedOut => &mut held.chats.opted_out,
            Started::NoBackend => &mut held.chats.no_backend,
        };
        *n = n.saturating_add(1);
    })
}

#[cfg(test)]
#[path = "local/tests.rs"]
mod tests;
