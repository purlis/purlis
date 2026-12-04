// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The explorer-head family's lint** (`eslint.ui-rules.js` finds this file, #3387):
 *
 * `purlis/explorer-head-family` (error, N2.1 #8179): its `data-scope` written by hand, which only
 * its wrapper (`ExplorerHeadSurface.tsx`) draws.
 */

import { moved } from "../familyLint.js";

const explorerHeadFamily = moved({
  description: "The narrowed Explorer's head is the shared explorer-head family",
  scopes: ["explorer-head"],
  classes: [],
  message:
    "the narrowed Explorer's head: draw it with `HeadSurface` and `HeadPart` from `ui/explorer-head/ExplorerHeadSurface` (N2.1).",
});

/** This folder's rules, by name: `purlis/<name>` in `eslint.config.js`, an error. */
export const rules = {
  "explorer-head-family": explorerHeadFamily,
};
