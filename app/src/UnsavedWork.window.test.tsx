// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Every close that would lose a view's unsaved work asks first, through one registry**
 * (#3929, `unsavedWork.ts`): a view tab's close, a project's close and a quit, drawn in the
 * window with the core faked at its command boundary. What the view registers is put in the
 * registry directly, as any view does.
 */
import { StrictMode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import { closeFromTheRail, stripNamed } from "./test-strips";
import { SAVING_VIEW, type ViewRef } from "./tabs";
import type { OpenChat } from "./bindings";
import { aTabForEachChat } from "./laidOut.testkit";
import { keepUnsaved, unsavedNow, type UnsavedWork } from "./unsavedWork";

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

// The Saving tab stands for any view tab: what it draws is not what these tests are about.
// (Settings did until #10011, which made it no tab.)
vi.mock("./SavingView", async (actual) => ({
  ...(await actual<typeof import("./SavingView")>()),
  SavingView: () => <div data-testid="saving-tab">Saving</div>,
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

afterEach(() => {
  cleanup();
  clearMocks();
  for (const one of unsavedNow()) keepUnsaved(one.key, undefined);
});

declare global {
  interface Window {
    __TAURI_INTERNALS__: { runCallback: (id: number, payload: unknown) => void };
  }
}

const ONE = "/home/dev/one";

/** A chat open in a project, which a quit would end. */
const CHAT: OpenChat = {
  session: 1,
  name: "one.1",
  cwd: null,
  harness: null,
  in_front: true,
  resumed: null,
  fresh: null,
  profile: null,
  persona: null,
  unreported: null,
  card: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
};
const TWO = "/home/dev/two";

/** A core holding `restore`'s projects with `chats` open, recording each ask. */
function core(restore: string[], chats: Record<string, OpenChat[]> = {}) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  const listeners = new Map<string, number[]>();
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: given });
    if (cmd === "plugin:event|listen") {
      const { event, handler } = given as unknown as { event: string; handler: number };
      // Listening once the window has had the answer, as `listen`'s own promise is: a part
      // Strict Mode let go of is stopped by then, and not called (`here.ts`, #7909).
      setTimeout(() => listeners.set(event, [...(listeners.get(event) ?? []), handler]));
      return 1;
    }
    const plane = (given.plane as string | undefined) ?? "";
    if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
    if (cmd === "planes_to_restore")
      return { windows: [{ planes: restore, active: restore.length - 1 }], dropped: [] };
    if (cmd === "projects_handed") return null;
    if (cmd === "charter_windows") return ["main"];
    if (cmd === "open_plane") return { plane: given.path, ask: null };
    if (cmd === "plane_sidebar")
      return { root: plane, workspaces: [], personas: [], persona: null, unfiled: [] };
    if (cmd === "opened_chats") return chats[plane] ?? [];
    // Each project's chats have their tabs from its stored layout (#4758).
    if (cmd === "reopened_layout") return aTabForEachChat(chats[plane] ?? []);
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
    if (cmd === "extensions_on") return [];
    return null;
  });
  return {
    sent: (cmd: string) => asked.filter((one) => one.cmd === cmd).map((one) => one.args),
    listening: (event: string) => (listeners.get(event) ?? []).length > 0,
    /** What the core tells the window, as Tauri delivers it: to the listener registered last,
     *  as Strict Mode's first one was let go of (which the mock does not record). */
    fire: (event: string, payload: unknown) =>
      act(() => {
        const handler = (listeners.get(event) ?? []).at(-1);
        if (handler === undefined) throw new Error(`the window is not listening for ${event}`);
        window.__TAURI_INTERNALS__.runCallback(handler, { event, id: 1, payload });
      }),
  };
}

/** A view's unsaved work in `plane`, as the view registers it. */
function work(plane: string, view: ViewRef = SAVING_VIEW): UnsavedWork {
  const one: UnsavedWork = {
    key: `${plane}\u0000deploy`,
    plane,
    view,
    name: "deploy",
    save: vi.fn(() => Promise.resolve(undefined)),
    discard: vi.fn(() => keepUnsaved(one.key, undefined)),
    kind: "test",
    handOver: () => null,
  };
  keepUnsaved(one.key, one);
  return one;
}

const projectTabs = () =>
  within(stripNamed("Projects"))
    .getAllByRole("tab")
    .map((tab) => tab.getAttribute("aria-label"));

const question = () => screen.findByRole("alertdialog", { name: "Save your changes to deploy?" });

describe("a project's close, with a view's unsaved work in it", () => {
  it("asks about the work first: Keep editing keeps the project, Discard and leave closes it", async () => {
    const { sent } = core([ONE, TWO]);
    render(<App />);
    await waitFor(() => expect(projectTabs()).toEqual(["one", "two"]));
    const deploy = work(TWO);

    await closeFromTheRail("two");
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    expect(projectTabs()).toEqual(["one", "two"]);
    expect(sent("close_plane")).toEqual([]);
    expect(deploy.discard).not.toHaveBeenCalled();

    await closeFromTheRail("two");
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    // Nothing else to end: it closes at once.
    await vi.waitFor(() => expect(sent("close_plane")).toEqual([{ plane: TWO }]));
    expect(deploy.discard).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(projectTabs()).toEqual(["one"]));
  });

  it("is not asked about another project's work", async () => {
    const { sent } = core([ONE, TWO]);
    render(<App />);
    await waitFor(() => expect(projectTabs()).toEqual(["one", "two"]));
    const elsewhere = work(ONE);

    await closeFromTheRail("two");
    await vi.waitFor(() => expect(sent("close_plane")).toEqual([{ plane: TWO }]));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(unsavedNow()).toEqual([elsewhere]);
  });

  it("lets the work go with the project when the core let go of it", async () => {
    const { fire, listening } = core([ONE, TWO]);
    render(<App />);
    await waitFor(() => expect(projectTabs()).toEqual(["one", "two"]));
    await vi.waitFor(() => expect(listening("plane-closed")).toBe(true));
    const deploy = work(TWO);

    fire("plane-closed", { plane: TWO });

    await waitFor(() => expect(projectTabs()).toEqual(["one"]));
    expect(deploy.discard).toHaveBeenCalledOnce();
    expect(unsavedNow()).toEqual([]);
  });
});

describe("a quit, with a view's unsaved work in the window", () => {
  it("asks about the work first: Keep editing is a quit not taken, Save and leave quits", async () => {
    const { fire, listening, sent } = core([ONE]);
    render(<App />);
    await vi.waitFor(() => expect(listening("quit-asked")).toBe(true));
    const deploy = work(ONE);

    fire("quit-asked", null);
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    expect(sent("quit_cancelled")).toHaveLength(1);
    expect(sent("quit")).toEqual([]);

    fire("quit-asked", null);
    await userEvent.click(within(await question()).getByRole("button", { name: "Save and leave" }));
    expect(deploy.save).toHaveBeenCalledOnce();
    // Saved, and nothing else to end: it quits.
    await vi.waitFor(() => expect(sent("quit")).toHaveLength(1));
  });
});

describe("a close answered with Discard and leave, then not carried out", () => {
  it("loses nothing: a quit's warning cancelled keeps the work, asked again next time", async () => {
    const { fire, listening, sent } = core([ONE], { [ONE]: [CHAT] });
    render(<App />);
    await vi.waitFor(() => expect(listening("quit-asked")).toBe(true));
    await screen.findByRole("tab", { name: /one\.1/ });
    const deploy = work(ONE);

    fire("quit-asked", null);
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    // What the quit ends is asked next, and cancelled.
    const warning = await screen.findByRole("alertdialog");
    await userEvent.click(within(warning).getByRole("button", { name: "Cancel" }));
    expect(sent("quit")).toEqual([]);
    expect(deploy.discard).not.toHaveBeenCalled();
    expect(unsavedNow()).toEqual([deploy]);

    fire("quit-asked", null);
    expect(await question()).toBeInTheDocument();
  });
});

describe("a view tab's close, with its unsaved work", () => {
  it("asks about the work first, and closes the tab on a leave", async () => {
    core([ONE]);
    render(<App />);
    // The project in front first: Saving opens as its tab.
    await waitFor(() => expect(projectTabs()).toEqual(["one"]));
    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Saving…{Enter}");
    /** The view tabs on the strip, by their names. */
    const tabs = () =>
      within(stripNamed("Tabs"))
        .queryAllByRole("tab")
        .map((tab) => (tab.textContent ?? "").includes("Saving"));
    // Beside the empty tab every strip keeps (#4758).
    await waitFor(() => expect(tabs()).toEqual([false, true]));
    const deploy = work(ONE);

    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Close Saving{Enter}");
    await userEvent.click(within(await question()).getByRole("button", { name: "Keep editing" }));
    expect(tabs()).toEqual([false, true]);

    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Close Saving{Enter}");
    await userEvent.click(
      within(await question()).getByRole("button", { name: "Discard and leave" }),
    );
    expect(deploy.discard).toHaveBeenCalledOnce();
    // Saving is gone, and the empty tab stays (#4756).
    await vi.waitFor(() => expect(tabs()).toEqual([false]));
  });
});
