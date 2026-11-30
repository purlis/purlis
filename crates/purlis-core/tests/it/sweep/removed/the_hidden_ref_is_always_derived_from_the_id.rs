// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The hidden ref is always derived from the id** (R-158): for any line, whatever a forged field
//! holds (a ref name in the branch, the piece or an extra `hidden_ref` field), the ref Restore and
//! expiry use is `refs/purlis/removed/<id>`.

use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use purlis_core::sweep::removed::hidden_ref;

use super::{WS, keep_for, line_at, month_file, store, time};

#[test]
fn the_hidden_ref_is_always_derived_from_the_id() {
    purlis_core::unsteered!();
    let mut runner = TestRunner::new(Config::with_cases(32));
    runner
        .run(
            &(any::<u64>(), "refs/[a-z/]{0,20}|[^\\u{0}]{0,30}"),
            |(random, forged)| {
                let (_dir, removed) = store();
                let mut line = line_at("2026-11-29T09:12:03Z", u128::from(random));
                line.branch_name = forged.clone();
                line.piece = forged.clone();
                removed.append(WS, &line).unwrap();
                // One more line, written by hand, that names a ref of its own.
                let mut with_a_ref =
                    serde_json::to_value(line_at("2026-11-29T09:12:04Z", 1)).unwrap();
                with_a_ref["hidden_ref"] = forged.clone().into();
                let file = month_file(&removed, "2026-11");
                let text = std::fs::read_to_string(&file).unwrap();
                std::fs::write(&file, format!("{text}{with_a_ref}\n")).unwrap();
                let read = removed
                    .read(WS, time("2026-11-30T00:00:00Z"), keep_for())
                    .unwrap();
                prop_assert_eq!(read.entries.len(), 2);
                for entry in &read.entries {
                    prop_assert_eq!(
                        entry.hidden_ref(),
                        format!("refs/purlis/removed/{}", entry.id)
                    );
                    prop_assert_eq!(entry.hidden_ref(), hidden_ref(entry.id));
                }
                Ok(())
            },
        )
        .unwrap();
}
