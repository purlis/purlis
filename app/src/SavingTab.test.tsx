// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import { findStripNamed } from "./test-strips";
import type { LaidOut, PlaneSaving, RepoSaving } from "./bindings";
import { stripNamed } from "./test-strips";

/**
 * The save indicator and the Saving tab, from the window (charter-app#294): the title bar says
 * where the project in front's unsaved work sits, opens that project's Saving tab, and saves.
 * What the tab shows is `SavingView.test.tsx`'s.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

function standing(over: Partial<PlaneSaving> = {}): PlaneSaving {
  return {
    stage: "changed",
    changed: ["a.md"],
    ahead: 0,
    pr: null,
    request: "pull request",
    blocked: null,
    branch: "main",
    pushes: true,
    behind: 0,
    pushFailed: null,
    live: [],
    conflicts: [],
    conflictKeys: {},
    notice: null,
    mode: "push",
    modeFrom: "charter.toml",
    journal: [],
    ...over,
  };
}

/** The core, whose plane has one file unsaved until `save_plane` is asked. */
function core(): { saves: unknown[] } {
  const saves: unknown[] = [];
  mockIPC((cmd, args) => {
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    if (cmd === "chat_states") return [];
    if (cmd === "plane_sidebar")
      return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
    if (cmd === "plane_saving")
      return saves.length === 0 ? standing() : standing({ stage: "saved", changed: [] });
    if (cmd === "save_plane") {
      saves.push(args);
      return ["✓ Committed"];
    }
    return null;
  });
  return { saves };
}

describe("the save indicator, in the window", () => {
  it("says what is unsaved in the project in front, and opens its Saving tab once", async () => {
    core();
    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );

    const bar = screen.getByTestId("title-bar");
    await userEvent.click(await within(bar).findByRole("button", { name: "Saving: 1 changed" }));
    expect(await screen.findByTestId("saving-view")).toBeInTheDocument();
    const tabs = () =>
      within(stripNamed("Tabs"))
        .getAllByRole("tab")
        .filter((tab) => tab.textContent?.includes("Saving"));
    expect(tabs()).toHaveLength(1);

    await userEvent.click(within(bar).getByRole("button", { name: "Saving: 1 changed" }));
    expect(tabs()).toHaveLength(1);
  });

  it("saves the project in front from the bar, and says so once it is saved", async () => {
    const { saves } = core();
    render(<App />);

    const bar = screen.getByTestId("title-bar");
    await userEvent.click(await within(bar).findByRole("button", { name: "Save the project" }));

    await waitFor(() => expect(saves).toEqual([{ plane: PLANE, message: null }]));
    expect(await within(bar).findByRole("button", { name: "Saving: Saved" })).toBeTruthy();
  });
});

describe("the title bar's Update, in the window (#10789)", () => {
  it("shows its press at work until the update answers, and not on Save", async () => {
    let end: (said: unknown) => void = () => undefined;
    let asked = 0;
    mockIPC((cmd) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (["opened_chats", "chats_that_would_not_start", "running_sessions"].includes(cmd))
        return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
      if (cmd === "plane_saving") return standing({ behind: 2 });
      if (cmd === "update_project") {
        asked += 1;
        return new Promise((answer) => (end = answer));
      }
      return null;
    });
    render(<App />);
    const bar = within(screen.getByTestId("title-bar"));
    const update = await bar.findByRole("button", { name: /^Update: bring in 2/ });
    // By keyboard: with every box at 0 × 0 here, a click is also a press on a panel's resize handle.
    act(() => update.focus());
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(asked).toBe(1));
    await waitFor(() => expect(update.querySelector(".spinning")).not.toBeNull());
    expect(update).toHaveAttribute("aria-busy", "true");
    expect(update).toHaveFocus();
    const save = bar.getByRole("button", { name: "Save the project" });
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(save.querySelector(".spinning")).toBeNull();
    await userEvent.keyboard("{Enter}");
    expect(asked).toBe(1);

    act(() =>
      end({ outcome: "left", reason: "unsaved", said: "Left.", files: [], whole: true, lines: [] }),
    );
    await waitFor(() => expect(update).not.toHaveAttribute("aria-busy"));
    expect(update.querySelector(".spinning")).toBeNull();
    expect(save).not.toHaveAttribute("aria-disabled");
    expect(update).toHaveFocus();
  });
});

describe("the keyboard when the title bar's Save and Update go (#10977)", () => {
  /** The core whose plane has `before` to act on until `act` is asked, and nothing after. */
  function coreUntil(
    act: string,
    before: Partial<PlaneSaving>,
    answer: unknown,
    layout: LaidOut | null = null,
  ): { asked: () => number } {
    let done = false;
    let asked = 0;
    mockIPC((cmd) => {
      if (cmd === "reopened_layout") return layout;
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (["opened_chats", "chats_that_would_not_start", "running_sessions"].includes(cmd))
        return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
      if (cmd === "plane_saving")
        return done ? standing({ stage: "saved", changed: [] }) : standing(before);
      if (cmd === act) {
        done = true;
        asked += 1;
        return answer;
      }
      return null;
    });
    return { asked: () => asked };
  }

  it("goes from Save to the project's standing beside it once nothing is left to save", async () => {
    coreUntil("save_plane", {}, ["\u2713 Committed"]);
    render(<App />);
    const bar = within(screen.getByTestId("title-bar"));
    const save = await bar.findByRole("button", { name: "Save the project" });
    act(() => save.focus());
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(save).not.toBeInTheDocument());
    expect(bar.getByRole("button", { name: "Saving: Saved" })).toHaveFocus();
  });

  it("goes from Update to the project's standing beside it once nothing is left to bring in", async () => {
    coreUntil(
      "update_project",
      { stage: "saved", changed: [], behind: 2 },
      { outcome: "updated", said: "Updated.", files: [], whole: true, lines: [] },
    );
    render(<App />);
    const bar = within(screen.getByTestId("title-bar"));
    const update = await bar.findByRole("button", { name: /^Update: bring in 2/ });
    act(() => update.focus());
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(update).not.toBeInTheDocument());
    expect(bar.getByRole("button", { name: "Saving: Saved" })).toHaveFocus();
  });

  it("goes there from Update too while Saving is open in a tab window of its own", async () => {
    const elsewhere: LaidOut = {
      strip: null,
      tabs: [
        {
          workspace: null,
          pinned: false,
          window: 1,
          front: true,
          focused: "",
          tree: {
            kind: "view",
            view: {
              from: null,
              view: "saving",
              key: "",
              title: "Saving",
              workspace: null,
              at: 0,
              active: true,
              pinned: false,
            },
          },
        },
      ],
    };
    const { asked } = coreUntil(
      "update_project",
      { stage: "saved", changed: [], behind: 2 },
      { outcome: "updated", said: "Updated.", files: [], whole: true, lines: [] },
      elsewhere,
    );
    render(<App />);
    const bar = within(screen.getByTestId("title-bar"));
    const update = await bar.findByRole("button", { name: /^Update: bring in 2/ });
    // That window's tab is not this one's.
    expect(screen.queryByRole("tab", { name: "Saving" })).toBeNull();
    act(() => update.focus());
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(update).not.toBeInTheDocument());
    // This window opened its own Saving, which took the update, once.
    expect(asked()).toBe(1);
    expect(screen.getByRole("tab", { name: "Saving" })).toBeInTheDocument();
    expect(bar.getByRole("button", { name: "Saving: Saved" })).toHaveFocus();
  });

  it("stays where the person has gone meanwhile", async () => {
    coreUntil("save_plane", {}, ["\u2713 Committed"]);
    render(<App />);
    const bar = within(screen.getByTestId("title-bar"));
    const save = await bar.findByRole("button", { name: "Save the project" });
    act(() => save.focus());
    await userEvent.keyboard("{Enter}");
    const about = bar.getAllByRole("button").at(-1) as HTMLElement;
    act(() => about.focus());

    await waitFor(() => expect(save).not.toBeInTheDocument());
    expect(about).toHaveFocus();
  });
});

describe("the project rail (charter-app#302, #2915)", () => {
  it("marks a project with unsaved work, and not one with nothing left to save", async () => {
    core();
    render(<App />);
    const rail = await findStripNamed("Projects");
    const dot = () => rail.querySelector('[data-scope="rail"][data-part="unsaved"]');

    await waitFor(() => expect(dot()).not.toBeNull());
    // Its words say what is unsaved (#10005): its files here.
    expect(within(rail).getByRole("tab", { description: /uncommitted files/ })).toBeTruthy();

    // Saved from the bar: the dot goes with the work.
    await userEvent.click(
      await within(screen.getByTestId("title-bar")).findByRole("button", {
        name: "Save the project",
      }),
    );
    await waitFor(() => expect(dot()).toBeNull());
  });
});

describe("a blocked save's ways out, in the window (charter-app#295)", () => {
  it("opens a plain terminal in the plane from the Saving tab", async () => {
    const opened: unknown[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return { root: PLANE, personas: [], persona: null, unfiled: [], workspaces: [] };
      if (cmd === "plane_saving")
        return standing({ stage: "blocked", blocked: "conflict", conflicts: ["notes.md"] });
      if (cmd === "open_session") {
        opened.push(args);
        return 7;
      }
      return null;
    });
    render(<App />);
    const bar = screen.getByTestId("title-bar");
    await userEvent.click(
      await within(bar).findByRole("button", { name: "Saving: Blocked: conflict" }),
    );

    await userEvent.click(await screen.findByRole("button", { name: "Open terminal here" }));

    await waitFor(() =>
      expect(opened).toEqual([
        expect.objectContaining({
          plane: PLANE,
          program: null,
          args: [],
          cwd: PLANE,
          // A shell tab like any other (SI-5): one function opens both.
          name: expect.stringMatching(/^shell \d+$/),
        }),
      ]),
    );
  });
});

describe("the save indicator, with the workspace's repos (charter-app#299)", () => {
  function repo(over: Partial<RepoSaving> = {}): RepoSaving {
    return {
      name: "widget",
      mode: "pr",
      modeFrom: "default",
      autosave: false,
      stage: "changed",
      branch: "feature/x",
      changed: 2,
      held: 0,
      ahead: null,
      pr: null,
      request: "pull request",
      blocked: null,
      pushes: true,
      target: "main",
      ownBranch: false,
      ...over,
    };
  }

  /** The plane in `plane` on workspace `alpha`, whose one repo has two files unsaved; every
   *  save asked of the core is recorded. */
  function coreWithARepo(plane: PlaneSaving): { asked: string[] } {
    const asked: string[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "chat_states") return [];
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: [],
          persona: null,
          unfiled: [],
          workspaces: [
            {
              name: "alpha",
              path: `${PLANE}/workspaces/alpha`,
              vision: "",
              todos: [],
              chats: [],
              colour: null,
            },
          ],
        };
      if (cmd === "plane_saving")
        return asked.includes("save_plane") ? standing({ stage: "saved", changed: [] }) : plane;
      if (cmd === "workspace_saving") {
        expect((args as { workspace: string }).workspace).toBe("alpha");
        return [repo()];
      }
      if (cmd === "save_repo" || cmd === "save_plane") {
        asked.push(cmd);
        return ["✓ Committed"];
      }
      return null;
    });
    return { asked };
  }

  it("counts the repos in, but saves only the project from the bar (ADR 0051, amended 2026-09-25)", async () => {
    const { asked } = coreWithARepo(standing());
    render(<App />);

    const bar = screen.getByTestId("title-bar");
    await userEvent.click(await within(bar).findByRole("button", { name: "Save the project" }));

    await waitFor(() => expect(asked).toEqual(["save_plane"]));
    expect(await within(bar).findByRole("button", { name: "Saving: 1 repo changed" })).toBeTruthy();
    expect(asked).not.toContain("save_repo");
  });

  it("offers no save in the bar when only a repo has something to save", async () => {
    coreWithARepo(standing({ stage: "saved", changed: [] }));
    render(<App />);

    const bar = screen.getByTestId("title-bar");
    expect(await within(bar).findByRole("button", { name: "Saving: 1 repo changed" })).toBeTruthy();
    expect(within(bar).queryByRole("button", { name: /^Save / })).toBeNull();
  });
});
