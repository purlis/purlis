// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pending family** (R-448, #8115): what purlis is still reading, declared once here and once
//! in its wrapper, `app/src/ui/pending/Pending.tsx`, whose stylesheet (`pending.css`) draws it.
//!
//! A sentence ("Reading the project…", "Finding files…") with a turning mark before it, in the
//! Changes view and the Explorer, each of which kept a private copy until it moved here. **A
//! theme reaches its words' colour alone**, on its root: by default its words take the colour of
//! the view's sentence where it stands (`App.css`'s `.pending`, the secondary role in the
//! Explorer, the muted tier in the Changes view), and its mark always takes its words' colour.

use super::{Family, Look, Part, Prop, State, TRANSPARENT};

/// **The pending sentence** (R-448): what purlis is still reading, its mark turning before it.
pub(super) const PENDING: Family = Family {
    name: "pending",
    description: "What purlis is still reading: a sentence in a view, with a turning mark before \
                  it, until the reading ends.",
    since: super::NEXT,
    parts: &[
        Part {
            name: "root",
            since: super::NEXT,
            description: "The sentence: its mark and its words, on one line, in its words' colour.",
            properties: &[Prop::Text],
        },
        Part {
            name: "mark",
            since: super::NEXT,
            description: "The turning mark before the words, in their colour; still where motion \
                          is reduced.",
            properties: &[],
        },
        Part {
            name: "words",
            since: super::NEXT,
            description: "What is being read, in the colour of the view's sentence.",
            properties: &[],
        },
    ],
    variants: &[],
    // The Explorer's side and the Changes view's.
    grounds: &["surface.deep", "surface.base"],
    keeps_size: &[],
    sized_apart: &[],
    height: None,
    font_size: "font-size.base",
    line_height: 1.5,
    border_width: 0.0,
    defaults: pending_look,
    states: &[],
    focused: "[data-focus-visible]",
    words: &[],
    corner_most: None,
    around: &[],
    fills: &[],
    under: &[],
    later: &[],
};

/// **Its colours as `pending.css` draws them**: no fill and no edge; its words are the view's
/// sentence's, which `App.css` draws where it stands.
pub(super) fn pending_look(_variant: &str, _states: &[State]) -> Look {
    Look {
        fill: TRANSPARENT,
        text: "text.secondary",
        border: TRANSPARENT,
    }
}
