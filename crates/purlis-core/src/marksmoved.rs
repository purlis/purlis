// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A removal's mark started or ended** (#8803, R-033): a line that changes what the Repos
//! view reads of a workspace's open marks was written (`marked`, `released`, `removed`,
//! `deleted` or `set_aside`). Whoever holds the project is told the workspace's name, and
//! nothing more: it reads the marks itself, in order with every other read of them
//! ([`crate::sweep::sweeper::MarksReads`]), so the Removing row follows with no poll and the
//! model's event follows (R-301).
//!
//! **The telling is a signal, never work** (R-113): a `marked` line is written under the
//! workspace's claims lock, which is held over one small read and one append. So the writer's
//! thread scans no mark and takes no lock to tell: its records took who is told when they were
//! built, before the claims lock ([`crate::sweep::intent::StateRecords::with_plane`]), and the
//! one told only hands the name on (the project's sweeper sends it down a channel).
//!
//! In-process only, keyed by the project's root as its holder resolved it, as
//! [`crate::foldermoved`] is: only records that know their project's root tell, which every
//! removal path's records do ([`crate::prune::records_for`]). A `purlis` run in another
//! process tells no one here; the sweeper reads every workspace's marks as each run begins.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

/// Who is told a workspace's open marks moved: its name. It must only take note and return,
/// with no lock and no read: it may be called under the workspace's claims lock.
pub type Told = Arc<dyn Fn(&str) + Send + Sync>;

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

/// Who is told of the project at `root`, where anyone is: asked when records are built, never
/// while a mark is written.
pub(crate) fn told_of(root: &Path) -> Option<Told> {
    told().get(root).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_telling() -> Told {
        Arc::new(|_: &str| {})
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
