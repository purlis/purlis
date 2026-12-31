// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, $$, browser, expect } from "@wdio/globals";
import { openThroughTheTrustQuestion } from "../opening.js";
import { closeTheViewTabsOpenedSince, runFromThePalette, tabNames } from "../reach.js";
import { leaveSettings, openProjectSettings, settingsShows } from "../settings.js";

/**
 * **A browser view under Settings is hidden, and comes back unchanged** (#9998, spec #9987 story
 * 21 and seam 3), in the built app against its real session host and the pinned engine: a
 * browser view tab drawing the engine's frames is out of the window while Settings covers it,
 * and on Done the same view is in front again, still drawing frames, still the agent's, with no
 * browser added or lost.
 *
 * `settings-cover.e2e.ts` holds a chat's terminal across a cover; `browser-view.browser.e2e.ts`
 * holds what a browser view draws and takes.
 *
 * **A run of its own** (`wdio.browser.conf.ts`): the host downloads the engine on the first
 * browser, which takes as long as the download does.
 */

const VIEW = '[data-testid="browser-view"]';
const FRAME = `${VIEW} canvas.browser-frame`;
const BAR = `${VIEW} .browser-bar`;

/** How long the first browser may take: the engine's download, then its start. */
const FIRST_BROWSER = 300_000;

/** Whether the browser view's canvas holds a frame of the engine's blank page: white, opaque. */
async function aFrameIsDrawn(): Promise<boolean> {
  return browser.execute((selector: string) => {
    const canvas = document.querySelector<HTMLCanvasElement>(selector);
    if (canvas === null || !canvas.hasAttribute("width") || canvas.width === 0) return false;
    const pixel = canvas
      .getContext("2d")
      ?.getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data;
    return pixel !== undefined && pixel[3] === 255 && pixel[0] > 200 && pixel[1] > 200;
  }, FRAME);
}

describe("a browser view under Settings", () => {
  /** The tabs on the strip before the browser: what `after` leaves. `null` until read. */
  let wereOpen: string[] | null = null;

  after(async () => {
    await leaveSettings();
    if (wereOpen !== null) await closeTheViewTabsOpenedSince(wereOpen);
  });

  it("is hidden while Settings covers the window, and comes back unchanged on Done", async () => {
    await openThroughTheTrustQuestion({ within: 5_000, ifAsked: true });
    wereOpen = await tabNames();

    await runFromThePalette("New browser", "browser.new");
    await $(VIEW).waitForDisplayed({ timeout: FIRST_BROWSER, timeoutMsg: "no browser view tab" });
    await browser.waitUntil(aFrameIsDrawn, {
      timeout: FIRST_BROWSER,
      interval: 500,
      timeoutMsg: "the browser view drew no frame of the page",
    });
    const tabs = await tabNames();
    const views = (await $$(VIEW).getElements()).length;
    const driving = await $(BAR).getAttribute("data-driving");

    await openProjectSettings();
    // Covered: the view is out of the window, so nothing of it is drawn over Settings.
    expect(await $(VIEW).isExisting()).toBe(false);
    expect(await settingsShows()).toBe(true);

    await leaveSettings();
    await $(VIEW).waitForDisplayed({
      timeout: 20_000,
      timeoutMsg: "the browser view did not come back on Done",
    });
    await browser.waitUntil(aFrameIsDrawn, {
      timeout: 30_000,
      interval: 500,
      timeoutMsg: "the browser view drew no frame once Settings was left",
    });
    // The same browser, as it was: no tab added or lost, and still the agent's.
    expect(await tabNames()).toEqual(tabs);
    expect((await $$(VIEW).getElements()).length).toBe(views);
    expect(await $(BAR).getAttribute("data-driving")).toBe(driving);
  });
});
