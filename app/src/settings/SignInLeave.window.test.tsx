// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import type { PlaneSaving, PoolProfileRow, PoolRow } from "../bindings";
import { aWindow, rootOf, settled, type Answers } from "../projectSwitch.testkit";
import { forgetRailMode } from "../railMode";
import { keepUnsaved, unsavedNow } from "../unsavedWork";
import { forgetEntering } from "./entering";
import { levelRadio, levelShown } from "./levels.testkit";
import { forgetGroups } from "./links";
import { leaveSettingsFor } from "./leaving";
import { forgetRetries } from "./retry";
import { showSettings } from "./show";

/**
 * **Leaving Settings while a pool's inline sign-in runs asks first** (#10005, spec #9987 story
 * 65): the sign-in is unsaved work while it runs, so Done, Esc, ⌘, and every way out ask before
 * it is ended; Keep editing keeps Settings and the sign-in, Discard and leave ends it: cancelled,
 * never handed over to finish, which is for a strip that goes without the person ending it
 * (#10170). The window drawn whole, the core faked at its command boundary.
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1} aria-label={`chat ${session}`} />
  ),
}));

beforeEach(() => {
  forgetEntering();
  forgetGroups();
  forgetRetries();
});
afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
  for (const one of unsavedNow()) keepUnsaved(one.key, undefined);
});

const LIMITS = { cpus: "2", memory_mib: 4096, processes: 1024, tmp_mib: 1024 };
const POOL: PoolRow = {
  name: "builds",
  image: `ghcr.io/purlis/purlis-runner@sha256:${"0".repeat(64)}`,
  limits: { ...LIMITS },
  suspend_after: "24h",
};
const WORK: PoolProfileRow = {
  name: "work",
  kind: "claude",
  harness: "Claude Code",
  standing: "signed-out",
  not_kept: null,
  limit: null,
  plans: [],
};

/** A machine with one pool whose runner keeps the profile `work`, its sign-in never ending. */
function answers(sent: string[]): Answers {
  const file = (which: "shared" | "local", name: string) => ({
    which,
    file: name,
    exists: false,
    text: "",
    refusals: [],
    parsed: true,
    fields: [],
  });
  return {
    plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
    project_settings: () => ({
      shared: file("shared", "charter.toml"),
      local: file("local", "charter.local.toml"),
    }),
    docker_pools: () => ({
      pools: [structuredClone(POOL)],
      defaults: { ...LIMITS },
      suspend_after: "24h",
      frames: 15,
      width: 1280,
      clusters: [],
    }),
    pool_profiles: () => ({ kept: [structuredClone(WORK)], addable: [] }),
    pool_sign_in_start: () => 7,
    // The runner says nothing more: the sign-in runs until it is ended.
    pool_sign_in_next: () => new Promise(() => undefined),
    pool_sign_in_cancel: () => {
      sent.push("pool_sign_in_cancel");
      return null;
    },
    // Handed over: the strip went without the person ending it, and the core follows it (#10170).
    pool_sign_in_leave: () => {
      sent.push("pool_sign_in_leave");
      return null;
    },
  };
}

/** A project with one file unsaved and two commits to bring in. */
const BEHIND: PlaneSaving = {
  stage: "changed",
  changed: ["a.md"],
  ahead: 0,
  pr: null,
  request: "pull request",
  blocked: null,
  branch: "main",
  pushes: true,
  behind: 2,
  pushFailed: null,
  live: [],
  conflicts: [],
  conflictKeys: {},
  notice: null,
  mode: "push",
  modeFrom: "charter.toml",
  journal: [],
};

const SHAPE = { projects: 1, chats: 1, workspaces: 1 };

const cover = () => screen.queryByRole("region", { name: "Settings" });
const covering = () => {
  const found = cover();
  if (found === null) throw new Error("Settings is not shown");
  return found;
};
const question = () =>
  screen.findByRole("alertdialog", { name: "Leave and end the sign-in of work on pool builds?" });
const done = () => fireEvent.click(within(covering()).getByRole("button", { name: "Done" }));

/** Settings at You's Pools, with work's sign-in on builds running. */
async function signingIn(asked: Parameters<typeof settled>[0]) {
  act(() => showSettings({ level: "you", plane: rootOf(0) }));
  await settled(asked);
  await signIn();
}

/** Under Settings at You: starts work's sign-in on builds. */
async function signIn() {
  await userEvent.click(within(covering()).getByRole("button", { name: "Pools" }));
  await userEvent.click(await within(covering()).findByRole("tab", { name: "Profiles" }));
  await userEvent.click(
    await within(covering()).findByRole("button", { name: "Sign in: work on pool builds" }),
  );
  await within(covering()).findByRole("group", { name: "Signing work in on builds" });
}

describe("leaving Settings while a pool's sign-in runs", () => {
  it("asks first: Keep editing keeps Settings and the sign-in", async () => {
    const sent: string[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await signingIn(asked);

    done();
    const asking = await question();
    expect(
      within(asking)
        .getAllByRole("button")
        .map((one) => one.textContent),
    ).toEqual(["Keep editing", "Discard and leave"]);
    await userEvent.click(within(asking).getByRole("button", { name: "Keep editing" }));
    await settled(asked);

    expect(cover()).not.toBeNull();
    expect(
      within(covering()).getByRole("group", { name: "Signing work in on builds" }),
    ).toBeInTheDocument();
    expect(sent).toEqual([]);
  }, 60_000);

  it("Discard and leave closes Settings and ends the sign-in", async () => {
    const sent: string[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await signingIn(asked);

    done();
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    await settled(asked);

    expect(cover()).toBeNull();
    await waitFor(() => expect(sent).toEqual(["pool_sign_in_cancel"]));
    expect(unsavedNow()).toEqual([]);
  }, 60_000);

  it("asks before an ask that leaves (the hand, Back), which runs only once it is answered", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await signingIn(asked);
    const go = vi.fn();

    act(() => leaveSettingsFor({ plane: rootOf(0), go }));
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);
    expect(go).not.toHaveBeenCalled();
    expect(cover()).not.toBeNull();

    act(() => leaveSettingsFor({ plane: rootOf(0), go }));
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    await settled(asked);
    expect(cover()).toBeNull();
    await waitFor(() => expect(go).toHaveBeenCalledOnce());
  }, 60_000);

  it("asks on Esc too", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    await signingIn(asked);
    // The keyboard on Settings' heading, outside the strip's terminal, which keeps Esc.
    within(covering()).getByRole("heading", { name: "Settings" }).focus();

    await userEvent.keyboard("{Escape}");

    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);
    expect(cover()).not.toBeNull();
  }, 60_000);

  it("asks on ⌘, too", async () => {
    const { asked, say } = await aWindow(SHAPE, answers([]));
    await signingIn(asked);

    await say("settings-asked");

    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);
    expect(cover()).not.toBeNull();
  }, 60_000);
});

describe("Back to the chat while a pool's sign-in runs", () => {
  it("offers no Try again where the question is answered Keep editing", async () => {
    const { asked } = await aWindow(SHAPE, answers([]));
    act(() =>
      showSettings({ level: "you", plane: rootOf(0), origin: { plane: rootOf(0), chat: 1 } }),
    );
    await settled(asked);
    await signIn();

    await userEvent.click(within(covering()).getByRole("button", { name: /^Back to / }));
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);
    // Left by Done, not by Back: the chat is not asked to try anything again.
    done();
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    await settled(asked);

    expect(cover()).toBeNull();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
  }, 60_000);
});

describe("the title bar's Update while a pool's sign-in runs (#10789)", () => {
  it("asks for nothing where the question is answered Keep editing, then or later", async () => {
    let ran = 0;
    const { asked } = await aWindow(SHAPE, {
      ...answers([]),
      plane_saving: () => BEHIND,
      update_project: () => {
        ran += 1;
        return new Promise(() => undefined);
      },
    });
    await signingIn(asked);
    const bar = within(screen.getByTestId("title-bar"));
    const update = await bar.findByRole("button", { name: /^Update: bring in 2/ });

    await userEvent.click(update);
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);
    expect(cover()).not.toBeNull();
    expect(update).not.toHaveAttribute("aria-busy");
    expect(bar.getByRole("button", { name: "Save the project" })).not.toHaveAttribute(
      "aria-disabled",
    );

    // Saving opened later, for itself: the Update that was turned down does not run then.
    await userEvent.click(bar.getByRole("button", { name: /^Saving: / }));
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    await settled(asked);
    expect(cover()).toBeNull();
    await screen.findByRole("button", { name: "Save, then update" });
    expect(ran).toBe(0);

    // Pressed there, it runs, and the bar says so.
    await userEvent.click(update);
    await waitFor(() => expect(ran).toBe(1));
    expect(update).toHaveAttribute("aria-busy", "true");
  }, 60_000);
});

describe("moving around inside Settings while a pool's sign-in runs", () => {
  const strip = () =>
    within(covering()).queryByRole("group", { name: "Signing work in on builds" });

  it("keeps it through another level and back, and leaving still asks", async () => {
    const sent: string[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await signingIn(asked);

    await userEvent.click(levelRadio("project", covering()));
    await waitFor(() => expect(levelShown(covering())).toBe("project"));
    await settled(asked);
    expect(strip()).toBeNull();
    expect(sent).toEqual([]);
    // Out of sight it still runs, so leaving from here asks about it.
    done();
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    await settled(asked);

    await userEvent.click(levelRadio("you", covering()));
    await settled(asked);
    await waitFor(() => expect(strip()).toBeInTheDocument());
    expect(sent).toEqual([]);

    // Its own Cancel still ends it, and nothing is asked about after.
    await userEvent.click(within(strip() as HTMLElement).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(sent).toEqual(["pool_sign_in_cancel"]));
    expect(strip()).toBeNull();
    expect(unsavedNow()).toEqual([]);
  }, 60_000);

  it("Discard and leave from another level ends it", async () => {
    const sent: string[] = [];
    const { asked } = await aWindow(SHAPE, answers(sent));
    await signingIn(asked);
    await userEvent.click(levelRadio("project", covering()));
    await settled(asked);

    done();
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    await settled(asked);

    expect(cover()).toBeNull();
    await waitFor(() => expect(sent).toEqual(["pool_sign_in_cancel"]));
    expect(unsavedNow()).toEqual([]);
  }, 60_000);
});
