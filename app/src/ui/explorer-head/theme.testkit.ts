// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Test-only: **what the explorer-head family says of its own rules to the theme's tests**
 *  (`theme/families.testkit.ts`, #3387). */
import type { FamilyTheme } from "../../theme/families.testkit";

export default {
  forced: {
    drawn: {
      // The rule under the head, in the words' system colour (N2.1, R-382).
      '[data-scope="explorer-head"][data-part="root"]': { "border-block-end-color": "CanvasText" },
      // A button on it under the pointer or pressed, in the system's highlight.
      '[data-scope="explorer-head"] [data-scope="button"]:is([data-hovered], [data-open], [data-pressed])':
        {
          "forced-color-adjust": "none",
          color: "HighlightText",
          "background-color": "Highlight",
        },
    },
  },
} satisfies FamilyTheme;
