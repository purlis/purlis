// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The pending family's lint** (`eslint.ui-rules.js` finds this file, #3387):
 *
 * `purlis/pending-family` (error, R-448): its `data-scope` written by hand, which only its
 * wrapper draws. Its old class, `pending`, stays the window's word for a view's sentence (a tree's
 * pending line and a count not yet read wear it too), so it is not refused.
 */

import { moved } from "../familyLint.js";

const pendingFamily = moved({
  description: "What purlis is still reading is the shared Pending family",
  scopes: ["pending"],
  classes: [],
  message:
    "what purlis is still reading: draw it as `<Pending>` from `ui/pending/Pending` (R-448).",
});

/** This folder's rules, by name: `purlis/<name>` in `eslint.config.js`, an error. */
export const rules = {
  "pending-family": pendingFamily,
};
