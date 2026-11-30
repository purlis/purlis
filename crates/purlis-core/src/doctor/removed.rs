// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `removed folders`: the lines of Removed purlis could not read (R-161, design §10). **Shown
//! only when there is one**: a project whose Removed reads whole has nothing to report.

use super::{Doctor, Row};

pub(super) fn rows(d: &Doctor) -> Vec<Row> {
    let _ = d;
    todo!()
}
