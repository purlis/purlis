// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Test-only: **what purlis is still reading, as `e2e/specs/forced-colors.e2e.ts` reads it drawn
 *  with forced colours active**: its mark in the words' system colour (`forced-colors.css`). */
import type { ForcedProbe } from "../../theme/forcedProbe.testkit";

export default {
  markup:
    '<p data-scope="pending" data-part="root"><svg data-p="mark" data-scope="pending" data-part="mark" viewBox="0 0 24 24" width="16" height="16"><path d="M21 12a9 9 0 1 1-6.219-8.56" fill="none" stroke="currentColor"></path></svg><span data-scope="pending" data-part="words">Reading the project…</span></p>',
  forced: { mark: { color: { system: "CanvasText" } } },
} satisfies ForcedProbe;
