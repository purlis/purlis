// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch folder of a project moved** (V2.5, D28.15): a cut made one, or a chat took its
//! claim on one. Whoever holds the project is told which folder, so it can read that folder
//! again: the app hands the project's sweeper a refresh of it, and the Repos view's model
//! follows (R-301, R-046).
//!
//! In-process only, keyed by the project's root as its holder resolved it. A `purlis` run in
//! another process tells no one here; the app's own cuts and the claims its broker takes are
//! what reach it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::sweep::Folder;

/// Who is told a folder of a project moved.
pub type Told = Arc<dyn Fn(&Folder) + Send + Sync>;

static TOLD: LazyLock<Mutex<HashMap<PathBuf, Told>>> = LazyLock::new(Mutex::default);

fn told() -> MutexGuard<'static, HashMap<PathBuf, Told>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **`told` is told of each folder of the project at `root` that moves, until this is
/// dropped.** Dropping it lets go of its own telling only: one a later holder of the same
/// project put in its place stays.
#[must_use = "the telling ends when this is dropped"]
pub struct Telling {
    root: PathBuf,
    told: Told,
}

impl Drop for Telling {
    fn drop(&mut self) {
        let mut held = told();
        if held
            .get(&self.root)
            .is_some_and(|now| Arc::ptr_eq(now, &self.told))
        {
            held.remove(&self.root);
        }
    }
}

/// Tells `told` of each folder of the project at `root` that moves, until the answer is
/// dropped. A later telling for the same root takes its place.
pub fn tell_when_a_folder_moves(root: &Path, told_of: Told) -> Telling {
    told().insert(root.to_path_buf(), Arc::clone(&told_of));
    Telling {
        root: root.to_path_buf(),
        told: told_of,
    }
}

/// `folder` of the project at `root` moved: whoever is told is, outside the registry's lock.
pub fn moved(root: &Path, folder: &Folder) {
    let to = told().get(root).cloned();
    if let Some(to) = to {
        to(folder);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    fn a_folder() -> Folder {
        Folder {
            ws: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "one".to_owned(),
        }
    }

    fn counting() -> (Arc<AtomicUsize>, Told) {
        let count = Arc::new(AtomicUsize::new(0));
        let to = Arc::clone(&count);
        (
            count,
            Arc::new(move |_: &Folder| {
                to.fetch_add(1, Ordering::SeqCst);
            }),
        )
    }

    #[test]
    fn a_moved_folder_is_told_to_its_projects_holder_alone_until_it_lets_go() {
        let dir = tempfile::tempdir().expect("a folder");
        let (ours, theirs) = (dir.path().join("ours"), dir.path().join("theirs"));
        let (our_count, our_told) = counting();
        let (their_count, their_told) = counting();
        let ours_telling = tell_when_a_folder_moves(&ours, our_told);
        let _theirs_telling = tell_when_a_folder_moves(&theirs, their_told);

        moved(&ours, &a_folder());
        assert_eq!(
            (
                our_count.load(Ordering::SeqCst),
                their_count.load(Ordering::SeqCst)
            ),
            (1, 0)
        );
        drop(ours_telling);
        moved(&ours, &a_folder());
        assert_eq!(our_count.load(Ordering::SeqCst), 1, "let go of");
    }

    #[test]
    fn an_earlier_holder_letting_go_leaves_a_later_ones_telling() {
        let dir = tempfile::tempdir().expect("a folder");
        let root = dir.path().join("plane");
        let (_, first_told) = counting();
        let (later_count, later_told) = counting();
        let first = tell_when_a_folder_moves(&root, first_told);
        let _later = tell_when_a_folder_moves(&root, later_told);
        drop(first);
        moved(&root, &a_folder());
        assert_eq!(later_count.load(Ordering::SeqCst), 1);
    }
}
