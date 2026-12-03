// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The explorer-head family** (N2.1 #8179, R-382, R-451's later part, G-7): the narrowed
//! Explorer's head, declared once here and once in its wrapper,
//! `app/src/ui/explorer-head/ExplorerHeadSurface.tsx`, whose stylesheet (`explorer-head.css`)
//! draws the defaults [`super::Look`] holds a copy of.
//!
//! **Its role and its two steps.** The head's surface is the `explorer-head` role, the root's
//! fill: the list's selected ground, which the narrowed row wears, so the head reads as that
//! place. A button on it takes the `explorer-head-hover` step under the pointer and the
//! `explorer-head-pressed` step while it is pressed, the `hover` and `pressed` parts' fills, each
//! at least 3:1 against the role at rest in every shipped theme, with its words in the role's
//! colour on it. The ghost's own hover there was about 1.0:1 (K7998 §1). A theme's step reaches
//! the head's buttons in that state, which is where it is drawn (`parts::targets`).

use super::{Family, Look, Part, Prop, State};

/// The head's role at rest: the narrowed row's ground.
const ROLE: &str = "list.selected";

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
                          its fill and its words.",
            properties: &[Prop::Fill, Prop::Text],
        },
        Part {
            name: "pressed",
            since: super::NEXT,
            description: "A button on the head while it is pressed, the explorer-head-pressed \
                          step: its fill and its words.",
            properties: &[Prop::Fill, Prop::Text],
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
    // A step's words are the role's colour, on the step.
    words: &[("hover", ROLE), ("pressed", ROLE)],
    corner_most: None,
    around: &[],
    // The two steps: the quiet tier's colour under the pointer, the secondary's pressed.
    fills: &[("hover", "text.quiet"), ("pressed", "text.secondary")],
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
