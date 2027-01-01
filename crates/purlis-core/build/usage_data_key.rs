// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **Whether a build may be given the key Usage data is sent with** (#10712). `build.rs` asks, and
// `tests/it/a_build_given_the_usage_data_key_needs_a_finished_notice.rs` holds the answers. Plain
// comments, since `build.rs` includes this text as a module of its own.

/// What marks a gap in the privacy notice, and in the address to write to.
const GAP: &str = "to be completed";

/// The line of `app/src/settings/UsageDataRows.tsx` that names the address to write to.
const ADDRESS: &str = "const DELETION_ADDRESS =";

/// **Why a build given `key` is not made**, or none where it is. A build with no key always is: it
/// asks nobody and sends nothing. `notice` is `PRIVACY.md`, and `rows` the file that names the
/// address a person writes to.
///
/// The key itself is never in what this answers: a build's log is public.
pub fn refused(key: &str, notice: &str, rows: &str) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    // Its words with one space between them: the notice's lines are wrapped, and a gap may be too.
    let is_a_gap = |text: &str| {
        let words: Vec<&str> = text.split_whitespace().collect();
        words.join(" ").to_lowercase().contains(GAP)
    };
    let address = rows
        .split_once(ADDRESS)
        .and_then(|(_, after)| after.split_once(';'))
        .map(|(address, _)| address);
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let why = if !key
        .strip_prefix("phc_")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(plain))
    {
        "it is not a PostHog project token, which starts with phc_. Any other key can read what was \
         sent, and must never be in a build"
    } else if is_a_gap(notice) {
        "PRIVACY.md still says \"To be completed\", and a person would say yes to an unfinished \
         notice"
    } else if address.is_none() {
        "app/src/settings/UsageDataRows.tsx names no DELETION_ADDRESS, so nothing says where a \
         person writes to have what was sent deleted"
    } else if address.is_some_and(is_a_gap) {
        "DELETION_ADDRESS in app/src/settings/UsageDataRows.tsx is still the placeholder, so a \
         person could not have what was sent deleted"
    } else {
        return None;
    };
    Some(format!(
        "PURLIS_USAGE_DATA_KEY is set, and this build is not made with it: {why}. Without the key \
         the build is made, and sends no Usage data (#10716, #10717)."
    ))
}
