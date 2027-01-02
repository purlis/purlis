// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The signing keys this machine made in clusters** (#4495), each by its public half and the
//! cluster it was made in: `<config>/cluster-keys-made.json`, `{"version": 1, "keys": [{"context",
//! "cluster", "key", "replaced"?}]}`, oldest first. What lets a pool of such a cluster pin its
//! operator's key without a paste ([`super::made_here`]), in this setup and in every later one.
//!
//! - **A key counts while it is the newest one made here for its cluster and no other has been
//!   pinned** ([`counting`], [`another_key`]). One that no longer counts is pinned only with a
//!   paste, as any other key.
//! - **A draft an older purlis kept its key on is asked only where the list has none for the
//!   cluster**: with one there, the newest decides alone, and drafts whose keys differ count as none.
//! - **A key is kept before it is made**, and where it can't be, none is made: one the cluster
//!   took without saying so is known all the same, and one it didn't take confirms nothing.
//! - **No row is ever taken out or made to count again**: a new key in a cluster stands beside the
//!   one before it, and a list that can't be read is left as it is, and confirms nothing.
//! - **Only public halves**: the keys themselves went to their clusters alone.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{MadeKey, drafts};
use crate::clusterpool::PoolPin;
use crate::runners::{self, Refused};

/// The file, in the machine store's folder. Denied to chats, reading and writing.
pub(crate) const FILE: &str = "cluster-keys-made.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Held {
    version: u32,
    keys: Vec<MadeKey>,
}

/// What to do about a list that can't be read: without it no key is made.
const WAY_ON: &str = "Move the file away to go on. A pool whose key was made here before then asks \
                      you to paste that key.";

/// **The keys made here**, oldest first: none where none was; refused where the list can't be read
/// safely or isn't as purlis writes it.
pub fn read(config: &Path) -> Result<Vec<MadeKey>, Refused> {
    let path = crate::machine::dir(config).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => {
            return Err(Refused::Other(format!(
                "the signing keys made on this machine could not be read safely ({}): {why}. {WAY_ON}",
                path.display()
            )));
        }
    };
    serde_json::from_str::<Held>(&text)
        .ok()
        .filter(|held| held.version == 1)
        .map(|held| held.keys)
        .ok_or_else(|| {
            Refused::Other(format!(
                "{} is not as purlis writes it, so purlis leaves it as it is and keeps no more \
                 keys in it. {WAY_ON}",
                path.display()
            ))
        })
}

/// **Keeps `key`**, which is about to be made, beside those before it. Refused, with nothing
/// written, where it names no cluster or the list can't be read.
pub(crate) fn keep(config: &Path, key: MadeKey) -> Result<(), Refused> {
    if key.cluster.is_empty() {
        return Err(Refused::Other(
            "purlis couldn't tell which cluster the signing key is for".to_owned(),
        ));
    }
    let _locked = runners::lock(config);
    let mut keys = read(config)?;
    if keys.contains(&key) {
        return Ok(());
    }
    keys.push(key);
    write(config, keys)
}

/// **The key made here that may be pinned in `cluster` without a paste**, where one may: the newest
/// of the list made for it, unless another was pinned since. Only where the list has none for it,
/// the one `on_drafts`, where purlises before the list kept each setup's: two that differ don't say
/// which is newer, so neither counts.
pub(super) fn counting(
    config: &Path,
    cluster: &str,
    on_drafts: impl IntoIterator<Item = MadeKey>,
) -> Option<MadeKey> {
    let is_of_it = |made: &MadeKey| made.cluster == cluster;
    let newest = read(config).ok()?.into_iter().rfind(is_of_it);
    let made = newest.or_else(|| {
        let mut kept = on_drafts.into_iter().filter(is_of_it);
        let first = kept.next()?;
        kept.all(|other| other == first).then_some(first)
    })?;
    (!made.replaced).then_some(made)
}

/// **Another key than one made here is now that of a cluster**, `now`: this machine pins it, or a
/// pool that pinned another names it. No other key made here for that cluster counts from then on,
/// in the list or on a draft an older purlis kept it on. What can't be read confirms nothing, and is
/// left as it is. Where that is a draft, or one can't be marked, it may hold an older key: a cluster
/// the list has no key for then gets a row, `now` and replaced, which decides for it from then on.
/// With a key of it there, the newest decides already.
pub(crate) fn another_key(
    config: &Path,
    now: &PoolPin,
    _locked: &runners::Locked,
) -> Result<(), Refused> {
    let named = now.key.spelled();
    let is_another =
        |made: &MadeKey| made.cluster == now.cluster && made.key != named && !made.replaced;
    let found = drafts::all_under_the_pools_lock(config);
    let mut is_unmarked = !found.not_read.is_empty();
    for draft in &found.drafts {
        if !draft.made.as_ref().is_some_and(is_another) {
            continue;
        }
        let marked = drafts::change(config, draft, |draft| {
            if let Some(made) = draft.made.as_mut() {
                made.replaced = true;
            }
            Ok(())
        });
        if let Err(why) = marked {
            tracing::warn!("purlis: {why}");
            is_unmarked = true;
        }
    }
    for file in &found.not_read {
        tracing::warn!("purlis: {}", file.why);
    }
    match read(config) {
        Ok(mut keys) => {
            let before = keys.clone();
            for made in keys.iter_mut().filter(|made| is_another(made)) {
                made.replaced = true;
            }
            if is_unmarked && !keys.iter().any(|made| made.cluster == now.cluster) {
                keys.push(MadeKey {
                    context: String::new(),
                    cluster: now.cluster.clone(),
                    key: named,
                    replaced: true,
                });
            }
            if keys != before {
                write(config, keys)?;
            }
        }
        Err(why) => tracing::warn!("purlis: {why}"),
    }
    Ok(())
}

/// Writes the list whole, under the lock its caller holds.
fn write(config: &Path, keys: Vec<MadeKey>) -> Result<(), Refused> {
    let not_written = |why: String| {
        Refused::Other(format!(
            "the list of signing keys made on this machine could not be written: {why}"
        ))
    };
    let text = serde_json::to_string_pretty(&Held { version: 1, keys })
        .map_err(|why| not_written(why.to_string()))?;
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|folder| folder.replace_file(FILE, format!("{text}\n").as_bytes()))
        .map_err(|why| not_written(why.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_key(cluster: &str, byte: u8) -> MadeKey {
        MadeKey {
            context: "team".to_owned(),
            cluster: cluster.to_owned(),
            key: crate::clusterpool::OperatorKey::of_public([byte; 32]).spelled(),
            replaced: false,
        }
    }

    #[test]
    fn every_key_made_is_kept_beside_those_before_it() {
        let config = tempfile::tempdir().unwrap();
        assert_eq!(read(config.path()).unwrap(), []);
        let keys = [a_key("one", 1), a_key("one", 2), a_key("other", 3)];
        for key in &keys {
            keep(config.path(), key.clone()).unwrap();
        }
        keep(config.path(), keys[0].clone()).unwrap();
        assert_eq!(read(config.path()).unwrap(), keys);
    }

    #[test]
    fn a_key_of_no_known_cluster_is_not_kept() {
        let config = tempfile::tempdir().unwrap();
        keep(config.path(), a_key("", 1)).unwrap_err();
        assert_eq!(read(config.path()).unwrap(), []);
    }

    #[test]
    fn a_list_that_cant_be_read_is_left_as_it_is_and_no_key_is_kept() {
        let config = tempfile::tempdir().unwrap();
        keep(config.path(), a_key("one", 1)).unwrap();
        let path = crate::machine::dir(config.path()).join(FILE);
        for text in [
            "{",
            r#"{"version": 2, "keys": []}"#,
            r#"{"version": 1, "keys": [], "more": 1}"#,
        ] {
            purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
                .and_then(|folder| folder.replace_file(FILE, text.as_bytes()))
                .unwrap();
            let why = keep(config.path(), a_key("one", 2)).unwrap_err();
            assert!(why.to_string().contains("leaves it as it is"), "{why}");
            assert!(why.to_string().contains("Move the file away"), "{why}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }
}
