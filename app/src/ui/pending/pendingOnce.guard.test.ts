// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync, readdirSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * **What purlis is still reading is drawn by one `Pending`** (R-448, #8115): the Changes view
 * and the Explorer each kept a private copy until it moved to its family, `ui/pending`. Read as
 * text, as the window's other guards are, over the whole window (`app/src`), so a third copy, or
 * either view drawing its own again, fails here.
 */
const SRC = join(__dirname, "..", "..");

/** Every source file of the window, tests and stories left out. */
function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return entry.name === "node_modules" ? [] : sources(path);
    return /\.tsx?$/.test(entry.name) && !/\.(test|stories|testkit)\.tsx?$/.test(entry.name)
      ? [path]
      : [];
  });
}

/** A component named `Pending` declared in `text`: a function, exported, by default or not, or a
 *  binding, at any indent. */
const DECLARES =
  /^\s*(?:export\s+(?:default\s+)?)?(?:function\s+Pending\b|(?:const|let|var)\s+Pending\b)/m;

/** An import of `Pending` from the family's module. */
const IMPORTS = /import\s*\{[^}]*\bPending\b[^}]*\}\s*from\s*"\.\/ui\/pending\/Pending"/;

describe("the Pending sentence (R-448)", () => {
  it("pending_is_defined_once_in_ui_and_imported_by_both", () => {
    const declared = sources(SRC)
      .filter((path) => DECLARES.test(readFileSync(path, "utf8")))
      .map((path) => relative(SRC, path).split(sep).join("/"));
    expect(declared).toEqual(["ui/pending/Pending.tsx"]);
    for (const view of ["ChangesView.tsx", "Explorer.tsx"])
      expect(readFileSync(join(SRC, view), "utf8"), view).toMatch(IMPORTS);
  });
});
