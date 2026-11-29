// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Test-only: **what the pending family says of its own rules to the theme's tests**
 *  (`theme/families.testkit.ts`, #3387). */
import type { FamilyTheme } from "../../theme/families.testkit";

export default {
  forced: {
    // Its mark in the words' system colour (R-448).
    drawn: { '[data-scope="pending"][data-part="mark"]': { color: "CanvasText" } },
  },
} satisfies FamilyTheme;
