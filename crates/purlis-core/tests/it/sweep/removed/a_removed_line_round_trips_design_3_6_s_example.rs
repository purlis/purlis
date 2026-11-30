// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Design §3.6's example line round-trips byte for byte** (R-158), read from the month file the
//! store wrote it to. The example gains `trigger_request`, which D26.10 added to every
//! `pr_merge_seen` line after the design was written; its elided id and sha are filled in.

use purlis_core::sweep::RemovedLine;

use super::{WS, month_file, store};

const EXAMPLE: &str = concat!(
    r#"{"v":1,"id":"01JDQ8Z2X5M3N4P6Q7R8S9T0VW","ts":"2026-11-29T09:12:03Z","#,
    r#""repo":"purlis","title":"Fix the merge queue retry","#,
    r#""branch_name":"fix-merge-queue-8015-ab12cd34","piece":"fix-merge-queue-8015-ab12cd34","base":"main","#,
    r#""last_commit":{"sha":"9f31e19d0c2b","subject":"Retry once","at":"2026-11-28T18:00:00Z"},"#,
    r#""checkout_bytes":1400000000,"#,
    r#""why":{"kind":"pr_merged","number":8015,"forge":"github"},"#,
    r#""trigger":"pr_merge_seen","trigger_request":8015,"branch":"deleted","bytes_freed":null}"#
);

#[test]
fn a_removed_line_round_trips_design_3_6_s_example() {
    purlis_core::unsteered!();
    let line: RemovedLine = serde_json::from_str(EXAMPLE).expect("the example reads");
    assert_eq!(serde_json::to_string(&line).unwrap(), EXAMPLE);
    let (_dir, removed) = store();
    removed.append(WS, &line).expect("appended");
    assert_eq!(
        std::fs::read_to_string(month_file(&removed, "2026-11")).unwrap(),
        format!("{EXAMPLE}\n"),
        "the file holds the line byte for byte, and its newline"
    );
}
