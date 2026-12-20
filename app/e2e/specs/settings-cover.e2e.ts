// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { browser, expect } from "@wdio/globals";
import { READY } from "../harness.js";
import { noDialogIsLeftUp } from "../opening.js";
import { runFromThePalette } from "../reach.js";
import {
  leaveSettings,
  openProjectSettings,
  pressCommandComma,
  settingsShows,
  untilSettingsShows,
} from "../settings.js";
import { endChatsStartedHere, startAChat, type Started } from "../started.js";

/**
 * **Settings covers the window, and the work under it keeps running** (#9998, spec #9987's seam
 * 3), in the built app: a chat's terminal keeps what it showed and takes what the chat writes
 * while Settings covers it, and is in front with all of it on Done; and ⌘, in a tab window shows
 * Settings in the window that holds the project, never in the tab window.
 *
 * What only the built app can say: that the kept-behind path keeps a real terminal and its
 * program across a cover, and that the core's `ask_settings_in_holder` raises the project's
 * window and tells it. `SettingsCover.window.test.tsx` and `SettingsHolder.window.test.tsx`
 * hold the rest against a mocked core. A browser view's cover is `settings-cover.browser.e2e.ts`,
 * in the run that has the engine.
 *
 * **⌘, is sent as the event the menu sends** (`settings-asked`, to the focused window alone, as
 * `lifecycle.rs` sends it): see `settings-at-focus.e2e.ts`.
 *
 * **It leaves the window as it found it**: Settings left with Done, the tab window closed (which
 * sends its tab back), and the chat it started ended by its number.
 */

const MAIN = "main";
/** The palette's Move this pane to new window (`actions.ts`' `PANE_TO_NEW_WINDOW`). */
const PANE_TO_NEW_WINDOW = "pane.newWindow";
/** What the driver says when the window it sent a command to is gone before it answered. */
const WINDOW_GONE = /No window could be found|Channel closed/;

/** The visible text of chat `session`'s terminal, or `null` while its pane is not drawn. */
async function terminalSays(session: number): Promise<string | null> {
  return browser.execute(
    (n: number) =>
      document.querySelector(`[data-testid="pane"][data-session="${n}"] .xterm-rows`)
        ?.textContent ?? null,
    session,
  );
}

/** Waits until chat `session`'s terminal shows `text`. */
async function untilTheTerminalSays(session: number, text: string, why: string): Promise<void> {
  let said: string | null = null;
  await browser
    .waitUntil(
      async () => {
        said = await terminalSays(session);
        return said?.includes(text) === true;
      },
      { timeout: 30_000, interval: 250 },
    )
    .catch(() => {
      throw new Error(`${why}: it showed ${JSON.stringify(said)}`);
    });
}

/** Types `text` and Enter into chat `session`, as the core sends what a person types. */
async function typeIntoTheChat(chat: Started, text: string): Promise<void> {
  const answer = await browser.executeAsync(
    (plane: string, session: number, typed: string, done: (trouble: string | null) => void) => {
      void window.__TAURI__.core
        .invoke("send_input", { plane, session, text: typed })
        .then(() => done(null))
        .catch((e: unknown) => done(String(e)));
    },
    chat.plane,
    chat.session,
    `${text}\r`,
  );
  if (answer !== null) throw new Error(`send_input refused: ${answer}`);
}

/** Closes the window the driver is in by its close button's request, and waits until it went. */
async function closeThisWindow(label: string): Promise<void> {
  // Not awaited inside the page: the window is gone before a script waiting on it could answer.
  await browser
    .execute(() => {
      void window.__TAURI__.window.getCurrentWindow().close();
    })
    .catch((e: unknown) => {
      if (!WINDOW_GONE.test(String(e))) throw e;
    });
  await browser.waitUntil(async () => !(await browser.getWindowHandles()).includes(label), {
    timeout: 30_000,
    timeoutMsg: `the tab window ${label} never went`,
  });
}

describe("Settings covers the window, and the work under it keeps running", function () {
  this.timeout(180_000);

  let mine: Started | undefined;

  before(async () => {
    mine = await startAChat();
    await untilTheTerminalSays(mine.session, READY, "the chat's terminal never said it was ready");
  });

  after(async () => {
    // Each step is tried even when the one before it failed.
    try {
      for (const label of (await browser.getWindowHandles()).filter((one) => one !== MAIN)) {
        await browser.switchToWindow(label);
        await closeThisWindow(label);
      }
    } catch (trouble) {
      console.warn("settings-cover: a tab window was not closed", trouble);
    }
    await browser.switchToWindow(MAIN);
    // A palette a failed step left up holds Esc and covers the window: put away first.
    await noDialogIsLeftUp();
    await leaveSettings().catch((trouble: unknown) => {
      console.warn("settings-cover: Settings was not left", trouble);
    });
    await endChatsStartedHere([mine]);
  });

  it("keeps a chat's terminal under Settings: what it showed, and what the chat wrote meanwhile, are there on Done", async () => {
    if (mine === undefined) throw new Error("no chat was started");
    const before = (await terminalSays(mine.session)) ?? "";
    expect(before).toContain(READY);

    await openProjectSettings();
    // Covered: the work is out of the window's document, and its program still runs.
    expect(await terminalSays(mine.session)).toBeNull();
    const mark = `covered-${Date.now()}`;
    await typeIntoTheChat(mine, mark);
    // Time for the chat to answer while Settings still covers it.
    await browser.pause(1_000);
    expect(await settingsShows()).toBe(true);

    await leaveSettings();
    await untilTheTerminalSays(
      mine.session,
      `you said: ${mark}`,
      "the terminal did not show what the chat wrote while Settings covered it",
    );
    expect(await terminalSays(mine.session)).toContain(READY);
  });

  it("shows Settings in the project's window on ⌘, in a tab window, and never in the tab window", async () => {
    if (mine === undefined) throw new Error("no chat was started");
    const had = await browser.getWindowHandles();

    // The chat's pane, focused as it was started, into a tab window of its own.
    await runFromThePalette("Move this pane to new window", PANE_TO_NEW_WINDOW);
    let label = "";
    await browser.waitUntil(
      async () => {
        label = (await browser.getWindowHandles()).find((one) => !had.includes(one)) ?? "";
        return label !== "";
      },
      { timeout: 30_000, timeoutMsg: "Move this pane to new window made no tab window" },
    );
    await browser.switchToWindow(label);
    await untilTheTerminalSays(mine.session, READY, "the tab window never drew the chat");

    await pressCommandComma(label);

    await browser.switchToWindow(MAIN);
    await untilSettingsShows("⌘, in the tab window did not show Settings in the project's window");
    await browser.switchToWindow(label);
    expect(await settingsShows()).toBe(false);
    // The chat is still in the tab window, drawn, under no cover.
    expect(await terminalSays(mine.session)).toContain(READY);

    await browser.switchToWindow(MAIN);
    await leaveSettings();
    await browser.switchToWindow(label);
    await closeThisWindow(label);
    await browser.switchToWindow(MAIN);
  });
});
