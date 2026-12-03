// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The explorer-head family at the engine's interface (N2.1 #8179, R-382, R-451's later part,
//! G-7): the narrowed head's role, `explorer-head`, and its two steps, in the manifest; each step
//! at least 3:1 against the role at rest in every shipped appearance; and a theme's step reaching
//! the head's buttons where the step is drawn.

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
    let (rest, hover, pressed) = defaults();
    for theme in shipped() {
        for (said, step) in [("hover", hover), ("pressed", pressed)] {
            let ratio = contrast(theme.value(step), theme.value(rest));
            assert!(
                ratio >= 3.0,
                "{} {}: explorer-head-{said} ({step}) is {ratio:.2}:1 against explorer-head ({rest})",
                theme.name,
                theme.id
            );
        }
    }
}

#[test]
fn a_theme_s_hover_step_reaches_the_head_s_buttons_under_the_pointer() {
    let loaded = load(&json!({
        "name": "Shaped",
        "extends": PURLIS,
        "parts": { "explorer-head.hover.fill": "text.secondary" },
    }));
    assert!(!loaded.refused, "{:?}", loaded.complaints);
    let sheet = parts::stylesheet(loaded.theme.first());
    let rule = "[data-scope=\"explorer-head\"][data-part=\"root\"] [data-scope=\"button\"]\
                [data-part=\"root\"]:is([data-hovered], [data-open]):not([data-disabled])) \
                { background-color: var(--text-secondary); }";
    assert!(sheet.contains(rule), "{sheet}");
}
