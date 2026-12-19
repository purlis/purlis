// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { isScript, sourceFiles, SRC, withoutComments } from "./guards.testkit";

/**
 * **Every way into Settings goes through one funnel** (#9997, spec #9987): `showSettings` in
 * `settings/show.ts`, which the window (`App`) hears. ⌘, and the app menu, palette rows,
 * right-click rows, the Inbox, the question band, the action-result link and every settings
 * link call it. The window event a view sent to follow a link (`charter-settings-link`, heard
 * by each project's view) is gone, so no caller can open Settings around the window.
 */
describe("the ways into Settings", () => {
  it("never send the old settings-link event or call its sender", () => {
    const sending = sourceFiles(isScript).filter((file) => {
      const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
      return /\baskSettingsLink\b|\bSETTINGS_LINK\b|["']charter-settings-link["']/.test(text);
    });
    expect(sending).toEqual([]);
  });

  /**
   * The window alone hears the funnel: `App` holds the one Settings state from what it hears,
   * and `settings/show.ts` keeps the hearers. A second hearer elsewhere would open Settings by a
   * state of its own, around the window. Stories and tests hear it to see what a press asked.
   */
  it("are heard by the window alone", () => {
    const hearing = sourceFiles(isScript).filter((file) => {
      if (/\.stories\.tsx?$/.test(file)) return false;
      const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
      return /\bhearSettingsShown\(/.test(text);
    });
    expect(hearing.sort()).toEqual(["App.tsx", "settings/show.ts"]);
  });

  /**
   * A Settings tab is opened only where the funnel lands (`PlaneView`'s handler of the window's
   * Settings state) and by the level switcher inside Settings itself (`Views`), which moves
   * between levels rather than coming in. `tabs.ts` makes the views and `links.ts`' `landing`
   * names them for the handler. A new call elsewhere would be a way in around the window.
   */
  it("open a Settings tab only where the funnel lands", () => {
    const OPENS = /\b(?:settingsView|workspaceSettingsView)\(/g;
    const allowed: Record<string, number> = {
      "PlaneView.tsx": 2,
      "Views.tsx": 2,
      "tabs.ts": 4,
      "settings/links.ts": 2,
    };
    const found: Record<string, number> = {};
    for (const file of sourceFiles(isScript)) {
      const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
      const count = text.match(OPENS)?.length ?? 0;
      if (count > 0) found[file] = count;
    }
    expect(found).toEqual(allowed);
  });
});
