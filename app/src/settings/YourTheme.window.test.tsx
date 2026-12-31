// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { forgetExtensionThemes } from "../Extensions";
import { extensionsChanged, forgetExtensionsOn } from "../extensionsOn";
import { forgetProjectThemes } from "../projectTheme";
import { aWindow, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import {
  CLASSIC,
  CLASSIC_THEME,
  DEFAULT_THEME,
  inForce,
  property,
  sameTheme,
  tinted,
  type Token,
  WORKSPACE_COLOURS,
} from "../theme/theme";
import { aboutThisMachine, sayAboutThisMachine } from "../windowprefs";
import { forgetEntering } from "./entering";
import { forgetGroups } from "./links";
import { showSettings } from "./show";

/**
 * **Your theme over the window while Settings shows** (#10007, spec #9987 § Theme, story 27):
 * the whole window, title bar and rail included, is drawn in the You-level theme, so a project's
 * theme can never disguise a setting. Leaving Settings draws the project's again.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
  forgetExtensionThemes();
  forgetProjectThemes();
  forgetExtensionsOn();
});
afterEach(() => {
  cleanup();
  sayAboutThisMachine("extensions unread", undefined);
  clearMocks();
});

const FILE = (which: "shared" | "local") => ({
  which,
  file: which === "shared" ? "charter.toml" : "charter.local.toml",
  exists: which === "shared",
  text: "",
  refusals: [],
  parsed: true,
  fields: [],
});

/** A first project that picked Purlis Classic, the machine's own theme being purlis's default. */
const ANSWERS: Answers = {
  plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
  project_settings: () => ({ shared: FILE("shared"), local: FILE("local") }),
  project_theme_drawn: (given) => (given.plane === rootOf(0) ? CLASSIC : null),
};

const cover = () => screen.queryByRole("region", { name: "Settings" });
const drawn = (theme: typeof DEFAULT_THEME) => {
  const now = inForce();
  return now !== null && sameTheme(now, theme);
};

describe("while Settings shows", () => {
  it("the window is drawn in your theme, and the project's again once it is left", async () => {
    const { asked } = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, ANSWERS);
    await waitFor(() => expect(drawn(CLASSIC_THEME)).toBe(true));

    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());

    await waitFor(() => expect(drawn(DEFAULT_THEME)).toBe(true));

    fireEvent.click(within(cover() as HTMLElement).getByRole("button", { name: "Done" }));
    await settled(asked);
    expect(cover()).toBeNull();
    await waitFor(() => expect(drawn(CLASSIC_THEME)).toBe(true));
  }, 60_000);

  it("Settings is never drawn in the project's theme first (#10250)", async () => {
    const { asked } = await aWindow({ projects: 1, chats: 1, workspaces: 1 }, ANSWERS);
    await waitFor(() => expect(drawn(CLASSIC_THEME)).toBe(true));
    await settled(asked);

    act(() => showSettings({ level: "project", plane: rootOf(0) }));

    // The commit that draws Settings, with nothing awaited: no answer has come in.
    expect(cover()).not.toBeNull();
    expect(drawn(DEFAULT_THEME)).toBe(true);
  }, 60_000);

  it("a workspace's colour is taken off the window, and put back once it is left", async () => {
    const { asked } = await aWindow(
      { projects: 1, chats: 1, workspaces: 1, colour: WORKSPACE_COLOURS[0] },
      { ...ANSWERS, project_theme_drawn: () => null },
    );
    // A token the workspace's colour tints on the whole window, and changes.
    const colour = tinted(DEFAULT_THEME, WORKSPACE_COLOURS[0]).values;
    const changed = (DEFAULT_THEME.tint.window as readonly Token[]).find(
      (one) => colour[one] !== DEFAULT_THEME.values[one],
    );
    const token = property(changed as Token);
    const onTheWindow = () => document.documentElement.style.getPropertyValue(token);
    await waitFor(() => expect(onTheWindow()).not.toBe(""));
    const tintedHere = onTheWindow();

    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await waitFor(() => expect(onTheWindow()).not.toBe(tintedHere));

    fireEvent.click(within(cover() as HTMLElement).getByRole("button", { name: "Done" }));
    await settled(asked);
    await waitFor(() => expect(onTheWindow()).toBe(tintedHere));
  }, 60_000);

  it("why the project's extensions were not read is still said, until they are read", async () => {
    let refused = true;
    const { asked } = await aWindow(
      { projects: 1, chats: 1, workspaces: 1 },
      {
        ...ANSWERS,
        extensions_on: () => {
          if (refused) throw new Error("the record is unreadable");
          return [];
        },
      },
    );
    const unread = () => aboutThisMachine().filter((one) => one.subject === "extensions unread");
    // Asked once more before the window says so.
    await waitFor(() => expect(unread()).toHaveLength(1), { timeout: 5_000 });
    const said = unread()[0];
    expect(said.readAgain).toBe(rootOf(0));

    act(() => showSettings({ level: "project", plane: rootOf(0) }));
    await settled(asked);
    await waitFor(() => expect(cover()).not.toBeNull());
    await waitFor(() => expect(drawn(DEFAULT_THEME)).toBe(true));

    // The same line, with its Read again: Settings is where the person puts it right.
    expect(unread()).toEqual([said]);

    refused = false;
    act(() => extensionsChanged(rootOf(0)));
    await settled(asked);
    await waitFor(() => expect(unread()).toEqual([]));
    expect(cover()).not.toBeNull();
    expect(drawn(DEFAULT_THEME)).toBe(true);
  }, 60_000);
});
