// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `[merge_lineage] reach = "any"` in force for one test (#10502).

use std::path::{Path, PathBuf};

use purlis_core::enforcement::{self, MergeLineageLifted};

/// This test's thread as the app's, with `[merge_lineage]` committed and accepted in the project at
/// `root` until [`Self::taken_out`]. All of it is undone when this is dropped.
///
/// **Only the key varies** between [`Self::taken_out`] and [`Self::put_back`]: the thread stays the
/// app's, with the gate lifted, and everything else of the project's file and of what the person
/// accepted is as it was. A test can seal no acceptance, so the key's alone is stood in for
/// ([`enforcement::merge_lineage_accepted_on_this_thread`]).
pub(crate) struct AnyStep {
    root: PathBuf,
    /// The project's settings without the key.
    without: String,
    lifted: Option<MergeLineageLifted>,
}

impl AnyStep {
    pub(crate) fn accepted(root: &Path) -> Self {
        let any_step = Self {
            root: root.to_owned(),
            without: std::fs::read_to_string(settings_of(root)).unwrap_or_default(),
            lifted: Some(enforcement::lift_merge_lineage_gate()),
        };
        enforcement::in_the_app_on_this_thread(Some(true));
        any_step.put_back();
        any_step
    }

    /// The project's file no longer says the key.
    pub(crate) fn taken_out(&self) {
        self.write("");
        enforcement::merge_lineage_accepted_on_this_thread(None);
        assert!(!enforcement::merge_lineage_in_force(&self.root));
    }

    /// The project's file says the key again, and the person accepted it.
    pub(crate) fn put_back(&self) {
        self.write("\n[merge_lineage]\nreach = \"any\"\n");
        enforcement::merge_lineage_accepted_on_this_thread(Some(&self.root));
        assert!(enforcement::merge_lineage_in_force(&self.root));
    }

    /// The gate as every build ships it, closed, with the key committed and accepted as it was.
    pub(crate) fn as_shipped(&mut self) {
        self.lifted = None;
        assert!(!enforcement::merge_lineage_in_force(&self.root));
    }

    fn write(&self, key: &str) {
        let text = format!("{}{key}", self.without);
        std::fs::write(settings_of(&self.root), text).expect("the settings");
    }
}

fn settings_of(root: &Path) -> PathBuf {
    root.join(purlis_core::plane::MANIFEST)
}

impl Drop for AnyStep {
    fn drop(&mut self) {
        enforcement::merge_lineage_accepted_on_this_thread(None);
        enforcement::in_the_app_on_this_thread(None);
        // A failure here shows as the key still being there, in the test that goes on.
        let _ = std::fs::write(settings_of(&self.root), &self.without);
    }
}
