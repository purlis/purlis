// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, render, renderHook, waitFor } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PlaneId } from "./bindings";
import { emit } from "@tauri-apps/api/event";
import {
  drawWhatIsInForce,
  forgetExtensionThemes,
  THEME_FOLDERS_CHANGED,
  YOUR_THEME_CHOSEN,
} from "./Extensions";
import { ask, putBack, showWhileOn } from "./theme/hoverPreview";
import { PURLIS_LIGHT } from "./theme/handed.testkit";
import {
  BUILT_IN,
  CLASSIC,
  CLASSIC_THEME,
  DEFAULT_THEME,
  drawIn,
  inForce,
  onDrawn,
} from "./theme/theme";
import type { Theme } from "./theme/theme";
import { useWindowTheme, type WindowThemeAt } from "./windowTheme";

/**
 * **The theme the window draws as Settings comes and goes** (#10250): yours is drawn in the
 * commit that shows Settings, never the project's first, and a card's hover preview stays drawn
 * over what the window draws meanwhile.
 */

/** Themes of the person's own, none of them handed to the window. */
const MINE: Theme = { ...DEFAULT_THEME, name: "mine" };
const MINE_NEXT: Theme = { ...PURLIS_LIGHT, name: "mine next" };

const NONE_ON: ReadonlySet<string> = new Set();
const AT_WORK: WindowThemeAt = {
  inFront: "/p/one" as PlaneId,
  workspace: undefined,
  on: NONE_ON,
  unread: undefined,
  pick: CLASSIC,
  restoring: false,
  settingsShows: false,
};

/** What the core answers for the person alone, and how many times it was asked it. */
let mine: Theme;
let askedForMine: number;
/** Where the core watches the theme folders for this window: where it last asked what is in force
 *  (`themewatch.rs`), which `theme_in_force_at` leaves alone. */
let watched: unknown;

beforeEach(() => {
  forgetExtensionThemes();
  drawIn(DEFAULT_THEME);
  mine = MINE;
  askedForMine = 0;
  mockIPC(
    (cmd, args) => {
      if (cmd !== "theme_in_force" && cmd !== "theme_in_force_at") return null;
      const { at, pick } = args as { at: unknown; pick: string | null };
      if (at === null) askedForMine += 1;
      if (cmd === "theme_in_force") watched = at;
      const theme = at === null ? mine : pick === CLASSIC ? CLASSIC_THEME : PURLIS_LIGHT;
      return { theme, complaints: [], follows_system: false };
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  putBack();
  cleanup();
  clearMocks();
  forgetExtensionThemes();
  drawIn(DEFAULT_THEME);
});

/** Lets every answer out come in. */
const answered = () => act(() => new Promise<void>((done) => setTimeout(done, 10)));

/** The window at work in a project that picked Purlis Classic, its reads answered. */
async function atWork() {
  const window = renderHook((at: WindowThemeAt) => useWindowTheme(at), { initialProps: AT_WORK });
  await waitFor(() => expect(inForce().name).toBe(CLASSIC_THEME.name));
  await answered();
  return window;
}

describe("entering Settings", () => {
  it("draws your theme at once, before the core is asked again", async () => {
    const window = await atWork();

    window.rerender({ ...AT_WORK, settingsShows: true });

    // Nothing was awaited, so no answer has come in.
    expect(inForce().name).toBe("mine");
  });

  it("draws your theme as it is now, once it changed while you were at work", async () => {
    const window = await atWork();
    mine = MINE_NEXT;
    // What the window does as anything a theme is drawn from changes.
    await act(() => drawWhatIsInForce());
    await answered();

    window.rerender({ ...AT_WORK, settingsShows: true });

    expect(inForce().name).toBe("mine next");
  });

  it("draws your theme as you chose it in another window meanwhile", async () => {
    const window = await atWork();
    mine = MINE_NEXT;
    // What the window you chose it in tells every window (`themeGallery.tsx`).
    await act(() => emit(YOUR_THEME_CHOSEN, { from: "another" }));
    await answered();

    window.rerender({ ...AT_WORK, settingsShows: true });

    expect(inForce().name).toBe("mine next");
  });

  it("draws your theme as you saved it in its theme folder meanwhile", async () => {
    const window = await atWork();
    mine = MINE_NEXT;
    // What the core tells the window at a save in any level's themes, yours too (`themewatch.rs`).
    await act(() => emit(THEME_FOLDERS_CHANGED, { survey: false }));
    await answered();

    window.rerender({ ...AT_WORK, settingsShows: true });

    expect(inForce().name).toBe("mine next");
  });

  it("draws what the core says now over what was read before", async () => {
    const window = await atWork();
    mine = MINE_NEXT;

    window.rerender({ ...AT_WORK, settingsShows: true });

    await waitFor(() => expect(inForce().name).toBe("mine next"));
  });

  it("reads your theme ahead once, however often the project's pick changes", async () => {
    const window = await atWork();
    expect(askedForMine).toBe(1);

    window.rerender({ ...AT_WORK, pick: "team/other" });
    await answered();

    expect(askedForMine).toBe(1);
  });
});

describe("leaving Settings", () => {
  /** The window's hook, and after it what reads the theme in the same commit, before it is
   *  painted, as the project's tint drawn in a layout effect does. */
  function Window({ at, seen }: { at: WindowThemeAt; seen: string[] }) {
    return (
      <>
        <Hooked at={at} />
        <BeforePaint seen={seen} />
      </>
    );
  }
  function Hooked({ at }: { at: WindowThemeAt }) {
    useWindowTheme(at);
    return null;
  }
  function BeforePaint({ seen }: { seen: string[] }) {
    useLayoutEffect(() => {
      seen.push(inForce().name);
    });
    return null;
  }

  it("draws the project's theme before the commit that leaves is painted", async () => {
    const seen: string[] = [];
    const window = render(
      <Window at={{ ...AT_WORK, pick: "purlis-dark", settingsShows: true }} seen={seen} />,
    );
    await waitFor(() => expect(inForce().name).toBe("mine"));
    await answered();
    seen.length = 0;

    // A built-in the project picked is drawn at once, from what the window was handed.
    window.rerender(<Window at={{ ...AT_WORK, pick: "purlis-dark" }} seen={seen} />);

    expect(seen).toEqual([BUILT_IN["purlis-dark"].name]);
  });
});

describe("at work in a project", () => {
  it("your theme read ahead leaves the project's theme folders watched", async () => {
    await atWork();
    await act(() => drawWhatIsInForce());
    await answered();

    expect(askedForMine).toBe(2);
    expect(watched).toEqual({ plane: AT_WORK.inFront, workspace: null });
  });
});

describe("a card's hover preview while Settings shows", () => {
  /** Settings showing for the project, its answers in, and a card pointed at. */
  async function pointedAt() {
    const window = await atWork();
    window.rerender({ ...AT_WORK, settingsShows: true });
    await answered();
    showWhileOn(PURLIS_LIGHT, ask());
    return window;
  }

  it("stays drawn as the project's pick changes, and your theme is back once it ends", async () => {
    const window = await pointedAt();
    const drawn: string[] = [];
    const stop = onDrawn((theme) => drawn.push(theme.name));

    window.rerender({ ...AT_WORK, settingsShows: true, pick: "team/other" });
    await answered();

    // Not even for a moment: every terminal on screen is told each theme drawn.
    expect(drawn).toEqual([]);
    expect(inForce()).toBe(PURLIS_LIGHT);
    putBack();
    expect(inForce().name).toBe("mine");
    stop();
  });

  it("goes back to the theme you have by then", async () => {
    const window = await pointedAt();
    mine = { ...CLASSIC_THEME, name: "mine later" };

    window.rerender({ ...AT_WORK, settingsShows: true, pick: "team/other" });
    await answered();

    expect(inForce()).toBe(PURLIS_LIGHT);
    putBack();
    expect(inForce().name).toBe("mine later");
  });
});
