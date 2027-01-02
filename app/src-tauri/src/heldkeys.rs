// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A key a save held back, told once by the system** (ADR 0141, #10580): at once, and only
//! while no window of purlis has the keyboard. A guess is never told this way.
//!
//! Looked for each time a project says its save standing moved, from the standing purlis keeps
//! ([`planegit::kept_standing`]), so it never holds a busy project up. A key is told once for
//! as long as it is held; settled and held again, it is told again.
//! One found while the person looks at purlis counts as told, since the title bar turned red in
//! front of them. While it is Quiet nothing is sent and nothing counts as told, so the next move
//! of the standing after it tells what is still held.
//!
//! What was told is kept in the clone's own state ([`STORE`]), so a restart tells nothing twice:
//! each key's file and kind, and never its value or anything made from it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use purlis_core::planegit;
use purlis_core::secretshape::Certainty;

use crate::planes::{PlaneId, Planes};

/// A file, the kind of a key in it, and which one of that kind it is: never by its line, so a key
/// that only moved in its file is not told again.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
struct Key {
    path: String,
    kind: String,
    nth: usize,
}

/// The file in the project's state folder that keeps what was told.
const STORE: &str = "keys-told.json";

fn store(root: &Path) -> PathBuf {
    purlis_core::plane::state_dir(root).join(STORE)
}

/// What was told here before purlis last started. One that cannot be read tells once more.
fn kept(root: &Path) -> HashSet<Key> {
    std::fs::read_to_string(store(root))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Keeps `told` for the next start. Best effort: without it a key is told once more.
fn keep(root: &Path, told: &HashSet<Key>) {
    use purlis_core::rewrite::{Mode, replace};
    let file = store(root);
    let mut all: Vec<&Key> = told.iter().collect();
    all.sort();
    if let (Some(dir), Ok(text)) = (file.parent(), serde_json::to_string(&all))
        && purlis_core::plane::private_dir(root, dir).is_ok()
        && let Err(why) = replace(dir, &file, text.as_bytes(), Mode::Private)
    {
        tracing::warn!("purlis could not keep which held keys were told: {why}");
    }
}

/// What was told of each project and is still held.
static TOLD: Mutex<Option<HashMap<PlaneId, HashSet<Key>>>> = Mutex::new(None);

/// The keys `held` holds, each with the sentence that says it.
fn keys_in(held: &[planegit::HeldFile]) -> Vec<(Key, String)> {
    let mut count: HashMap<(&str, &str), usize> = HashMap::new();
    held.iter()
        .flat_map(|file| {
            file.found
                .iter()
                .filter(|one| one.certainty == Certainty::Definite)
                .map(move |one| (file, one))
        })
        .map(|(file, one)| {
            let nth = count.entry((file.path.as_str(), one.kind)).or_default();
            *nth += 1;
            let key = Key {
                path: file.path.clone(),
                kind: one.kind.to_owned(),
                nth: *nth,
            };
            (key, format!("{}.", crate::alerts::holds(&file.path, one)))
        })
        .collect()
}

/// The sentence to send for `held`, if a key in it was not `told` yet; what is no longer held is
/// forgotten either way.
fn news(told: &mut HashSet<Key>, held: &[planegit::HeldFile], stuck: bool) -> Option<String> {
    let keys = keys_in(held);
    told.retain(|one| keys.iter().any(|(key, _)| key == one));
    let new: Vec<&String> = keys
        .iter()
        .filter(|(key, _)| !told.contains(key))
        .map(|(_, said)| said)
        .collect();
    let first = new.first()?;
    let more = match new.len() - 1 {
        0 => String::new(),
        1 => " 1 more key was found.".to_owned(),
        n => format!(" {n} more keys were found."),
    };
    // While no save reaches the team, the rest is not saved either, so it is not said.
    let rest = if stuck {
        ""
    } else {
        " The rest of the project saves without it."
    };
    Some(format!("{first}{more}{rest}"))
}

/// The project's save standing may have moved: a key newly held back is told, where it should be.
pub(crate) fn look(app: &tauri::AppHandle, plane: &PlaneId) {
    use tauri::Manager as _;
    let Some(root) = app
        .try_state::<Planes>()
        .and_then(|planes| planes.held(plane).ok())
        .map(|held| held.root().to_path_buf())
    else {
        return;
    };
    let (app, plane) = (app.clone(), plane.clone());
    let look = move || {
        let standing = planegit::kept_standing(&root);
        let (held, stuck) = (standing.held, standing.blocked.is_some());
        let mut all = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        let told = all
            .get_or_insert_default()
            .entry(plane.clone())
            .or_insert_with(|| kept(&root));
        let before = told.clone();
        if let Some(said) = news(told, &held, stuck)
            && crate::asknotify::key_held_back(&app, &plane, said)
        {
            told.extend(keys_in(&held).into_iter().map(|(key, _)| key));
        }
        if *told != before {
            keep(&root, told);
        }
        Ok(())
    };
    drop(tauri::async_runtime::spawn(
        crate::off_the_window_background("a_key_held_back", "looking for a key held back", look),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(path: &str, kind: &'static str, certainty: Certainty) -> planegit::HeldFile {
        planegit::HeldFile {
            path: path.to_owned(),
            reason: planegit::HeldFor::Value,
            found: vec![planegit::Finding {
                line: Some(3),
                kind,
                certainty,
                shown: None,
                mark: "a-mark".to_owned(),
                random: false,
            }],
            was: None,
        }
    }

    #[test]
    fn a_key_is_told_once_for_as_long_as_it_is_held_and_a_guess_never() {
        let mut told = HashSet::new();
        let guess = held("notes.md", "credential assignment", Certainty::Guess);
        assert_eq!(news(&mut told, std::slice::from_ref(&guess), false), None);

        let key = held("deploy.env", "AWS access key", Certainty::Definite);
        assert_eq!(
            news(&mut told, &[guess, key.clone()], false).as_deref(),
            Some(
                "deploy.env, line 3, holds an AWS access key. The rest of the project saves \
                 without it."
            )
        );
        told.extend(
            keys_in(std::slice::from_ref(&key))
                .into_iter()
                .map(|(key, _)| key),
        );
        assert_eq!(news(&mut told, std::slice::from_ref(&key), false), None);

        // Another of the same kind in the same file is news, once.
        let mut both = key.clone();
        let mut second = both.found[0].clone();
        second.line = Some(9);
        both.found.push(second);
        assert_eq!(
            news(&mut told, std::slice::from_ref(&both), true).as_deref(),
            Some("deploy.env, line 9, holds an AWS access key.")
        );

        assert_eq!(news(&mut told, &[], false), None);
        assert_eq!(
            news(&mut told, &[key], true).as_deref(),
            Some("deploy.env, line 3, holds an AWS access key."),
            "held again, told again"
        );
    }

    #[test]
    fn a_key_told_before_a_restart_is_not_told_again_and_only_its_file_and_kind_are_kept() {
        let dir = tempfile::tempdir().expect("a directory");
        let root = dir.path();
        let key = held("deploy.env", "AWS access key", Certainty::Definite);
        assert!(kept(root).is_empty());
        let told: HashSet<Key> = keys_in(std::slice::from_ref(&key))
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        keep(root, &told);

        let mut again = kept(root);
        assert_eq!(again, told);
        assert_eq!(news(&mut again, std::slice::from_ref(&key), false), None);
        assert_eq!(
            std::fs::read_to_string(store(root)).expect("the store"),
            r#"[{"path":"deploy.env","kind":"AWS access key","nth":1}]"#
        );

        // Cleared, and held again after another restart: told again.
        assert_eq!(news(&mut again, &[], false), None);
        keep(root, &again);
        assert!(news(&mut kept(root), &[key], false).is_some());
    }
}
