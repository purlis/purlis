// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** Test-only: **the narrowed Explorer's head, as `e2e/specs/forced-colors.e2e.ts` reads it drawn
 *  with forced colours active**: a button on it under the pointer in the system's highlight, which
 *  its hover step stands for (`forced-colors.css`). */
import type { ForcedProbe } from "../../theme/forcedProbe.testkit";

export default {
  markup:
    '<section data-scope="explorer-head" data-part="root" aria-label="Only one, svc"><button data-p="step" data-scope="button" data-part="root" data-variant="ghost" data-hovered="true">Whole workspace</button></section>',
  forced: {
    step: { background: { system: "Highlight" }, color: { system: "HighlightText" } },
  },
} satisfies ForcedProbe;
