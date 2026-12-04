// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A removal's mark started or ended** (#8803, R-033): a `marked`, `released`, `removed`,
//! `deleted` or `set_aside` line was written. Whoever holds the project is told the workspace's
//! open marks as the intent record now reads them (F1.2's `view_marks`), so the Repos view's
//! Removing row follows with no poll: the app hands them to its sweeper as a `Heard`, and the
//! model's event follows (R-301).
//!
//! In-process only, keyed by the project's root as its holder resolved it, as
//! [`crate::foldermoved`] is: only records that know their project's root tell
//! ([`crate::sweep::intent::StateRecords::with_plane`]), which every removal path's records
//! do ([`crate::prune::records_for`]). A `purlis` run in another process tells no one here;
//! the sweeper reads its marks with the workspace's next listing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::reposmodel::Marked;
use crate::sweep::Folder;

/// Who is told a workspace's open marks moved: its name, and its open marks, by folder.
pub type Told = Arc<dyn Fn(&str, &[(Folder, Marked)]) + Send + Sync>;

static TOLD: LazyLock<Mutex<HashMap<PathBuf, Told>>> = LazyLock::new(Mutex::default);

fn told() -> MutexGuard<'static, HashMap<PathBuf, Told>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// **`told` is told of each workspace of the project at `root` whose marks move, until this is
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

/// Tells `told_of` of each workspace of the project at `root` whose marks move, until the
/// answer is dropped. A later telling for the same root takes its place.
pub fn tell_when_marks_move(root: &Path, told_of: Told) -> Telling {
    told().insert(root.to_path_buf(), Arc::clone(&told_of));
    Telling {
        root: root.to_path_buf(),
        told: told_of,
    }
}

/// Who is told of the project at `root`, where anyone is: the caller reads the marks only then.
pub(crate) fn told_of(root: &Path) -> Option<Told> {
    told().get(root).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_telling() -> Told {
        Arc::new(|_: &str, _: &[(Folder, Marked)]| {})
    }

    #[test]
    fn a_holder_is_told_until_it_lets_go_and_an_earlier_one_letting_go_leaves_a_later_ones() {
        let dir = tempfile::tempdir().expect("a folder");
        let root = dir.path().join("plane");
        let first = tell_when_marks_move(&root, a_telling());
        assert!(told_of(&root).is_some(), "held");
        assert!(
            told_of(&dir.path().join("another")).is_none(),
            "its root alone"
        );

        let later = a_telling();
        let later_telling = tell_when_marks_move(&root, Arc::clone(&later));
        drop(first);
        assert!(
            told_of(&root).is_some_and(|now| Arc::ptr_eq(&now, &later)),
            "the later holder's telling stays"
        );
        drop(later_telling);
        assert!(told_of(&root).is_none(), "let go of");
    }
}
