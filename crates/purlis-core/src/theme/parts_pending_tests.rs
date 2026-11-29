// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The pending family at the engine's interface (R-448): in the manifest with its root, its mark
//! and its words, of which a theme reaches the root's words' colour alone.

use serde_json::json;

use super::parts;
use super::*;

#[test]
fn the_pending_sentence_is_in_the_manifest_with_its_mark_and_its_words() {
    let manifest = parts::manifest_json();
    let family = manifest["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "pending")
        .expect("the pending sentence is in the manifest")
        .clone();
    assert_eq!(family["since"], parts::NEXT);
    let names: Vec<&str> = family["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["root", "mark", "words"]);
    assert_eq!(family["parts"][0]["properties"], json!(["text"]));
    assert_eq!(family["parts"][1]["properties"], json!([]));
    assert_eq!(family["parts"][2]["properties"], json!([]));
}

#[test]
fn a_theme_reaches_its_words_colour_and_nothing_else() {
    for key in [
        "pending.root.fill",
        "pending.root.border",
        "pending.mark.text",
        "pending.words.text",
    ] {
        let loaded = load(&json!({
            "name": "Shaped",
            "extends": PURLIS,
            "parts": { key: "accent.base" },
        }));
        assert!(
            loaded
                .complaints
                .iter()
                .any(|one| one.said.contains(&format!("parts.{key} is not a component part"))),
            "{key}: {:?}",
            loaded.complaints
        );
    }
}

#[test]
fn a_theme_that_sets_its_words_colour_reaches_the_root() {
    let loaded = load(&json!({
        "name": "Shaped",
        "extends": PURLIS,
        "parts": { "pending.root.text": "text.primary" },
    }));
    assert!(!loaded.refused, "{:?}", loaded.complaints);
    let sheet = parts::stylesheet(loaded.theme.first());
    assert!(
        sheet.contains("[data-scope=\"pending\"][data-part=\"root\"]")
            && sheet.contains("var(--text-primary)"),
        "{sheet}"
    );
}
