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
        Ok(unreadable) => {
            let mut rows = Vec::new();
            if unreadable.lines > 0 {
                rows.push(Row::warn(
                    NAME,
                    removed::said::could_not_read(unreadable.lines),
                    "purlis skips those lines, so the removals they record are not listed under \
                     Removed earlier.",
                ));
            }
            rows.extend(unreadable.files.iter().map(|file| {
                Row::warn(
                    NAME,
                    removed::said::file_could_not_be_read(&file.path, &file.why),
                    "None of the removals in this file are listed under Removed earlier. Check \
                     that the file is yours and that you can read it.",
                )
            }));
            rows
        }
        Err(why) => vec![Row::warn(
            NAME,
            format!("purlis could not read its record of removed folders: {why}"),
            "Check that the folder is yours, not a link, and that only you can open it.",
        )],
    }
}
