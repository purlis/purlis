// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The tab bar** (#10099, the phone design's "Navigation"): a phone app's places along the
//! bottom of its screen, a member of the tabs family declared once here and once in its wrapper,
//! `app/src/ui/tab-bar/TabBar.tsx`, whose stylesheet (`tab-bar.css`) draws the defaults
//! [`super::Look`] holds a copy of.
//!
//! Its root is a tab, which carries React Aria's state attributes and the chosen place's
//! `data-selected`: the capsule about the place's icon and words, never the whole of what a finger
//! presses (#10128). The bar the tabs sit in is drawn around it. The chosen tab is told by its
//! capsule in the accent's surface with its icon and words in the accent, a press by the hover
//! ground (a phone has no hover), and no state changes a size.

use super::{Family, Length, Look, Part, Prop, State, TRANSPARENT};

/// **The tab bar** (#10099): a phone app's places, along the bottom of its screen.
pub(super) const TAB_BAR: Family = Family {
    name: "tab-bar",
    description: "A phone app's places along the bottom of its screen: the phone's Inbox and \
                  Chats, each its icon over its words, with a count on the icon.",
    since: super::NEXT,
    parts: &[
        Part {
            name: "tab",
            since: super::NEXT,
            description: "One place: its words' and icon's colour, and the capsule about them.",
            properties: &[Prop::Fill, Prop::Text],
        },
        Part {
            name: "icon",
            since: super::NEXT,
            description: "The place's icon, which its count stands on the corner of.",
            properties: &[Prop::Text],
        },
        Part {
            name: "label",
            since: super::NEXT,
            description: "The place's words, under its icon.",
            properties: &[Prop::FontWeight],
        },
        Part {
            name: "count",
            since: super::NEXT,
            description: "The count on a place's icon: how many wait there.",
            properties: &[Prop::Fill, Prop::Text, Prop::CornerRadius],
        },
        Part {
            name: "bar",
            since: super::NEXT,
            description: "The bar the places sit in: its ground and the line over it.",
            properties: &[Prop::Fill, Prop::BorderColour],
        },
    ],
    variants: &[],
    // The bar's own ground, which every tab stands on.
    grounds: &["surface.raised"],
    keeps_size: &[],
    sized_apart: &[],
    // 49 px whatever the text size, as iOS's bar is (`tab-bar.css`).
    height: Some(Length::Number(49.0)),
    font_size: "font-size.xs",
    line_height: 1.0,
    border_width: 0.0,
    defaults: tab_bar_look,
    // What a tab is marked with: pressed, the place you are in, the keyboard on it.
    states: &[State::Pressed, State::Selected, State::Focused],
    focused: "[data-focus-visible]",
    // The count's words, on the needs-you count's own pill.
    words: &[("count", "needs-you.count-text")],
    corner_most: None,
    around: &["bar"],
    fills: &[("count", "needs-you.count")],
    under: &[],
    later: &[],
};

/// **A tab's colours as `tab-bar.css` draws them**: the secondary words at rest, the accent's on its
/// surface in the place you are in, and the hover ground while pressed.
pub(super) fn tab_bar_look(_variant: &str, states: &[State]) -> Look {
    Look {
        fill: if states.contains(&State::Pressed) {
            "surface.hover"
        } else if states.contains(&State::Selected) {
            "accent.surface"
        } else {
            TRANSPARENT
        },
        text: if states.contains(&State::Selected) {
            "accent.text"
        } else {
            "text.secondary"
        },
        border: TRANSPARENT,
    }
}
