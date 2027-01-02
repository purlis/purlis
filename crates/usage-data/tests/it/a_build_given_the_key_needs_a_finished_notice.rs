// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No build can send Usage data while the privacy notice is unfinished** (#10712): a build given
//! the key stops in `build.rs`, by the rule tested here, and one without it is made as ever. It is
//! this crate's build script, so the desktop app and the iPhone app stop on the same rule (#10713).

use std::path::Path;

use purlis_usage_data::posthog::PostHog;

#[path = "../../build/key.rs"]
mod key;

use key::refused;

/// Made up: no project has it.
const KEY: &str = "phc_MADE_UP_FOR_A_TEST";

const NOTICE: &str = "# Privacy notice\n\nWrite to privacy@example.com.\n";
const WORDS: &str = "const DELETION_ADDRESS = \"privacy@example.com\";\nconst OTHER = 1;\n";

fn repo(file: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    std::fs::read_to_string(at).expect("a file of the repository")
}

#[test]
fn a_build_with_the_key_and_a_finished_notice_is_made() {
    assert_eq!(refused(KEY, NOTICE, WORDS), None);
}

#[test]
fn a_gap_left_in_the_notice_stops_it() {
    for gap in [
        "To be completed: how long.",
        "to be completed",
        "How long is To be\ncompleted.",
        "- To\n  be completed",
    ] {
        let why = refused(KEY, &format!("{NOTICE}{gap}"), WORDS).expect("refused");
        assert!(why.contains("PRIVACY.md"), "{why}");
        assert!(!why.contains(KEY), "a build's log is public");
    }
}

#[test]
fn a_placeholder_for_the_address_or_none_at_all_stops_it() {
    for words in [
        "const DELETION_ADDRESS = \"To be completed: the address to write to\";",
        "const DELETION_ADDRESS =\n  \"To be completed: the address to write to\";",
        "const ADDRESS = \"privacy@example.com\";",
        "",
    ] {
        let why = refused(KEY, NOTICE, words).expect("refused");
        assert!(why.contains("DELETION_ADDRESS"), "{why}");
    }
}

#[test]
fn a_build_without_the_key_is_made_whatever_the_notice_says() {
    assert_eq!(refused("", "To be completed", ""), None);
}

/// What the build takes and what the recipient takes is one rule, so no build is made with a key it
/// would then ignore, and none with a key that can read.
#[test]
fn the_build_takes_the_keys_the_recipient_does_and_no_other() {
    for key in [
        KEY,
        "phc_",
        "phx_MADE_UP_FOR_A_TEST",
        "phs_MADE_UP_FOR_A_TEST",
        "phc_MADE UP",
        "phc_MADE_UP\n",
        "something else",
    ] {
        let made = refused(key, NOTICE, WORDS).is_none();
        assert_eq!(made, PostHog::with_key(key).is_some(), "{key:?}");
    }
}

/// The guard reads the real files by these words: were either renamed, a build with the key would
/// stop for the wrong reason, and this says so before one is made.
#[test]
fn the_repositorys_own_files_are_read_by_the_guard() {
    let notice = repo("PRIVACY.md");
    let words = repo("app/src/usageDataWords.ts");
    assert!(notice.contains("# Privacy notice"));
    assert!(words.contains("const DELETION_ADDRESS ="), "renamed");

    let gap = |text: &str| text.contains("To be completed");
    let address = words.split_once("const DELETION_ADDRESS =").unwrap().1;
    let address = address.split_once(';').unwrap().0;
    assert_eq!(
        refused(KEY, &notice, &words).is_some(),
        gap(&notice) || gap(address)
    );
}
