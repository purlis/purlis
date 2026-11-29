// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The pending family's lint** (`lint.js` beside this file, R-448): what it refuses and what it
 * lets through, on code a screen would really write.
 */
import { rules, tester } from "../lint.testkit";

tester.run("purlis/pending-family", rules["pending-family"], {
  valid: [
    { code: `<Pending secondary>Finding files…</Pending>` },
    // A tree's pending line keeps the window's class.
    { code: `<TreePending className="pending">Reading…</TreePending>` },
  ],
  invalid: [{ code: `<p data-scope="pending">Reading…</p>`, errors: [{ messageId: "scope" }] }],
});
