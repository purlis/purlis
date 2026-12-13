// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `forge budget`: each forge account's request budget and its use this hour (FI14, FW-4).
//!
//! One row per account charter has sent requests as, read from what the sending process kept
//! in the machine tier ([`crate::forge::budget::kept`]). **Shown only when there is one**: a
//! machine that has signed in to no forge has nothing to report.
//!
//! Beside them, `item cache`: the rows a forge listed for the item cache that are no item purlis
//! can key, and were left out of it (FW-7, #735). **Shown only when there are some.**

use super::{Doctor, Row};
use crate::forge::budget::{self, Clock, SystemClock};

const NAME: &str = "forge budget";

pub(super) fn budgets(d: &Doctor) -> Vec<Row> {
    let Some(config_root) = &d.budgets else {
        return Vec::new();
    };
    let now = SystemClock::new().now();
    budget::kept(config_root, now)
        .into_iter()
        .map(|usage| {
            let said = usage.said();
            if usage.spent() {
                Row::warn(
                    NAME,
                    said,
                    "purlis's hour for this account is spent, so background refreshes wait \
                     until it turns; what you ask for still goes through.",
                )
            } else if usage.below_floor(now) {
                Row::warn(
                    NAME,
                    said,
                    format!(
                        "Less than {}% of the forge's own limit is left, so purlis polls this \
                         account {} times less often until it resets.",
                        budget::FLOOR_PERCENT,
                        crate::forge::poll::BACK_OFF
                    ),
                )
            } else {
                Row::ok(NAME, said)
            }
        })
        .collect()
}

const ITEM_CACHE: &str = "item cache";

/// One `item cache` row per repo whose listing had rows purlis could not key. A cache it cannot
/// read (a chat's sandbox holds it, #9308) says nothing.
pub(super) fn item_cache(d: &Doctor) -> Vec<Row> {
    let Some(dir) = &d.item_cache else {
        return Vec::new();
    };
    let Ok(mut every) = crate::work::cache::ItemCache::at(dir).every_place() else {
        return Vec::new();
    };
    every.sort_by(|a, b| a.0.cmp(&b.0));
    every
        .into_iter()
        .filter(|(_, held)| held.skipped() > 0)
        .map(|(place, held)| {
            let rows = match held.skipped() {
                1 => "1 row".to_owned(),
                n => format!("{n} rows"),
            };
            Row::warn(
                ITEM_CACHE,
                format!(
                    "{}: {rows} the forge listed are no item purlis can key",
                    place.as_str()
                ),
                "The Work view leaves them out and shows the rest. Report it if they are issues \
                 you expected to see.",
            )
        })
        .collect()
}
