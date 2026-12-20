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
      // The name at all, not only a call: an import under another name names it too.
      return /\bhearSettingsShown\b/.test(text);
    });
    expect(hearing.sort()).toEqual(["App.tsx", "settings/show.ts"]);
  });

  /**
   * **No way in opens a Settings tab** (#10011): Settings is shown over the window, never as a
   * tab, so nothing makes a Settings view. `tabs.ts` alone names one, to put none back at a
   * launch and to keep the rename tables until the core's rename arms go (spec #9987, T9).
   */
  it("open no Settings tab: nothing makes a Settings view", () => {
    const MAKES =
      /\b(?:settingsView|workspaceSettingsView)\b|view: ["'](?:settings|workspace-settings|preferences)["']/g;
    const found: Record<string, number> = {};
    for (const file of sourceFiles(isScript).filter((one) => one !== "tabs.ts")) {
      const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
      const count = text.match(MAKES)?.length ?? 0;
      if (count > 0) found[file] = count;
    }
    expect(found).toEqual({});
  });
});
