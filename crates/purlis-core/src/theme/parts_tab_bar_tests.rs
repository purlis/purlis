// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The tab bar at the engine's interface (#10099): in the manifest with its parts, a theme's
//! keys reaching the chosen place, no size in a state, the defaults held to `tab-bar.css`, and both
//! built-ins drawing the family default.

use serde_json::{Value, json};

use super::parts;
use super::*;

fn over(base: &str, parts: Value) -> Value {
    json!({ "name": "Shaped", "extends": base, "parts": parts })
}

fn said(resolved: &Resolved) -> Vec<String> {
    resolved
        .complaints
        .iter()
        .map(|one| one.said.clone())
        .collect()
}

const TAB: &str = "[data-scope=\"tab-bar\"][data-part=\"tab\"]";

#[test]
fn the_tab_bar_comes_in_the_next_release_s_manifest() {
    let family = parts::manifest_json()["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "tab-bar")
        .expect("the tab bar is in the manifest")
        .clone();
    assert_eq!(family["since"], parts::NEXT);
    let parts: Vec<&str> = family["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(parts, ["tab", "icon", "label", "count", "bar"]);
    assert_eq!(family["states"], json!(["pressed", "selected", "focused"]));
}

#[test]
fn a_theme_reaches_the_place_you_are_in() {
    let loaded = load(&over(
        PURLIS,
        json!({ "tab-bar.tab.selected.text": "text.primary" }),
    ));
    assert!(!loaded.refused, "{:?}", said(&loaded));
    let sheet = parts::stylesheet(loaded.theme.first());
    assert!(
        sheet.contains(&format!(
            ":where({TAB}[data-selected]) {{ color: var(--text-primary); }}"
        )),
        "{sheet}"
    );
}

#[test]
fn a_size_in_a_state_is_refused_so_no_tab_moves() {
    let loaded = load(&over(
        PURLIS,
        json!({ "tab-bar.label.selected.font-weight": 600 }),
    ));
    assert!(
        said(&loaded)
            .iter()
            .any(|one| one.contains(parts::NO_SIZE_IN_A_STATE)),
        "{:?}",
        said(&loaded)
    );
}

/// The token a rule `selector` opens in `css` gives `property`.
fn token(css: &str, selector: &str, property: &str) -> String {
    let at = css
        .rfind(&format!("\n{selector} {{"))
        .unwrap_or_else(|| panic!("no rule {selector}"));
    let body = &css[at..];
    let body = &body[..body.find('}').unwrap()];
    let value = body
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(&format!("{property}: ")))
        .unwrap_or_else(|| panic!("{selector} sets no {property}"))
        .trim_end_matches(';');
    let name = value
        .strip_prefix("var(--")
        .and_then(|it| it.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{value} names no token"));
    vocabulary::TOKENS
        .iter()
        .find(|token| token.replace('.', "-") == name)
        .unwrap_or_else(|| panic!("--{name} is not a token"))
        .to_string()
}

#[test]
fn a_tab_s_defaults_are_what_tab_bar_css_draws() {
    let css = include_str!("../../../../app/src/ui/tab-bar/tab-bar.css");
    let look = |states: &[parts::State]| parts::look_of("tab-bar", "", states);
    assert_eq!(look(&[])[1], token(css, TAB, "color"));
    assert_eq!(
        look(&[parts::State::Selected])[1],
        token(css, &format!("{TAB}[data-selected]"), "color")
    );
    assert_eq!(
        look(&[parts::State::Selected])[0],
        token(css, &format!("{TAB}[data-selected]"), "background-color")
    );
    assert_eq!(
        look(&[parts::State::Pressed])[0],
        token(css, &format!("{TAB}[data-pressed]"), "background-color")
    );
    let count = "[data-scope=\"tab-bar\"][data-part=\"count\"]";
    assert_eq!(token(css, count, "background-color"), "needs-you.count");
    assert_eq!(token(css, count, "color"), "needs-you.count-text");
}

#[test]
fn both_built_ins_draw_the_family_default_cleanly() {
    for theme in [purlis(), classic()] {
        assert!(
            !theme
                .first()
                .parts
                .keys()
                .any(|key| key.family == "tab-bar"),
            "a built-in draws the tab bar's default"
        );
        for appearance in &theme.appearances {
            assert!(parts::fallen(appearance).is_empty(), "{}", appearance.id);
        }
    }
}
