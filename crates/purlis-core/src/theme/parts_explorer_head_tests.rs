// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The explorer-head family at the engine's interface (N2.1 #8179, R-382, R-451's later part,
//! G-7, D28.29): the narrowed head's role, `explorer-head`, and its two steps, in the manifest;
//! each step's edge at least 3:1 against the role at rest in every shipped appearance, over a
//! quiet fill; the stylesheet drawing each edge; and a theme's step reaching the head's buttons.

use serde_json::json;

use super::check::contrast;
use super::parts;
use super::*;

/// Every appearance purlis ships: Purlis's and Classic's.
fn shipped() -> Vec<&'static ResolvedTheme> {
    purlis().appearances.iter().chain(built_ins()).collect()
}

/// The family's defaults, as the manifest holds them: its role and its two steps.
fn defaults() -> (&'static str, &'static str, &'static str) {
    let family = parts::MANIFEST
        .iter()
        .find(|one| one.name == "explorer-head")
        .expect("the explorer head is in the manifest");
    let step = |part: &str| family.own_fill_of(part).expect("a step's fill");
    (family.rest_fill(), step("hover"), step("pressed"))
}

#[test]
fn the_explorer_head_is_in_the_manifest_with_its_role_and_its_two_steps() {
    let manifest = parts::manifest_json();
    let family = manifest["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["name"] == "explorer-head")
        .expect("the explorer head is in the manifest")
        .clone();
    assert_eq!(family["since"], parts::NEXT);
    let names: Vec<&str> = family["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["root", "hover", "pressed"]);
}

#[test]
fn the_head_role_has_hover_and_pressed_steps_at_3_to_1() {
    // D28.29: R-382's 3:1 is each step's edge against the role at rest, over a quiet fill.
    let (rest, hover, pressed) = defaults();
    for theme in shipped() {
        for (said, edge) in parts::EXPLORER_HEAD_EDGES {
            let ratio = contrast(theme.value(edge), theme.value(rest));
            assert!(
                ratio >= 3.0,
                "{} {}: explorer-head-{said}'s edge ({edge}) is {ratio:.2}:1 against \
                 explorer-head ({rest})",
                theme.name,
                theme.id
            );
        }
        // Quiet: a step's fill is no mark of its own on the role, its edge is.
        for (said, fill) in [("hover", hover), ("pressed", pressed)] {
            let ratio = contrast(theme.value(fill), theme.value(rest));
            assert!(
                ratio < 3.0,
                "{} {}: explorer-head-{said}'s fill ({fill}) is {ratio:.2}:1, a loud ground",
                theme.name,
                theme.id
            );
        }
    }
}

/// `explorer-head.css`, as the window draws it.
const SHEET: &str = include_str!("../../../../app/src/ui/explorer-head/explorer-head.css");

#[test]
fn the_head_s_stylesheet_draws_each_step_s_edge() {
    for (step, edge) in parts::EXPLORER_HEAD_EDGES {
        let state = if *step == "hover" { "[data-hovered]" } else { "[data-pressed]" };
        let rule = SHEET
            .split("\n\n")
            .find(|one| one.contains(state) && one.contains("background-color"))
            .unwrap_or_else(|| panic!("no rule draws the {step} step"));
        let drawn = format!("border-color: var(--{});", edge.replace('.', "-"));
        assert!(rule.contains(&drawn), "the {step} step: {rule}");
    }
}

#[test]
fn a_theme_s_hover_step_reaches_the_head_s_buttons_under_the_pointer() {
    let loaded = load(&json!({
        "name": "Shaped",
        "extends": PURLIS,
        "parts": { "explorer-head.hover.border-colour": "text.secondary" },
    }));
    assert!(!loaded.refused, "{:?}", loaded.complaints);
    let sheet = parts::stylesheet(loaded.theme.first());
    let rule = "[data-scope=\"explorer-head\"][data-part=\"root\"] [data-scope=\"button\"]\
                [data-part=\"root\"]:is([data-hovered], [data-open]):not([data-disabled])) \
                { border-color: var(--text-secondary); }";
    assert!(sheet.contains(rule), "{sheet}");
}
