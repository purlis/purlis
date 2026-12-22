// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the person said yes to on a pool, kept across restarts**: a persona's browser login
//! opted in (#2050, #7190), and a persona's declared tool allowed without an Ask (#3409, ADR 0078
//! amended 2026-12-16). One sealed set ([`crate::secrets::sealed_set`]) in this machine's grants
//! folder inside purlis's config folder, [`IN_CONFIG`]: each entry sealed on its own by the app
//! alone, its live list anchored in the keyring by a digest of that folder. An entry whose seal does not hold counts as none, and the person is asked
//! again. Machine, device-bound: never in a plane, never synced, never committed.
//!
//! Each entry holds what it was given for ([`Bound`]), and a tool's also the digest of its
//! declaration and its vault ([`ToolUse`]). Any change asks again, and says what changed
//! ([`Thing`]). A login's opt-in is for every project on this machine, as it was; a tool's is for
//! the project it was given in.
//!
//! The file the opt-ins were kept in before, unsealed ([`OLD_IN_CONFIG`]), is never read: it is
//! removed, and each login asks once more.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{Bound, NotSent};
use crate::secrets::sealed_set;

/// The sealed set of the answers, relative to purlis's folder in this machine's config folder
/// ([`crate::machine::dir`]), where a chat is denied it ([`crate::sandbox`]). Never a clone's
/// file: a clone's key is sixteen hex characters.
pub const IN_CONFIG: &str = "sandbox-grants/pool-allows.json";

/// The unsealed files the opt-ins were kept in before #3409, and the lock beside them, at the
/// config folder's root: removed, never read.
pub const OLD_IN_CONFIG: [&str; 3] = [
    "pool-login-optins.json",
    "pool-login-optins.revoked",
    "pool-login-optins.json.lock",
];

/// The set's name, in each seal and in the keyring account of its anchor.
const STORE: &str = "pool-allows";

/// **The kind of the keyring account its live list is anchored under**
/// ([`sealed_set::anchor_kind`] of the set): what a new seal key lists as replaced
/// ([`crate::sandbox::local::renew_seal_key`]), so a kept answer it broke says why (#9741).
pub const ANCHOR_KIND: &str = "pool-allows-live";

/// The entry kind of a browser login's opt-in.
const LOGIN: &str = "login";

/// The entry kind of a tool's standing Allow.
const TOOL: &str = "tool";

/// An entry's kind: a tool's standing Allow that stopped counting because purlis made a new seal
/// key, carried over the set's first rewrite since (#9741), so its Ask still says why. Never an
/// Allow: only the Ask's words rest on it.
const TOOL_BEFORE_A_NEW_KEY: &str = "tool-before-a-new-key";

/// Whether an entry of `kind` is about one tool's Allow: one kept, or one a new key broke.
fn of_a_tool(kind: &str) -> bool {
    kind == TOOL || kind == TOOL_BEFORE_A_NEW_KEY
}

/// An entry's kind: a login's opt-in that stopped counting because purlis made a new seal key,
/// carried over the set's first rewrite since as a tool's Allow is (#9838), so its Ask still says
/// why. Never an opt-in: only the Ask's words rest on it.
const LOGIN_BEFORE_A_NEW_KEY: &str = "login-before-a-new-key";

/// Whether an entry of `kind` is about one login's opt-in: one kept, or one a new key broke.
fn of_a_login(kind: &str) -> bool {
    kind == LOGIN || kind == LOGIN_BEFORE_A_NEW_KEY
}

/// The kind an entry of `kind` is carried over as, where a new seal key broke it: `None` for one
/// that is itself such a note.
fn before_a_new_key(kind: &str) -> Option<&'static str> {
    match kind {
        TOOL => Some(TOOL_BEFORE_A_NEW_KEY),
        LOGIN => Some(LOGIN_BEFORE_A_NEW_KEY),
        TOOL_BEFORE_A_NEW_KEY => Some(TOOL_BEFORE_A_NEW_KEY),
        LOGIN_BEFORE_A_NEW_KEY => Some(LOGIN_BEFORE_A_NEW_KEY),
        _ => None,
    }
}

/// Whether an entry of `kind` is purlis's note that a new key broke an answer: never an answer.
fn a_note(kind: &str) -> bool {
    kind == TOOL_BEFORE_A_NEW_KEY || kind == LOGIN_BEFORE_A_NEW_KEY
}

/// The most bytes read of the file: far past [`MOST_KEPT`] entries.
const MOST_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// How long a writer waits for another's turn at the file.
const WAIT: Duration = Duration::from_secs(10);

/// The most entries kept: a bound on a damaged file.
const MOST_KEPT: usize = 1024;

/// What the lock on the file is called.
const WHAT: &str = "the kept pool answers";

/// Where a persona's login stands on a pool as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The person opted the login in for the pool as it is now.
    Allowed,
    /// Nobody was asked.
    Unasked,
    /// The person answered for the pool as it was: it or its runner changed since.
    Changed,
    /// The person kept the login off on this pool, as it is now.
    KeptOff,
    /// The person opted the login in, and it stopped counting because purlis made a new seal key
    /// on this machine (#9838): it asks again, saying so. Never an opt-in.
    NewSealKey,
}

/// **One opt-in as the Granted list shows it** (#7190 item 2): the persona, the login by its
/// identity, the name it was declared by and the pool. Never a value of the login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Granted {
    pub persona: String,
    /// The login's identity, which Remove names it by. Not what the person reads.
    pub login: String,
    /// The login as its persona declared it: what the Granted list shows.
    pub name: String,
    pub pool: String,
    /// What it stands for.
    pub bound: Bound,
}

/// **One run of a persona's declared tool on a pool**, as a standing Allow is asked about it.
#[derive(Debug, Clone, Copy)]
pub struct ToolUse<'a> {
    /// The project's root.
    pub project: &'a Path,
    pub persona: &'a str,
    /// The tool's name.
    pub tool: &'a str,
    /// The vault its values come from.
    pub vault: &'a str,
    /// The digest of its declaration ([`declaration_digest`]).
    pub declared: &'a str,
}

/// The digest of everything `tool`'s declaration says.
pub fn declaration_digest(tool: &crate::sandbox::tools::Tool) -> String {
    use sha2::Digest;
    let text = format!("purlis pool tool 1\n{}", tool.whole());
    crate::extension::hex(&sha2::Sha256::digest(text.as_bytes()))
}

/// Where a persona's tool stands on a pool as it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolStanding {
    /// The person allowed it, on the day `at`, for all of this as it is now.
    Allowed { at: u64 },
    /// No standing Allow is kept: each run asks.
    Unasked,
    /// The person allowed it on the day `at`, and something it was bound to changed since.
    Changed { at: u64, changed: Vec<Thing> },
}

/// **One standing Allow of a tool, as the Allowed list shows it.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolGranted {
    pub persona: String,
    pub tool: String,
    pub pool: String,
    /// When it was given, in seconds since 1970.
    pub at: u64,
    pub bound: Bound,
    pub vault: String,
    pub declared: String,
    /// Kept on this machine. `false` for one the store could not take, held in memory for this
    /// run of the app only, which the Allowed list says (#9740).
    pub lasting: bool,
}

/// **A thing an answer is bound to, that can change.**
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    Definition,
    Image,
    Runner,
    Engine,
    Mark,
    Declaration,
    Vault,
    /// purlis made a new seal key on this machine, so no answer sealed before counts (#9741).
    SealKey,
}

impl Thing {
    /// How the person reads it.
    pub fn said(self) -> &'static str {
        match self {
            Thing::Definition => "the pool's definition",
            Thing::Image => "the pool's image",
            Thing::Runner => "the pool's runner",
            Thing::Engine => "the engine the pool runs on",
            Thing::Mark => "your This is my own mark",
            Thing::Declaration => "the tool's declaration",
            Thing::Vault => "the tool's vault",
            Thing::SealKey => "purlis's seal key",
        }
    }
}

/// **What differs of the pool between `was` and `now`.** A new image changes the definition's
/// digest too, so the definition is named only where the image is the same.
pub fn bound_changes(was: &Bound, now: &Bound) -> Vec<Thing> {
    let mut changed = Vec::new();
    if was.image != now.image {
        changed.push(Thing::Image);
    } else if was.definition != now.definition {
        changed.push(Thing::Definition);
    }
    if (&was.runner, &was.runner_key, &was.runner_image, &was.pod)
        != (&now.runner, &now.runner_key, &now.runner_image, &now.pod)
    {
        changed.push(Thing::Runner);
    }
    if was.engine != now.engine {
        changed.push(Thing::Engine);
    }
    if was.marked != now.marked {
        changed.push(Thing::Mark);
    }
    // A field no name above covers is still a change, and is said as the pool's definition.
    if changed.is_empty() && was != now {
        changed.push(Thing::Definition);
    }
    changed
}

/// "the pool's image and the tool's vault".
pub fn things_said(changed: &[Thing]) -> String {
    let said: Vec<&str> = changed.iter().map(|one| one.said()).collect();
    match said.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
    }
}

/// The day of `at`, in this machine's time zone: "16 Dec".
pub fn day_said(at: u64) -> String {
    jiff::Timestamp::from_second(i64::try_from(at).unwrap_or(0)).map_or_else(
        |_| "an earlier day".to_owned(),
        |then| {
            then.to_zoned(jiff::tz::TimeZone::system())
                .strftime("%-d %b")
                .to_string()
        },
    )
}

/// **Why an answer given for the pool as `was` no longer holds**, by what this machine keeps of
/// it under `config_root` now; `None` where it holds, or nothing can be told. No cluster is
/// asked, so a cluster runner's pod is taken as it was.
pub fn pool_no_longer_holds(config_root: &Path, was: &Bound) -> Option<String> {
    pool_no_longer_holds_with(
        crate::dockerpool::Docker::engine_on_this_machine(),
        config_root,
        was,
    )
}

/// [`pool_no_longer_holds`] on `engine`, the engine this machine's Docker pools run on.
pub fn pool_no_longer_holds_with(
    engine: Result<PathBuf, String>,
    config_root: &Path,
    was: &Bound,
) -> Option<String> {
    let gone = || Some("the pool is not on this machine any more".to_owned());
    let now = if was.on_a_cluster() {
        match crate::runners::cluster_runner_for(config_root, &was.pool) {
            Ok(Some((pool, kept))) => Bound::of_cluster(&pool, &kept, &was.pod),
            Ok(None) => return gone(),
            Err(_) => return None,
        }
    } else {
        match crate::runners::pools(config_root) {
            Ok(pools) if pools.iter().any(|one| one.name() == was.pool) => {}
            Ok(_) => return gone(),
            Err(_) => return None,
        }
        match Bound::over_the_link_with_kinded(engine, config_root, &was.pool, None) {
            Ok(now) => now,
            Err(NotSent::NotYours(_)) => {
                return Some("purlis no longer shows the pool's runner is yours".to_owned());
            }
            Err(NotSent::Unconfirmed(_)) => return None,
        }
    };
    let changed = bound_changes(was, &now);
    (!changed.is_empty()).then(|| format!("{} changed", things_said(&changed)))
}

/// One entry, as the sealed set's text holds it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Stored {
    /// What a failed removal names it by. One without is never read.
    nonce: String,
    /// The anchor of the project a tool's Allow is for; empty for a login.
    #[serde(default)]
    project: String,
    persona: String,
    /// The login's identity, or the tool's name.
    id: String,
    /// The login as declared, or the tool's name.
    name: String,
    bound: Bound,
    #[serde(default)]
    vault: String,
    #[serde(default)]
    declared: String,
    #[serde(default)]
    at: u64,
}

impl Stored {
    fn tool_granted(self, lasting: bool) -> ToolGranted {
        ToolGranted {
            lasting,
            persona: self.persona,
            tool: self.id,
            pool: self.bound.pool.clone(),
            at: self.at,
            bound: self.bound,
            vault: self.vault,
            declared: self.declared,
        }
    }

    fn tool_standing(&self, used: &ToolUse<'_>, now: &Bound) -> ToolStanding {
        // Decided on the whole of what it was given for; the names are only for the words.
        if self.bound == *now && self.vault == used.vault && self.declared == used.declared {
            return ToolStanding::Allowed { at: self.at };
        }
        let mut changed = bound_changes(&self.bound, now);
        if self.vault != used.vault {
            changed.push(Thing::Vault);
        } else if self.declared != used.declared {
            changed.push(Thing::Declaration);
        }
        ToolStanding::Changed {
            at: self.at,
            changed,
        }
    }
}

/// **A removal the store could not take**: why, and whether it stays removed after a restart.
/// Where `lasting` is false it holds for this run alone, and the person is told so.
#[derive(Debug)]
pub struct NotTaken {
    /// What the store said. For the log: the person is not shown it.
    pub why: std::io::Error,
    /// The store was taken away whole, or the keyring no longer vouches for it, so it holds
    /// after a restart.
    pub lasting: bool,
}

/// An answer about a login this run holds.
#[derive(Debug)]
struct Given {
    bound: Bound,
    allowed: bool,
    name: String,
}

/// Which opt-in: a persona's login, by its identity, on a pool.
type Key = (String, String, String);

/// Which standing Allow: a project, a persona's tool, a pool.
type ToolKey = (String, String, String, String);

/// **What came of an Always allow on a pool's tool** ([`OptIns::allow_tool`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolAllow {
    /// Kept on this machine: it outlasts a restart.
    Kept,
    /// The store could not take it: held in memory for this run of the app only.
    ForThisRun,
    /// This machine forgot the project while it was being kept: it takes none.
    Forgotten,
}

/// What came of keeping one answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    Yes,
    No,
    /// Its condition did not hold once the file was held alone: nothing was written.
    Refused,
}

/// **The answers about pools**, by persona, login or tool, and pool. What cannot be kept is held
/// in memory for this run; the rest is read afresh at each use.
#[derive(Debug, Default)]
pub struct OptIns {
    held: Mutex<HashMap<Key, Given>>,
    held_tools: Mutex<HashMap<ToolKey, Stored>>,
    /// The config folder the answers are kept in, where they are.
    stored: Option<PathBuf>,
    /// The nonces of kept answers whose removal failed in this run: never read again.
    revoked: Mutex<HashSet<String>>,
    /// The projects, by their anchor, this holder took the Allows of because this machine forgot
    /// them (#9840): an Always allow still being kept for one keeps nothing.
    forgotten: Mutex<HashSet<String>>,
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl OptIns {
    /// Answers kept in the config folder `config_root`, read afresh at each use so every holder
    /// of it, one per project, agrees. The unsealed files of before are removed.
    pub fn stored_in(config_root: &Path) -> OptIns {
        for old in OLD_IN_CONFIG {
            let _ = std::fs::remove_file(config_root.join(old));
        }
        OptIns {
            stored: Some(config_root.to_path_buf()),
            ..OptIns::default()
        }
    }

    /// The config folder the answers are kept in, where they are.
    pub fn config_root(&self) -> Option<&Path> {
        self.stored.as_deref()
    }

    fn key(persona: &str, login: &str, pool: &str) -> Key {
        (persona.to_owned(), login.to_owned(), pool.to_owned())
    }

    fn tool_key(project: &str, persona: &str, tool: &str, pool: &str) -> ToolKey {
        (
            project.to_owned(),
            persona.to_owned(),
            tool.to_owned(),
            pool.to_owned(),
        )
    }

    /// The file, where answers are kept.
    fn file(&self) -> Option<PathBuf> {
        self.stored
            .as_ref()
            .map(|root| crate::machine::dir(root).join(IN_CONFIG))
    }

    /// What the seals are anchored by: a digest of purlis's config folder, so each config folder
    /// on one keyring has an anchor of its own, and none of one holds in another.
    fn anchor(&self) -> String {
        self.stored.as_ref().map_or_else(String::new, |root| {
            crate::sandbox::local::anchor_key(&crate::machine::dir(root))
        })
    }

    /// The set as the file says now: empty where it does not read, or is a link.
    fn load(&self) -> sealed_set::Set {
        use std::io::Read as _;
        let Some(file) = self.file() else {
            return sealed_set::Set::default();
        };
        match std::fs::symlink_metadata(&file) {
            Ok(there) if there.is_file() => {}
            _ => return sealed_set::Set::default(),
        }
        let mut text = String::new();
        match std::fs::File::open(&file)
            .and_then(|open| open.take(MOST_FILE_BYTES).read_to_string(&mut text))
        {
            Ok(_) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => sealed_set::Set::default(),
        }
    }

    /// Every entry written, whether or not it counts: what a removal takes.
    fn written(&self) -> Vec<(String, Stored)> {
        self.load()
            .entries
            .into_iter()
            .filter_map(|entry| {
                let stored = serde_json::from_str(&entry.text).ok()?;
                Some((entry.kind, stored))
            })
            .collect()
    }

    /// **The entries that count**: in the app, those whose seal holds; never one whose removal
    /// failed.
    fn counting(&self) -> Vec<(String, Stored)> {
        let set = self.load();
        let pairs: Vec<(String, String)> = if sealed_set::decides() {
            set.verify(STORE, &self.anchor()).holding
        } else {
            set.entries
                .into_iter()
                .map(|entry| (entry.kind, entry.text))
                .collect()
        };
        let revoked = lock(&self.revoked).clone();
        pairs
            .into_iter()
            .filter_map(|(kind, text)| {
                let stored: Stored = serde_json::from_str(&text).ok()?;
                (!stored.nonce.is_empty() && !revoked.contains(&stored.nonce))
                    .then_some((kind, stored))
            })
            .collect()
    }

    /// **One read-modify-write of the file, alone** (across processes: a lock file beside it),
    /// keeping the entries `keep` keeps and adding `add`, sealed in the app. A failure to lock,
    /// seal or write is answered, and nothing is ever written without the lock.
    pub(super) fn update(
        &self,
        wait: Duration,
        keep: impl Fn(&str, &Stored) -> bool,
        add: Option<(&str, &Stored)>,
    ) -> std::io::Result<()> {
        self.update_if(wait, keep, add, || true).map(|_| ())
    }

    /// [`Self::update`], done only where `may` holds once the file is held alone. Whether it was.
    fn update_if(
        &self,
        wait: Duration,
        keep: impl Fn(&str, &Stored) -> bool,
        add: Option<(&str, &Stored)>,
        may: impl Fn() -> bool,
    ) -> std::io::Result<bool> {
        let (Some(root), Some(file)) = (self.stored.as_ref(), self.file()) else {
            return Ok(true);
        };
        let _alone = crate::filelock::beside(&file, wait, WHAT)?;
        if !may() {
            return Ok(false);
        }
        let revoked = lock(&self.revoked).clone();
        let kept = |kind: &str, text: &str| {
            serde_json::from_str::<Stored>(text)
                .is_ok_and(|one| !revoked.contains(&one.nonce) && keep(kind, &one))
        };
        let text = match add {
            Some((_, one)) => Some(serde_json::to_string(one).map_err(std::io::Error::other)?),
            None => None,
        };
        let added = add.map(|(kind, _)| kind).zip(text.as_deref());
        let mut set = self.load();
        // The first rewrite since purlis made a new seal key keeps each tool's Allow the key
        // broke as a sealed note of that, so every Ask it touches says why, not only the first
        // (#9741). After it the set is anchored again, and nothing on disk is vouched for.
        let replaced = self.key_replaced();
        if sealed_set::decides() {
            // No more than the set keeps of anything (#9840): a file stuffed with entries for
            // the window carries no more notes than an honest one could.
            // A login's opt-in is carried over as a tool's Allow is (#9838).
            let before: Vec<(&str, String)> = if replaced {
                set.entries
                    .iter()
                    .filter_map(|one| {
                        let note = before_a_new_key(&one.kind)?;
                        kept(note, &one.text).then(|| (note, one.text.clone()))
                    })
                    .take(MOST_KEPT)
                    .collect()
            } else {
                Vec::new()
            };
            let adds: Vec<(&str, &str)> = added
                .into_iter()
                .chain(before.iter().map(|(note, text)| (*note, text.as_str())))
                .collect();
            set.rewrite(STORE, &self.anchor(), kept, &adds)?;
        } else {
            set.entries.retain(|one| kept(&one.kind, &one.text));
            if let Some((kind, text)) = added {
                set.entries.push(sealed_set::Entry {
                    kind: kind.to_owned(),
                    text: text.to_owned(),
                    ..sealed_set::Entry::default()
                });
            }
        }
        let text = serde_json::to_string_pretty(&set).map_err(std::io::Error::other)?;
        crate::rewrite::replace(
            &crate::machine::dir(root),
            &file,
            format!("{text}\n").as_bytes(),
            crate::rewrite::Mode::Private,
        )?;
        if replaced
            && let Err(why) = crate::secrets::seal::unlist_replaced(&[ANCHOR_KIND], &self.anchor())
        {
            tracing::debug!("purlis: the kept pool answers stay on the new key's list ({why})");
        }
        Ok(true)
    }

    /// Keeps `one`, of `kind`, in place of every entry `replaces` names. Whether it was kept.
    fn keep(&self, kind: &str, one: &Stored, replaces: impl Fn(&str, &Stored) -> bool) -> bool {
        self.keep_if(kind, one, replaces, || true) == Kept::Yes
    }

    /// [`Self::keep`], done only where `may` holds once the file is held alone.
    fn keep_if(
        &self,
        kind: &str,
        one: &Stored,
        replaces: impl Fn(&str, &Stored) -> bool,
        may: impl Fn() -> bool,
    ) -> Kept {
        if self.stored.is_none() {
            return Kept::No;
        }
        // A note that a new key broke an Allow is no answer, and never stands in the way of one
        // (#9840).
        let others = self
            .counting()
            .iter()
            .filter(|(of, other)| !a_note(of) && !replaces(of, other))
            .count();
        if others >= MOST_KEPT {
            return Kept::No;
        }
        match self.update_if(
            WAIT,
            |of, other| !replaces(of, other),
            Some((kind, one)),
            may,
        ) {
            Ok(true) => Kept::Yes,
            Ok(false) => Kept::Refused,
            Err(why) => {
                tracing::warn!("purlis: an answer about a pool was not kept ({why})");
                Kept::No
            }
        }
    }

    /// **Whether this machine forgot `project`** (You › This machine; #9840): this holder was told
    /// to forget it ([`Self::forget_project`]), and the machine store does not remember it again
    /// since, as an open of it would. A project that only aged out of the recents was never
    /// forgotten here, so its Allows are kept.
    fn forgot(&self, project: &Path) -> bool {
        let key = crate::sandbox::local::anchor_key(project);
        if !lock(&self.forgotten).contains(&key) {
            return false;
        }
        let Some(root) = self.stored.as_deref() else {
            return true;
        };
        !crate::machine::read(root)
            .store
            .recents
            .iter()
            .any(|one| crate::sandbox::local::anchor_key(&one.plane) == key)
    }

    /// **Takes every entry `matching` names out of the store.** Where the store cannot be
    /// rewritten, they are held removed for this run and the whole file is taken away, so every
    /// answer is asked again; the error says whether that lasts.
    fn take_out(
        &self,
        wait: Duration,
        matching: impl Fn(&str, &Stored) -> bool,
    ) -> Result<(), NotTaken> {
        let nonces: Vec<String> = self
            .written()
            .into_iter()
            .filter(|(kind, one)| matching(kind, one))
            .map(|(_, one)| one.nonce)
            .collect();
        if nonces.is_empty() {
            return Ok(());
        }
        let Err(why) = self.update(wait, |kind, one| !matching(kind, one), None) else {
            return Ok(());
        };
        lock(&self.revoked).extend(nonces);
        let dropped = self.file().is_some_and(|file| {
            crate::filelock::beside(&file, wait, WHAT).is_ok_and(
                |_alone| match std::fs::remove_file(&file) {
                    Ok(()) => true,
                    Err(gone) => gone.kind() == std::io::ErrorKind::NotFound,
                },
            )
        });
        // Where the file cannot be changed at all, the keyring stops vouching for it: that
        // needs no file, and every answer is asked again, after a restart too.
        let lasting =
            dropped || (sealed_set::decides() && self.load().void(STORE, &self.anchor()).is_ok());
        tracing::warn!(
            "purlis: an answer about a pool could not be taken out of the store ({why}); {}",
            if lasting {
                "every kept answer was dropped, and is asked again"
            } else {
                "the removal holds for this run only"
            }
        );
        Err(NotTaken { why, lasting })
    }

    /// The person opts `persona`'s login `login` (its identity), declared as `name`, in for the
    /// pool as `bound` says.
    pub fn allow(&self, persona: &str, login: &str, name: &str, bound: Bound) {
        let key = Self::key(persona, login, &bound.pool);
        lock(&self.held).remove(&key);
        let stored = Stored {
            nonce: ulid::Ulid::generate().to_string(),
            project: String::new(),
            persona: persona.to_owned(),
            id: login.to_owned(),
            name: name.to_owned(),
            bound: bound.clone(),
            vault: String::new(),
            declared: String::new(),
            at: 0,
        };
        let replaces = |kind: &str, one: &Stored| {
            of_a_login(kind) && one.persona == persona && one.id == login && one.bound.pool == key.2
        };
        if !self.keep(LOGIN, &stored, replaces) {
            lock(&self.held).insert(
                key.clone(),
                Given {
                    bound,
                    allowed: true,
                    name: name.to_owned(),
                },
            );
        }
    }

    /// The person keeps `persona`'s login `login` (declared as `name`) off on the pool as
    /// `bound` says it is, for this run alone: it takes the opt-in kept for it away. **A removal
    /// the store could not take is answered, and the opt-in no longer applies**, and the refusal
    /// stands for this run either way.
    pub fn keep_off(
        &self,
        persona: &str,
        login: &str,
        name: &str,
        bound: Bound,
    ) -> Result<(), NotTaken> {
        self.keep_off_within(WAIT, persona, login, name, bound)
    }

    pub(super) fn keep_off_within(
        &self,
        wait: Duration,
        persona: &str,
        login: &str,
        name: &str,
        bound: Bound,
    ) -> Result<(), NotTaken> {
        let taken = self.take_out(wait, |kind, one| {
            of_a_login(kind)
                && one.persona == persona
                && one.id == login
                && one.bound.pool == bound.pool
        });
        lock(&self.held).insert(
            Self::key(persona, login, &bound.pool),
            Given {
                bound,
                allowed: false,
                name: name.to_owned(),
            },
        );
        taken
    }

    /// Every answer given about pool `pool`, a login's and a tool's: its mark was taken back
    /// (#4071), or it was forgotten. **A removal the store could not take is answered, and they
    /// no longer apply.**
    pub fn forget_pool(&self, pool: &str) -> Result<(), NotTaken> {
        self.forget_pool_within(WAIT, pool)
    }

    pub(super) fn forget_pool_within(&self, wait: Duration, pool: &str) -> Result<(), NotTaken> {
        lock(&self.held).retain(|(_, _, of), _| of != pool);
        lock(&self.held_tools).retain(|(_, _, _, of), _| of != pool);
        self.take_out(wait, |_, one| one.bound.pool == pool)
    }

    /// **Every standing Allow of a tool kept for the project at `project`**: the project was
    /// forgotten on this machine (#9739), so the Allowed list and the kept set hold only what is
    /// still there. A login's opt-in is every project's, and stays. **A removal the store could
    /// not take is answered, and they no longer apply.**
    pub fn forget_project(&self, project: &Path) -> Result<(), NotTaken> {
        self.forget_project_within(WAIT, project)
    }

    pub(super) fn forget_project_within(
        &self,
        wait: Duration,
        project: &Path,
    ) -> Result<(), NotTaken> {
        let project = crate::sandbox::local::anchor_key(project);
        // Marked first, so an Always allow kept from here on sees it (`allow_tool`).
        lock(&self.forgotten).insert(project.clone());
        lock(&self.held_tools).retain(|(of, _, _, _), _| *of != project);
        self.take_out(wait, |kind, one| of_a_tool(kind) && one.project == project)
    }

    /// **The person removes the opt-in** of `persona`'s login `login` on pool `pool`: the next
    /// login asks. Whether one was there, or why it could not be taken out of the store: then it
    /// is held removed all the same and no longer applies.
    pub fn remove(&self, persona: &str, login: &str, pool: &str) -> Result<bool, NotTaken> {
        self.remove_within(WAIT, persona, login, pool)
    }

    pub(super) fn remove_within(
        &self,
        wait: Duration,
        persona: &str,
        login: &str,
        pool: &str,
    ) -> Result<bool, NotTaken> {
        let was = self
            .granted()
            .iter()
            .any(|one| one.persona == persona && one.login == login && one.pool == pool);
        lock(&self.held).remove(&Self::key(persona, login, pool));
        self.take_out(wait, |kind, one| {
            of_a_login(kind) && one.persona == persona && one.id == login && one.bound.pool == pool
        })?;
        Ok(was)
    }

    /// **The login opt-ins in force**, for the Granted list: kept ones and this run's, never a
    /// refusal.
    pub fn granted(&self) -> Vec<Granted> {
        let shown = |login: &str, name: &str| if name.is_empty() { login } else { name }.to_owned();
        let kept = self
            .counting()
            .into_iter()
            .filter(|(kind, _)| kind == LOGIN)
            .map(|(_, one)| Granted {
                name: shown(&one.id, &one.name),
                persona: one.persona,
                login: one.id,
                pool: one.bound.pool.clone(),
                bound: one.bound,
            });
        let mut all: Vec<Granted> = kept
            .chain(
                lock(&self.held)
                    .iter()
                    .filter(|(_, given)| given.allowed)
                    .map(|((persona, login, pool), given)| Granted {
                        persona: persona.clone(),
                        login: login.clone(),
                        name: shown(login, &given.name),
                        pool: pool.clone(),
                        bound: given.bound.clone(),
                    }),
            )
            .collect();
        all.sort_by(|a, b| (&a.pool, &a.persona, &a.login).cmp(&(&b.pool, &b.persona, &b.login)));
        all.dedup_by(|a, b| (&a.pool, &a.persona, &a.login) == (&b.pool, &b.persona, &b.login));
        all
    }

    /// Where `persona`'s login `login` stands on the pool as `now` says it is. **The store is
    /// looked at before this run's memory**, so a removal or a yes another process made is seen
    /// without a restart.
    pub fn standing(&self, persona: &str, login: &str, now: &Bound) -> Standing {
        if let Some((_, one)) = self.counting().into_iter().find(|(kind, one)| {
            kind == LOGIN && one.persona == persona && one.id == login && one.bound.pool == now.pool
        }) {
            return if one.bound == *now {
                Standing::Allowed
            } else {
                Standing::Changed
            };
        }
        match lock(&self.held).get(&Self::key(persona, login, &now.pool)) {
            None => {}
            Some(given) if given.bound != *now => return Standing::Changed,
            Some(given) if given.allowed => return Standing::Allowed,
            Some(_) => return Standing::KeptOff,
        }
        // Kept, and no longer counted because purlis made a new seal key (#9838): purlis's own
        // sealed note of that, or, until the set is written again, the entry the key broke. Only
        // words: nothing is opted in on either.
        let this =
            |one: &Stored| one.persona == persona && one.id == login && one.bound.pool == now.pool;
        if self
            .counting()
            .iter()
            .any(|(kind, one)| kind == LOGIN_BEFORE_A_NEW_KEY && this(one))
            || (self
                .written()
                .iter()
                .any(|(kind, one)| kind == LOGIN && this(one))
                && self.key_replaced())
        {
            return Standing::NewSealKey;
        }
        Standing::Unasked
    }

    /// **The person allows `used` without an Ask**, on the pool as `bound` says, at `at`: in
    /// place of any standing Allow kept for that persona's tool on that pool. Whether it was kept
    /// on this machine: where the store could not take it, it is held for this run of the app
    /// only, and the person is told so (#9740). A project this machine forgot while it was being
    /// kept takes none (#9840): asked once the file is held alone, and again after the write, so
    /// no Allow comes back after the forget.
    #[must_use = "an Allow held for this run only is said to the person"]
    pub fn allow_tool(&self, used: &ToolUse<'_>, bound: Bound, at: u64) -> ToolAllow {
        let project = crate::sandbox::local::anchor_key(used.project);
        let key = Self::tool_key(&project, used.persona, used.tool, &bound.pool);
        let stored = Stored {
            nonce: ulid::Ulid::generate().to_string(),
            project,
            persona: used.persona.to_owned(),
            id: used.tool.to_owned(),
            name: used.tool.to_owned(),
            bound,
            vault: used.vault.to_owned(),
            declared: used.declared.to_owned(),
            at,
        };
        lock(&self.held_tools).remove(&key);
        let replaces = |kind: &str, one: &Stored| {
            of_a_tool(kind)
                && one.project == key.0
                && one.persona == key.1
                && one.id == key.2
                && one.bound.pool == key.3
        };
        let forgot = || self.forgot(used.project);
        match self.keep_if(TOOL, &stored, replaces, || !forgot()) {
            // A forget takes a project's Allows out only after this machine forgot it, so one
            // that read the store just before this was written, and missed it, is seen here.
            Kept::Yes if forgot() => {
                let nonce = stored.nonce.as_str();
                if let Err(why) =
                    self.take_out(WAIT, |kind, one| of_a_tool(kind) && one.nonce == nonce)
                {
                    tracing::warn!(
                        "purlis: an Allow of a forgotten project could not be taken out ({})",
                        why.why
                    );
                }
                ToolAllow::Forgotten
            }
            Kept::Yes => ToolAllow::Kept,
            Kept::Refused => ToolAllow::Forgotten,
            Kept::No => {
                // Asked with the held Allows locked, which a forget clears after this machine
                // forgot the project: either this sees it forgotten, or the forget clears this.
                let mut held = lock(&self.held_tools);
                if forgot() {
                    return ToolAllow::Forgotten;
                }
                held.insert(key.clone(), stored);
                ToolAllow::ForThisRun
            }
        }
    }

    /// Where `used` stands on the pool as `now` says it is.
    pub fn tool_standing(&self, used: &ToolUse<'_>, now: &Bound) -> ToolStanding {
        let project = crate::sandbox::local::anchor_key(used.project);
        // An Allow this run holds in memory is one the store could not take, so it is newer
        // than what the store says.
        let held = lock(&self.held_tools)
            .get(&Self::tool_key(
                &project,
                used.persona,
                used.tool,
                &now.pool,
            ))
            .map(|one| one.tool_standing(used, now));
        if let Some(allowed @ ToolStanding::Allowed { .. }) = held {
            return allowed;
        }
        let this = |kind: &str, one: &Stored| {
            of_a_tool(kind)
                && one.project == project
                && one.persona == used.persona
                && one.id == used.tool
                && one.bound.pool == now.pool
        };
        let counted = self
            .counting()
            .into_iter()
            .filter(|(kind, one)| this(kind, one))
            .min_by_key(|(kind, _)| kind != TOOL);
        match counted {
            Some((kind, one)) if kind == TOOL => return one.tool_standing(used, now),
            // purlis's own sealed note that a new key broke it: sealed by the app, so it still
            // holds once the vouch for the set as a whole has ended.
            Some((_, one)) if held.is_none() => {
                return ToolStanding::Changed {
                    at: one.at,
                    changed: vec![Thing::SealKey],
                };
            }
            _ => {}
        }
        if let Some(held) = held {
            return held;
        }
        // Kept, and no longer counted because purlis made a new seal key: the Ask says so.
        // Only words: nothing is allowed on what an unverified entry says.
        match self
            .written()
            .into_iter()
            .find(|(kind, one)| this(kind, one))
        {
            Some((_, one)) if self.key_replaced() => ToolStanding::Changed {
                at: one.at,
                changed: vec![Thing::SealKey],
            },
            _ => ToolStanding::Unasked,
        }
    }

    /// Whether purlis vouches that this set's seals broke because it made a new seal key, never
    /// because something edited it (#9741), as for a project's policy
    /// ([`crate::sandbox::local::broken_by_a_new_key`]). Only until the set is anchored again:
    /// its first rewrite since the new key carries what the key broke over as sealed notes, and
    /// an entry written after that is no Allow of the person's.
    fn key_replaced(&self) -> bool {
        self.stored.is_some()
            && sealed_set::decides()
            && !crate::secrets::seal::key_is_foreign()
            && !sealed_set::Set::anchored(STORE, &self.anchor())
            && crate::secrets::seal::replaced().vouches(&[ANCHOR_KIND], &self.anchor())
    }

    /// **The standing Allows of the project at `project`**, for the Allowed list.
    pub fn tool_grants(&self, project: &Path) -> Vec<ToolGranted> {
        let project = crate::sandbox::local::anchor_key(project);
        // This run's first: an Allow held in memory is newer than any the store has for it.
        let held: Vec<ToolGranted> = lock(&self.held_tools)
            .values()
            .filter(|one| one.project == project)
            .cloned()
            .map(|one| one.tool_granted(false))
            .collect();
        let kept = self
            .counting()
            .into_iter()
            .filter(|(kind, one)| kind == TOOL && one.project == project)
            .map(|(_, one)| one.tool_granted(true));
        let mut all: Vec<ToolGranted> = held.into_iter().chain(kept).collect();
        all.sort_by(|a, b| (&a.pool, &a.persona, &a.tool).cmp(&(&b.pool, &b.persona, &b.tool)));
        all.dedup_by(|a, b| (&a.pool, &a.persona, &a.tool) == (&b.pool, &b.persona, &b.tool));
        all
    }

    /// **The person removes the standing Allow** of `persona`'s tool `tool` on pool `pool` in
    /// the project at `project`: the next run asks. Whether one was there.
    pub fn remove_tool(
        &self,
        project: &Path,
        persona: &str,
        tool: &str,
        pool: &str,
    ) -> Result<bool, NotTaken> {
        let was = self
            .tool_grants(project)
            .iter()
            .any(|one| one.persona == persona && one.tool == tool && one.pool == pool);
        let project = crate::sandbox::local::anchor_key(project);
        lock(&self.held_tools).remove(&Self::tool_key(&project, persona, tool, pool));
        self.take_out(WAIT, |kind, one| {
            of_a_tool(kind)
                && one.project == project
                && one.persona == persona
                && one.id == tool
                && one.bound.pool == pool
        })?;
        Ok(was)
    }
}
