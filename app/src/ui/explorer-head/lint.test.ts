// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The explorer-head family's lint** (`lint.js` beside this file, N2.1 #8179): what it refuses and
 * what it lets through, on code a screen would really write.
 */
import { rules, tester } from "../lint.testkit";

tester.run("purlis/explorer-head-family", rules["explorer-head-family"], {
  valid: [
    { code: `<HeadSurface aria-label="Only one, svc"><HeadPart part="line" /></HeadSurface>` },
  ],
  invalid: [
    {
      code: `<section data-scope="explorer-head" data-part="root">Only one</section>`,
      errors: [{ messageId: "scope" }],
    },
  ],
});
