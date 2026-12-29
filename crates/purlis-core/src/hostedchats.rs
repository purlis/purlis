// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a session host composed for each chat it started in a sandbox** (#2047): its persona,
//! its folder, the harness, and what its sandbox was compiled to here, with the tools its start
//! armed here ([`crate::sandbox::Confines`]).
//!
//! A runner composes its harness chats itself (ADR 0078, amended 2026-10-17), so the runner's
//! host, not the desktop's window, holds the only record of what a runner chat's sandbox armed.
//! When the desktop sends the values of one `secret exec` for such a chat, the runner's host
//! runs the declared tool held to this record, exactly as the window runs one for a chat of its
//! own ([`crate::secrets::brokered::serve_handed`]). The record is this process's memory alone:
//! made as [`crate::hoststart`] composes the start, gone when the chat's hook channel forgets
//! it. It holds no value.
//!
//! **A run is held to the chat's sandbox as it is now** (#3407): what it was compiled to as the
//! chat started, with the hosts its confinement here allows live since, read from that
//! confinement's own board as each run asks ([`Composed::live`]). An Allow on a block's Notice
//! for the chat reaches its tool's next run here, and taking it back narrows that run again, as
//! a run for a chat of the desktop's own is held (`confines_now` in the app).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use purlis_session_protocol::session::ReachNow;

use crate::harness::Harness;
use crate::sandbox::Confines;
use crate::sandbox::reach::by_of;
use crate::secrets::Env;
use crate::secrets::brokered::Asker;

/// One chat a host composed in a sandbox.
#[derive(Debug, Clone)]
pub struct Composed {
    pub persona: Option<String>,
    /// The folder it runs in.
    pub folder: PathBuf,
    pub harness: Option<Harness>,
    /// What its sandbox was compiled to here, with the tools its start armed here.
    pub confines: Confines,
    /// What its confinement here allows live now (#3407): `None` where this host keeps no
    /// confinement it can read, and the chat's runs are held to what it was compiled to.
    pub live: Option<Reached>,
}

/// What a chat's confinement holds now, read from its board as it is asked: the hosts allowed
/// live since the chat started, none once the confinement has ended. The same type as the host
/// crate's `purlis_host::ReachOf`, which hands it over.
pub type Live = Arc<dyn Fn() -> ReachNow + Send + Sync + 'static>;

/// [`Live`], kept with a chat's record.
#[derive(Clone)]
pub struct Reached(pub Live);

impl std::fmt::Debug for Reached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reached(..)")
    }
}

/// Each chat composed here, by its project's path and its number there.
type Held = HashMap<(PathBuf, u32), Composed>;

fn held() -> MutexGuard<'static, Held> {
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    HELD.get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Chat `number` of the project at `root` was composed here as `composed`.
pub fn record(root: &Path, number: u32, composed: Composed) {
    running_on().remove(&(root.to_path_buf(), number));
    held().insert((root.to_path_buf(), number), composed);
}

/// Chat `number` of the project at `root` is gone: nothing of it is kept.
pub fn forget(root: &Path, number: u32) {
    running_on().remove(&(root.to_path_buf(), number));
    held().remove(&(root.to_path_buf(), number));
}

/// Each sandboxed chat the last host composed and this one took back, by its project's path and
/// its number there.
type RunningOn = std::collections::HashSet<(PathBuf, u32)>;

fn running_on() -> MutexGuard<'static, RunningOn> {
    static RUNNING_ON: OnceLock<Mutex<RunningOn>> = OnceLock::new();
    RUNNING_ON
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// **Chat `number` of the project at `root` ran on in its sandbox from the last host**
/// (#10269). What that sandbox armed was the last host's to know, so no run is made here for it
/// until [`took_back`] reads what that host recorded of it.
pub fn ran_on(root: &Path, number: u32) {
    running_on().insert((root.to_path_buf(), number));
}

/// Whether chat `number` of the project at `root` runs in a sandbox, as far as this host knows:
/// it composed it so, or took it back so from the last host.
pub fn is_sandboxed(root: &Path, number: u32) -> bool {
    let this = (root.to_path_buf(), number);
    // Each lock on its own: [`record`] takes them one after the other.
    let composed = held().contains_key(&this);
    composed || running_on().contains(&this)
}

/// Whether chat `number` of the project at `root` is one [`ran_on`] said.
pub fn is_running_on(root: &Path, number: u32) -> bool {
    running_on().contains(&(root.to_path_buf(), number))
}

/// What the next host needs to hold a chat's runs to its sandbox as this one does (#10464). It
/// names tools, vaults and keys, and holds no value of any.
#[derive(serde::Serialize, serde::Deserialize)]
struct Kept {
    /// The purlis that wrote it. A restart is of one version (ADR 0068, as amended for #10269), so
    /// another's is not read: what it left out would be missed by nobody.
    by: String,
    persona: Option<String>,
    folder: PathBuf,
    harness: Option<Harness>,
    confines: Confines,
}

/// **Chat `number` of the project at `root` as this host composed it**, for the next host
/// ([`took_back`]): none where it was composed in no sandbox here, or cannot be said whole.
pub fn to_keep(root: &Path, number: u32) -> Option<serde_json::Value> {
    let composed = held().get(&(root.to_path_buf(), number)).cloned()?;
    serde_json::to_value(Kept {
        by: env!("CARGO_PKG_VERSION").to_owned(),
        persona: composed.persona,
        folder: composed.folder,
        harness: composed.harness,
        confines: composed.confines,
    })
    .ok()
}

/// **Chat `number` of the project at `root`, which [ran on](ran_on), is held here to what the last
/// host recorded of it** (#10464, [`to_keep`]), with what its confinement here allows `live`. One
/// not read back whole is left as it was: no run is made for it.
pub fn took_back(
    root: &Path,
    number: u32,
    kept: &serde_json::Value,
    live: Option<Live>,
) -> Result<(), String> {
    use serde::Deserialize as _;
    if kept.get("by").and_then(|by| by.as_str()) != Some(env!("CARGO_PKG_VERSION")) {
        return Err("another version of purlis wrote it".into());
    }
    let kept = Kept::deserialize(kept).map_err(|why| why.to_string())?;
    record(
        root,
        number,
        Composed {
            persona: kept.persona,
            folder: kept.folder,
            harness: kept.harness,
            confines: kept.confines,
            live: live.map(Reached),
        },
    );
    Ok(())
}

/// Each chat composed here, sandboxed or not, by its project's path and its number there: its
/// own id and the folder it works in, what its turns are recorded under (#5427).
type Placed = HashMap<(PathBuf, u32), (String, PathBuf)>;

fn placed() -> MutexGuard<'static, Placed> {
    static PLACED: OnceLock<Mutex<Placed>> = OnceLock::new();
    PLACED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// **Chat `number` of the project at `root`, id `id`, works in `folder`** (#5427): what its
/// host records its turns under, as its hooks are heard.
pub fn record_place(root: &Path, number: u32, id: &str, folder: &Path) {
    placed().insert(
        (root.to_path_buf(), number),
        (id.to_owned(), folder.to_path_buf()),
    );
}

/// Chat `number` of the project at `root`'s id and folder, where this host composed it.
pub fn place(root: &Path, number: u32) -> Option<(String, PathBuf)> {
    placed().get(&(root.to_path_buf(), number)).cloned()
}

/// Every chat of the project at `root` this host composed and has not forgotten: its number, id
/// and folder.
pub fn placed_in(root: &Path) -> Vec<(u32, String, PathBuf)> {
    let mut all: Vec<(u32, String, PathBuf)> = placed()
        .iter()
        .filter(|((at, _), _)| at == root)
        .map(|((_, number), (id, folder))| (*number, id.clone(), folder.clone()))
        .collect();
    all.sort();
    all
}

/// Chat `number` of the project at `root` is removed: where it worked is forgotten.
pub fn forget_place(root: &Path, number: u32) {
    placed().remove(&(root.to_path_buf(), number));
}

/// **Chat `number` of the project at `root` as it asks for a run here**, where this host
/// composed it in a sandbox: the asker a brokered run is held to, from this host's own record
/// and never from a line, with the hosts its confinement allows live now (#3407). Values are
/// read in nothing here, so the environment is this process's.
pub fn asker(root: &Path, number: u32) -> Option<Asker> {
    // Counted before the chat is found composed here: a chat that ends from here on keeps no
    // GitHub App token minted for its run (#3808), as on the window's own path (`vaults.rs`).
    let ends_seen = crate::forge::apptoken::ends_so_far();
    let mut composed = held().get(&(root.to_path_buf(), number)).cloned()?;
    // Read outside the hold: the board takes locks of its own.
    if let Some(Reached(live)) = &composed.live {
        for listed in live().allowed_live {
            composed
                .confines
                .allow_live(&listed.host, by_of(listed.layer));
        }
    }
    Some(Asker {
        root: root.to_path_buf(),
        env: Env::from_process(),
        chat: number,
        id: place(root, number).map(|(id, _)| id),
        persona: composed.persona,
        folder: Some(composed.folder),
        confines: Some(composed.confines),
        harness: composed.harness,
        ends_seen: Some(ends_seen),
        chat_id: None,
        policy: None,
    })
}

#[cfg(test)]
mod tests;
