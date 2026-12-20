// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { realpathSync, renameSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { pressMenuPath, ROW } from "../menus.js";
import { ALL_WORKSPACES, CURRENT_CHIP, goToAWorkspace } from "../titleBarWorkspaces.js";
import { anEmptyRecord, copyFixturePlane } from "../harness.js";
import { closeProject, openThroughTheTrustQuestion } from "../opening.js";
import { SETTINGS, leaveSettings, untilSettingsShows } from "../settings.js";

/**
 * **A tab's menu shows Settings at that tab's level**, in the built app (#1213): the menu key on
 * the project's tab, then Project settings…, shows Settings over the window at the Project
 * level; on a workspace's chip, then Workspace settings…, at that workspace's level (#10011).
 * Both from the keyboard, which SE-23 fixed on both strips.
 *
 * `src/settings/TabMenus.test.tsx` holds the rest of the ticket — the project right-clicked is
 * the one brought forward, and the palette's rows land where the menu's do — and
 * `SettingsAtFocus.test.tsx` that the menu key opens each tab's menu at all. What only a
 * scenario can say is that the path holds in the real window with the real core behind it.
 *
 * **The menu key is sent as the keydown the page would get.** WebDriver's key table has no
 * context-menu key, and a WebDriver keystroke is synthesised inside the page anyway (see
 * `settings-at-focus.e2e.ts`), so the spec dispatches the `keydown` on the tab that has the focus —
 * exactly what the family's context menu (`ui/menu/ContextMenu.tsx`) listens for (D-1213-b).
 *
 * **Its own project, copied into the run's tree**, opened through the opener and closed by its
 * tab's own × — one app process serves the whole run, so a project left on the rail, or
 * Settings left covering the window, is what every later spec reads. Each time it shows
 * Settings, it leaves with Done.
 */

const PROJECTS = '[data-strip="Projects"]';
const LEVEL = '[role="radiogroup"][aria-label="Level"]';

const mine = (() => {
  const copied = copyFixturePlane();
  const renamed = join(dirname(copied), "menus");
  renameSync(copied, renamed);
  const root = realpathSync(renamed);
  // Nothing to put back, so opening it starts no chat for the next spec to inherit.
  anEmptyRecord(root);
  return root;
})();

/** What the app answered a command with, insisting it answered at all. */
async function ask<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  const answer = await browser.executeAsync(
    (
      name: string,
      passed: Record<string, unknown>,
      done: (out: { ok?: unknown; trouble?: string }) => void,
    ) => {
      void window.__TAURI__.core
        .invoke(name, passed)
        .then((ok) => done({ ok }))
        .catch((e: unknown) => done({ trouble: String(e) }));
    },
    command,
    args,
  );
  if (answer.trouble !== undefined) throw new Error(`${command} refused: ${answer.trouble}`);
  return answer.ok as T;
}

/** The level Settings is at, by its switcher: the first word of its label, which names what
 *  the level edits after it (#9999). */
async function levelBecomes(want: string): Promise<void> {
  let saw = "";
  await browser.waitUntil(
    async () => {
      saw = await browser.execute(
        (selector: string) =>
          document
            .querySelector(`${selector} input[type="radio"]:checked`)
            ?.closest("label")
            ?.textContent?.trim()
            .split(" ")[0] ?? "",
        LEVEL,
      );
      return saw === want;
    },
    { timeout: 30_000, timeoutMsg: `Settings stayed at ${JSON.stringify(saw)}, not ${want}` },
  );
}

/**
 * Gives `tab` the keyboard and presses the menu key on it, then presses the row called `row` in
 * the menu that opened.
 */
async function fromItsMenu(tab: string, row: string): Promise<void> {
  await $(tab).waitForExist({ timeout: 20_000 });
  await browser.execute((selector: string) => {
    const it = document.querySelector<HTMLElement>(selector);
    if (it === null) throw new Error(`no ${selector}`);
    it.focus();
    it.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true }),
    );
  }, tab);
  await $('[role="menu"]').waitForDisplayed({ timeout: 20_000 });
  await pressMenuPath(row);
  await expect($('[role="menu"]')).not.toBeExisting();
}

describe("a tab's menu shows Settings at that tab's level", function () {
  this.timeout(180_000);

  /** The project the launch opened, which this spec never touches. */
  let first = "";

  before(async () => {
    first = (await ask<string[]>("open_planes"))[0];
    // Through the opener, as a person opens one (`workspace-lifecycle.e2e.ts` says why).
    await $(`${PROJECTS} button[aria-label="Open a project…"]`).click();
    const box = await $('[data-setting="open-by-path"] input');
    await box.waitForDisplayed({ timeout: 20_000 });
    await box.addValue(mine);
    // The path box's own submit, found by its form, and the trust question's act found
    // in the question: the two are both named Open project.
    await $('form.by-path button[type="submit"]').click();
    await openThroughTheTrustQuestion();
    await browser.waitUntil(async () => (await ask<string[]>("open_planes")).includes(mine), {
      timeout: 30_000,
      timeoutMsg: "this spec's project never opened",
    });
    await $(ALL_WORKSPACES).waitForExist({ timeout: 30_000 });
  });

  after(async () => {
    // The window as it was found: Settings left, then this spec's project closed from its own
    // tab, which takes anything left on its strips with it and brings the launch's project back
    // to the front.
    await leaveSettings();
    const closer = `${PROJECTS} [role="tab"][aria-label="${basename(mine)}"]`;
    if (await $(closer).isExisting()) {
      await closeProject(closer);
      await browser.waitUntil(async () => !(await $(closer).isExisting()), {
        timeout: 20_000,
        timeoutMsg: "this spec's project stayed on the strip",
      });
    }
    for (const plane of (await ask<string[]>("open_planes")).filter((one) => one !== first)) {
      await ask("close_plane", { plane });
    }
  });

  it("shows the Project level from the project's menu, and the workspace's from the workspace's", async () => {
    // A workspace focused, so the project's menu is held to the Project level and not to the
    // narrower one ⌘, would pick.
    const focused = await goToAWorkspace();
    expect(focused).not.toBe("");

    await fromItsMenu(`${PROJECTS} [role="tab"][aria-selected="true"]`, ROW.settings);

    await untilSettingsShows("the project's Project settings… did not cover the window");
    await levelBecomes("Project");
    await leaveSettings();

    // The workspace's own menu, on its chip in the title bar (#2916).
    await fromItsMenu(CURRENT_CHIP, ROW.settings);

    await untilSettingsShows("the workspace's Workspace settings… did not cover the window");
    await levelBecomes("Workspace");
    // What it edits is said beside the level: that workspace, and no other.
    await expect($(`${SETTINGS} .ui-settings-about`)).toHaveText(
      expect.stringContaining(`The workspace ${focused},`),
    );
    await leaveSettings();
  });
});
