// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one setup `pool-setup.json` kept, moved into a draft.** That file held one setup for the
//! whole machine beside what each pool had proved; it keeps the second and loses the first.
//!
//! The draft is written first and the old keys are cleared after it. The draft's id is made of what
//! was moved, so a purlis that closed between the two finds it there and only clears, and an older
//! purlis that keeps another setup there since has that one moved too. A pool the setup made is
//! never turned back into a draft: chats may be set to run on it.
//!
//! An older purlis that runs beside this one writes the file under the pools' lock, so it is moved
//! under both locks. Where the old keys can't be cleared, a mark beside the draft says that this
//! setup was moved, so a draft finished or discarded since is not made again from them.

use sha2::{Digest, Sha256};

use super::super::{
    CHOICES_FILE, Choices, counted_from_chats, kept_pools, pool_of, proved, read_kept, setup_on,
};
use super::*;

/// The setup's keys. The rest of the file is about pools, or a newer purlis's, and stays.
const SETUP: [&str; 12] = [
    "kind",
    "context",
    "plugin_dir",
    "kubeconfig",
    "operator_image",
    "connect",
    "declined",
    "name",
    "name_free",
    "pool",
    "admin",
    "made",
];

/// The file the setup was kept in.
pub(super) fn old_file(config: &Path) -> PathBuf {
    crate::machine::dir(config).join(CHOICES_FILE)
}

/// Held by the read that moves the setup, for the others to wait on: each then finds it moved. It is
/// taken before the pools' lock, and never by a caller that holds that one.
const MOVING_LOCK: &str = "pool-setup-moving.lock";

/// How long the pools' lock is waited for. An add holds it for minutes, and the setup is moved at a
/// later read then.
const PATIENCE: std::time::Duration = std::time::Duration::from_millis(250);

/// Whether the file holds a setup not moved yet, or may: one that can't be read counts.
pub(super) fn is_waiting(config: &Path) -> bool {
    read_raw(config).map_or(true, |raw| holds_a_setup(&raw))
}

/// Moves the setup, where the file holds one. Nothing is written, and no lock taken, where not.
pub(super) fn moved(config: &Path) -> Result<(), Refused> {
    if !holds_a_setup(&read_raw(config)?) {
        return Ok(());
    }
    let _moving = crate::machine::Lock::named(config, MOVING_LOCK);
    if !holds_a_setup(&read_raw(config)?) {
        return Ok(());
    }
    let Some(_pools) =
        crate::machine::Lock::named_within(config, crate::machine::RUNNERS_LOCK, PATIENCE)
    else {
        return Err(Refused::Other(
            "a pool is being added or changed, so the setup kept there shows once that is done"
                .to_owned(),
        ));
    };
    moved_locked(config)
}

/// [`moved`], under the pools' lock.
pub(super) fn moved_locked(config: &Path) -> Result<(), Refused> {
    let _locked = lock(config);
    let mut raw = read_raw(config)?;
    if !holds_a_setup(&raw) {
        return Ok(());
    }
    let kept = kept_pools(config)?;
    // Before the pool it made is forgotten, which is the one not counted as tried.
    let choices = read_kept(config)?;
    let mut proved = proved::Proved::of(&choices);
    counted_from_chats(config, &mut proved, choices.pool.as_deref())?;
    let id = id_of(&raw);
    for key in SETUP {
        raw.remove(key);
    }
    proved.put_into(&mut raw);

    if !folder(config).join(mark_of(&id)).exists() {
        let made = pool_of(&choices, &kept).map(str::to_owned);
        let mut wrote = false;
        if (made.is_some() || was_chosen(&choices)) && !folder(config).join(id.file()).exists() {
            setup_on::write(config, made.as_deref())?;
            if made.is_none() {
                let mut draft = draft_of(id.clone(), choices);
                // The one started last is the one Pool setup is on, which this is.
                draft.started = after_every_other(config, draft.started);
                write(config, &id, &to_json(&draft))?;
                wrote = true;
            }
        }
        mark(config, &id).inspect_err(|_| {
            // Moved again whole, rather than made again later from keys nothing says were moved.
            if wrote {
                let _ = std::fs::remove_file(folder(config).join(id.file()));
            }
        })?;
    }
    write_raw(config, &raw)?;
    unmark(config);
    Ok(())
}

/// The mark that the setup `id` is made of was moved.
fn mark_of(id: &DraftId) -> String {
    format!("{id}{MOVED}")
}

const MOVED: &str = ".moved";

fn mark(config: &Path, id: &DraftId) -> Result<(), Refused> {
    PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|_| PrivateDirectory::open(&folder(config)))
        .and_then(|folder| folder.replace_file(&mark_of(id), b""))
        .map_err(|why| Refused::Other(format!("the pool draft could not be written: {why}")))
}

/// The old keys are cleared, so no mark is needed, this one's or an earlier one's.
fn unmark(config: &Path) {
    let Ok(entries) = std::fs::read_dir(folder(config)) else {
        return;
    };
    for entry in entries.flatten() {
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(MOVED))
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether the person was setting a pool up. The operator's image and a machine alone are what
/// Add a pool left behind of a setup it replaced.
fn was_chosen(choices: &Choices) -> bool {
    choices.kind.is_some()
        || choices.context.is_some()
        || choices.kubeconfig.is_some()
        || choices.plugin_dir.is_some()
        || choices.name.is_some()
        || choices.admin.is_some()
        || choices.made.is_some()
        || choices.declined.is_some()
}

fn draft_of(id: DraftId, choices: Choices) -> Draft {
    let mut draft = Draft {
        name: choices.name,
        name_free: choices.name_free,
        place: choices.kind,
        cluster: Cluster {
            context: choices.context,
            kubeconfig: choices.kubeconfig,
            plugin_dir: choices.plugin_dir,
            image: choices.operator_image,
        },
        machine: choices.connect,
        admin: choices.admin,
        made: choices.made,
        refused: choices.declined,
        ..Draft::empty(id, now())
    };
    // An address kept with a password in it is typed again, never carried over.
    if hold_no_credential(&mut draft).is_err() {
        draft.machine = None;
    }
    draft
}

fn holds_a_setup(raw: &Map<String, Value>) -> bool {
    SETUP.iter().any(|key| raw.contains_key(*key))
}

fn id_of(raw: &Map<String, Value>) -> DraftId {
    let mut hash = Sha256::new();
    for key in SETUP {
        if let Some(value) = raw.get(key) {
            hash.update(format!("{key}={value}\n"));
        }
    }
    let hash = hash.finalize();
    let hex: String = hash
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    DraftId(format!("moved-{hex}"))
}

/// The file's own keys, known or not. It is held to its form by [`read_kept`].
pub(in super::super) fn read_raw(config: &Path) -> Result<Map<String, Value>, Refused> {
    // Refused in its own words where it can't be read or isn't in the form.
    read_kept(config)?;
    let text = match purlis_same_user::read_private_file(&old_file(config)) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(why) => {
            return Err(Refused::Other(format!(
                "your Pool setup choices could not be read safely: {why}"
            )));
        }
    };
    serde_json::from_str(&text)
        .map_err(|why| Refused::Other(format!("your Pool setup choices: {why}")))
}

pub(in super::super) fn write_raw(config: &Path, raw: &Map<String, Value>) -> Result<(), Refused> {
    let said = |why: String| {
        Refused::Other(format!(
            "your Pool setup choices could not be written: {why}"
        ))
    };
    let text = serde_json::to_string_pretty(raw).map_err(|why| said(why.to_string()))?;
    PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|folder| folder.replace_file(CHOICES_FILE, format!("{text}\n").as_bytes()))
        .map_err(|why| said(why.to_string()))
}

#[cfg(test)]
mod tests;
