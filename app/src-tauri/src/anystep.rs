// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `[merge_lineage] reach = "any"` in force for one test (#10502).

use std::path::{Path, PathBuf};

use purlis_core::enforcement::{self, MergeLineageLifted, Resolved, Settings};

/// `[merge_lineage]` committed and accepted in the project at `root`, on this test's thread alone,
/// until it is dropped, which takes it out of the project's file again.
///
/// A test is not the app, which alone seals an acceptance, so this stands for the app's answer once
/// the person accepted: [`enforcement::in_force`] carries the key, and
/// [`enforcement::merge_lineage_in_force`], which counts it in the app alone, does not.
pub(crate) struct AnyStep {
    file: PathBuf,
    _lifted: MergeLineageLifted,
}

impl AnyStep {
    pub(crate) fn accepted(root: &Path) -> Self {
        let file = root.join(purlis_core::plane::MANIFEST);
        std::fs::write(&file, "[merge_lineage]\nreach = \"any\"\n").expect("the settings");
        let lifted = enforcement::lift_merge_lineage_gate();
        let none = purlis_core::sandbox::policy::Locks::none();
        let said = Resolved::of(&Settings::read(root), &none).with_pressed(true);
        enforcement::in_the_app_on_this_thread(Some(false));
        enforcement::answered_on_this_thread(Some(said));
        assert!(enforcement::in_force(root).merge_lineage());
        Self {
            file,
            _lifted: lifted,
        }
    }
}

impl Drop for AnyStep {
    fn drop(&mut self) {
        enforcement::answered_on_this_thread(None);
        enforcement::in_the_app_on_this_thread(None);
        // A failure here shows as the key still being there, in the test that goes on.
        let _ = std::fs::write(&self.file, "");
    }
}
