// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `removed folders`: the lines of Removed purlis could not read (R-161, design §10). **Shown
//! only when there is one**: a project whose Removed reads whole, or that has none, has nothing
//! to report.

use super::{Doctor, Row};
use crate::sweep::removed::{self, Removed};

const NAME: &str = "removed folders";

pub(super) fn rows(d: &Doctor) -> Vec<Row> {
    let Some(state) = removed::state(&d.root) else {
        return Vec::new();
    };
    match Removed::at(&state).unreadable() {
        Ok(0) => Vec::new(),
        Ok(lines) => vec![Row::warn(
            NAME,
            removed::said::could_not_read(lines),
            "purlis skips those lines, so the removals they record are not listed under Removed \
             earlier.",
        )],
        Err(why) => vec![Row::warn(
            NAME,
            format!("purlis could not read its record of removed folders: {why}"),
            "Check that the folder is yours and not a link.",
        )],
    }
}
