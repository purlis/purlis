// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, browser } from "@wdio/globals";

/**
 * **Settings, as a scenario opens and leaves it** (#9998, spec #9987): Settings covers the
 * window, over everything but the title bar and the project rail, and is never a tab. A spec
 * opens it as a person does and leaves it with Done, so the work under it, which stays
 * running, is in front again for the next spec.
 */

const PALETTE = '[role="dialog"][aria-label="Command palette"]';

/**
 * **Settings, covering the window**: the labelled region `Cover.tsx` draws (story 81), by its
 * name and the mark that says it covers the window (or the Welcome, with no project open).
 */
export const SETTINGS = '[aria-label="Settings"][data-settings-cover]';

/** Settings' list of groups, drawn once it has opened. */
export const SETTINGS_GROUPS = `${SETTINGS} nav[aria-label="Groups"]`;

/** Whether Settings covers the window now. */
export async function settingsShows(): Promise<boolean> {
  return browser.execute((cover: string) => document.querySelector(cover) !== null, SETTINGS);
}

/** Waits until Settings covers the window, `why` said if it never does. */
export async function untilSettingsShows(why = "Settings never covered the window"): Promise<void> {
  await $(SETTINGS_GROUPS).waitForDisplayed({ timeout: 20_000, timeoutMsg: why });
}

/** Waits until Settings is gone and the work is in front again. */
export async function untilSettingsIsGone(why = "Settings still covers the window"): Promise<void> {
  await browser.waitUntil(async () => !(await settingsShows()), {
    timeout: 20_000,
    interval: 100,
    timeoutMsg: why,
  });
}

/**
 * **Leaves Settings with Done**, as a person does, and waits until the work is in front again.
 * Nothing when Settings is not shown, so an `after` can call it whatever its tests reached.
 */
export async function leaveSettings(): Promise<void> {
  const pressed = await browser.execute((cover: string) => {
    const shown = document.querySelector(cover);
    if (shown === null) return "not shown";
    // Asked for by its role (CLAUDE.md): said outright, or the native button that says no other.
    const done = [
      ...shown.querySelectorAll<HTMLElement>('[role="button"], button:not([role])'),
    ].find((one) => one.textContent?.trim() === "Done");
    done?.click();
    return done === undefined ? "no Done" : "pressed";
  }, SETTINGS);
  if (pressed === "not shown") return;
  if (pressed === "no Done") throw new Error("Settings covers the window, with no Done button");
  await untilSettingsIsGone("Done left Settings covering the window");
}

/**
 * Opens `file` from the Edit as TOML files at the nav's foot: the panel family's page navigation
 * named "Edit as TOML" (`ViewNav`, #2930), each file a button by its name.
 */
export async function openRawFile(file: string): Promise<void> {
  await browser.waitUntil(
    async () =>
      browser.execute((wanted: string) => {
        const files = document.querySelector('nav[aria-label="Edit as TOML"]');
        const link = [...(files?.querySelectorAll<HTMLElement>("button") ?? [])].find(
          (one) => one.textContent?.trim() === wanted,
        );
        if (link === undefined) return false;
        link.click();
        return true;
      }, file),
    { timeout: 20_000, interval: 250, timeoutMsg: `Edit as TOML offered no ${file}` },
  );
}

/**
 * **Opens Settings at the Project level through the palette**, as the operator does, and waits
 * until it covers the window. Leave it with {@link leaveSettings}.
 */
export async function openProjectSettings(): Promise<void> {
  await browser.keys(["F2"]);
  await $(PALETTE).waitForDisplayed({ timeout: 20_000 });
  const box = await $("#palette-query");
  await browser.waitUntil(async () => box.isFocused(), {
    timeout: 10_000,
    timeoutMsg: "the palette did not take the keyboard when it opened",
  });
  await box.addValue("Project settings");
  await browser.waitUntil(
    async () =>
      browser.execute(
        () =>
          document
            .querySelector('[role="option"][aria-selected="true"] .palette-title')
            ?.textContent?.startsWith("Project settings") ?? false,
      ),
    { timeout: 10_000, timeoutMsg: "the palette did not offer Project settings…" },
  );
  await browser.keys(["Enter"]);
  await untilSettingsShows("Project settings… did not cover the window with Settings");
}

/**
 * **Sends ⌘, as the app menu sends it** (`settings-asked`, `lifecycle.rs`), to the window
 * `label` (the window the driver is in when none is given). The accelerator is a native menu's,
 * which a WebDriver keystroke never reaches; the core sends the event to the focused window
 * alone, so it is sent to one window here too, never to every window.
 */
export async function pressCommandComma(label?: string): Promise<void> {
  await browser.executeAsync((to: string | null, done: () => void) => {
    const events = window.__TAURI__.event;
    const sent = to === null ? events.emit("settings-asked") : events.emitTo(to, "settings-asked");
    void sent.then(done, done);
  }, label ?? null);
}

/**
 * **Shows Settings' `group` at `level`** (You, Project, Workspace or Persona), as a person picks
 * them: the level on its switcher, then the group in its list, until the group says it is the
 * one shown. Settings is open already ({@link openProjectSettings}).
 *
 * Each control is asked for by its role (CLAUDE.md): said outright, or the native element whose
 * implicit role it is and which says no other. The group shown says so with `aria-current`, read
 * as any value but `false`: Settings' groups moved onto the panel family's view nav, which says
 * `page` where the old list said `true` (#2930).
 */
export async function settingsAt(level: string, group: string): Promise<void> {
  await browser.execute((called: string) => {
    const radio = [
      ...document.querySelectorAll<HTMLElement>(
        '[role="radiogroup"][aria-label="Level"] [role="radio"], [role="radiogroup"][aria-label="Level"] input[type="radio"]:not([role])',
      ),
      // By the level, the first word of its label, which names what the level edits after it
      // (#9999).
    ].find(
      (one) =>
        (one.closest("label")?.textContent ?? one.textContent)?.trim().split(" ")[0] === called,
    );
    if (
      radio?.getAttribute("aria-checked") !== "true" &&
      !(radio as HTMLInputElement | undefined)?.checked
    )
      radio?.click();
  }, level);
  await browser.waitUntil(
    async () =>
      browser.execute((called: string) => {
        const button = [
          ...document.querySelectorAll<HTMLElement>(
            'nav[aria-label="Groups"] [role="button"], nav[aria-label="Groups"] button:not([role])',
          ),
          // By the page's name alone: a page with things waiting says how many after it (R46).
        ].find(
          (one) => (one.querySelector('[data-part="label"]') ?? one).textContent?.trim() === called,
        );
        button?.click();
        const current = button?.getAttribute("aria-current");
        return current !== null && current !== undefined && current !== "false";
      }, group),
    { timeout: 20_000, interval: 250, timeoutMsg: `Settings never showed ${level} › ${group}` },
  );
}
