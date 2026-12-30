// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The one setup `pool-setup.json` kept, moved into a draft.** That file held one setup for the
//! whole machine beside what each pool had proved; it keeps the second and loses the first.
//!
//! The draft is written first and the old keys are cleared after it. The draft's id is made of what
//! was moved, so a purlis that closed between the two finds it there and only clears, and an older
//! purlis that keeps another setup there since has that one moved too. A pool the setup made is
//! never turned back into a draft: chats may be set to run on it.

use sha2::{Digest, Sha256};

use super::super::{
    CHOICES_FILE, Choices, counted_from_chats, kept_pools, pool_of, proved, read_kept,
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

/// Moves the setup, where the file holds one. Nothing is written, and no lock taken, where not.
pub(super) fn moved(config: &Path) -> Result<(), Refused> {
    if !holds_a_setup(&read_raw(config)?) {
        return Ok(());
    }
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

    let machine = choices.connect.clone();
    if pool_of(&choices, &kept).is_none()
        && was_chosen(&choices)
        && !folder(config).join(id.file()).exists()
    {
        let mut draft = draft_of(id.clone(), choices);
        // The one started last is the one Pool setup is on, which this is.
        let last = listed(config).drafts.iter().map(Draft::started).max();
        draft.started = draft.started.max(last.map_or(0, |last| last + 1));
        write(config, &id, &to_json(&draft))?;
    }
    write_raw(config, &raw)?;
    // A machine no draft took is discarded, with what was kept of its trust.
    if let Some(machine) = &machine {
        copies::forget(config, machine);
    }
    Ok(())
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
