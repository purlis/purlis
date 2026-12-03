// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The explorer-head family** (N2.1 #8179, R-382, R-451's later part, G-7): the narrowed
//! Explorer's head, declared once here and once in its wrapper,
//! `app/src/ui/explorer-head/ExplorerHeadSurface.tsx`, whose stylesheet (`explorer-head.css`)
//! draws the defaults [`super::Look`] holds a copy of.
//!
//! **Its role and its two steps** (D28.29). The head's surface is the `explorer-head` role, the
//! root's fill: the list's selected ground, which the narrowed row wears, so the head reads as
//! that place. A button on it takes the `explorer-head-hover` step under the pointer and the
//! `explorer-head-pressed` step while it is pressed: the ghost's quiet fill, with the primary
//! words on it, and a 1px edge in a word role ([`EDGES`]) that is at least 3:1 against the role
//! at rest in every shipped theme, which is what makes the step seen. The ghost's own hover there
//! was about 1.0:1 (K7998 §1). A theme's step reaches the head's buttons in that state, which is
//! where it is drawn (`parts::targets`).

use super::{Family, Look, Part, Prop, State};

/// The head's role at rest: the narrowed row's ground.
const ROLE: &str = "list.selected";

/// A step's quiet fill: the ghost button's own hover, so a step is no louder than a ghost's.
const STEP_FILL: &str = "surface.hover";

/// **Each step's edge**, as `explorer-head.css` draws it on the button's 1px border: a word role
/// the engine already holds at 4.5:1 on the role (`check::PAIRS`), so each is at least 3:1 against
/// it as an edge (R-382, D28.29). The engine has no default edge for a part apart from its root's,
/// so the stylesheet draws it and this says what it draws, for the tests that hold it.
#[cfg(test)]
pub(super) const EDGES: &[(&str, &str)] = &[("hover", "text.muted"), ("pressed", "text.secondary")];

/// **The narrowed head** (R-382): one quiet surface down to a rule, and the steps its buttons take.
pub(super) const EXPLORER_HEAD: Family = Family {
    name: "explorer-head",
    description: "The narrowed Explorer's head: one quiet surface down to a rule, naming the \
                  place once, and the steps its buttons take under the pointer and pressed.",
    since: super::NEXT,
    parts: &[
        Part {
            name: "root",
            since: super::NEXT,
            description: "The head's surface, the explorer-head role: its fill, its words and the \
                          rule under it.",
            properties: &[Prop::Fill, Prop::Text, Prop::BorderColour],
        },
        Part {
            name: "hover",
            since: super::NEXT,
            description: "A button on the head under the pointer, the explorer-head-hover step: \
                          its quiet fill, its words and its edge.",
            properties: &[Prop::Fill, Prop::Text, Prop::BorderColour],
        },
        Part {
            name: "pressed",
            since: super::NEXT,
            description: "A button on the head while it is pressed, the explorer-head-pressed \
                          step: its quiet fill, its words and its edge.",
            properties: &[Prop::Fill, Prop::Text, Prop::BorderColour],
        },
    ],
    variants: &[],
    // The Explorer's side, where the narrowed head stands.
    grounds: &["surface.deep"],
    keeps_size: &[],
    sized_apart: &[],
    // As tall as what it holds: its three lines.
    height: None,
    font_size: "font-size.base",
    line_height: 1.5,
    border_width: 1.0,
    defaults: explorer_head_look,
    states: &[],
    focused: "[data-focus-visible]",
    // A step's words are the primary tier, on its quiet fill.
    words: &[("hover", "text.primary"), ("pressed", "text.primary")],
    corner_most: None,
    around: &[],
    // The two steps' quiet fill; their edges ([`EDGES`]) tell them apart.
    fills: &[("hover", STEP_FILL), ("pressed", STEP_FILL)],
    under: &[],
    later: &[],
};

/// **Its colours as `explorer-head.css` draws them**: the role, the primary words on it, and the
/// subtle rule under it.
pub(super) fn explorer_head_look(_variant: &str, _states: &[State]) -> Look {
    Look {
        fill: ROLE,
        text: "text.primary",
        border: "border.subtle",
    }
}
