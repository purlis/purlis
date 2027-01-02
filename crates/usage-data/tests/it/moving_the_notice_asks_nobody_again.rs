// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Moving the privacy notice to a website later asks nobody again** (#10716, spec #10702). A yes
//! is to a company, a recipient and a version of what the notice says. Where the notice is
//! published is none of the three, and no word of the notice says it, so moving it changes neither
//! the terms nor the text.

use std::collections::BTreeSet;
use std::path::Path;

use purlis_usage_data::{FILE, Terms, posthog};
use serde_json::Value;

use crate::support::{Rig, at};

/// The public address the App Store is given today.
const ADDRESS: &str = "https://github.com/purlis/purlis/blob/main/PRIVACY.md";

fn repo(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    std::fs::read_to_string(path).expect("a file of the repository")
}

#[test]
fn a_yes_keeps_no_address_of_the_notice() {
    // A part added to what a yes is a yes to stops this compiling.
    let Terms {
        company: _,
        recipient: _,
        notice: _,
    } = posthog::TERMS;

    let rig = Rig::new();
    let device = rig.device();
    device
        .say_yes(&[], at("2026-12-27T10:00:00Z"))
        .expect("it is kept");

    let kept = std::fs::read_to_string(rig.dir().join(FILE)).expect("what is kept");
    let kept: Value = serde_json::from_str(&kept).expect("json");
    let agreed: BTreeSet<&str> = kept["answer"]["terms"]
        .as_object()
        .expect("the terms agreed to")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(agreed, BTreeSet::from(["company", "notice", "recipient"]));
}

#[test]
fn the_notice_says_no_address_of_its_own() {
    let notice = repo("PRIVACY.md");
    for address in ["http://", "https://", "github.com"] {
        assert!(!notice.contains(address), "the notice names {address}");
    }
}

#[test]
fn the_app_store_is_given_the_notice_s_public_address() {
    assert!(repo("docs/phone-app-store.md").contains(ADDRESS));
}
