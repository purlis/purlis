// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Test-only: **what purlis is still reading, as `e2e/specs/forced-colors.e2e.ts` reads it drawn
 *  with forced colours active**: its mark in the words' system colour (`forced-colors.css`). The
 *  mark stands in as an empty element: its colour, not its drawing, is what is read. */
import type { ForcedProbe } from "../../theme/forcedProbe.testkit";

export default {
  markup:
    '<p data-scope="pending" data-part="root"><span data-p="mark" data-scope="pending" data-part="mark" aria-hidden="true"></span><span data-scope="pending" data-part="words">Reading the project…</span></p>',
  forced: { mark: { color: { system: "CanvasText" } } },
} satisfies ForcedProbe;
