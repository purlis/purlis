// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { menuNames, menuRow, openSubmenus, pressMenuPath } from "./menus.testkit";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { FinishedTask, Moved, OpenChat } from "./bindings";
import type { State } from "./chatState";
import { cascadeOf, drawnWith, type Drawn } from "./cascade.testkit";
import { card, cardOf as cardOfRow, facts, theCard } from "./chatCard.testkit";
import { CARD_DELAY_MS, CARD_LEAVE_MS, CARD_SKIP_MS } from "./ChatsSection";
import { forgetThisLaunch } from "./regions";
import { aTabForEachChat } from "./laidOut.testkit";
import { GLOBAL } from "./windowprefs";
import type { ChatMarkProps } from "./ui/chat-mark/ChatMark";
import { goToWorkspace, rowSays, stripNamed } from "./test-strips";
import { tipOf } from "./ui/tooltip/tooltip.testkit";
import { heard } from "./frame.testkit";
import { aBatchOf } from "./chatEvents.testkit";
import { CHAT_EVENTS } from "./chatEvents";
import { CHANGE, FIRST_LINE } from "./QuizBand";
import { CLOSE_QUIZ } from "./TaskQuiz";
import { findTree, heard as heardOf, rowAround, rowsOf } from "./ui/tree/tree.testkit";
import { CHAT_STATE_SAID } from "./shownState";
import { focusIsNotTheKeyboards } from "./focusVisible.testkit";

/** Updates, opened from the right bar (#5644): the updates the Inbox listed after its asks. */
async function showUpdates() {
  await userEvent.click(
    within(screen.getByRole("tablist", { name: "Attention" })).getByRole("tab", {
      name: /^Updates\b/,
    }),
  );
  return screen.findByRole("tabpanel", { name: "Updates" });
}

/**
 * **The Chats section, against the whole window** (#1447): every running chat of the project
 * in one tree in the left region, nested by which chat started which. A handoff has a tab; a
 * task is listed with none of its own, under the chat that asked for it, and its row shows it in
 * a pane (#1486, #4757, and `TaskInTab.window.test.tsx` for what that tab then says).
 *
 * Nothing starts a task chat yet, so the ones here are the core's answer as a fixture: a chat
 * whose `from` says `task: true` and `tab: false`. The record that says so is `reopen.rs`'s
 * and `chats.rs`'s.
 */

const drawn = vi.hoisted(() => ({ marks: [] as (string | undefined)[] }));

vi.mock("./ui/chat-mark/ChatMark", async (original) => {
  const real = await original<typeof import("./ui/chat-mark/ChatMark")>();
  return {
    ...real,
    ChatMark: (props: ChatMarkProps) => {
      if (props.word !== undefined) drawn.marks.push(props.word);
      return <real.ChatMark {...props} />;
    },
  };
});

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

/** The tab in front, by its session's name. */
const frontTab = () =>
  within(stripNamed("Tabs"))
    .getAllByRole("tab")
    .filter((tab) => tab.getAttribute("aria-selected") === "true")
    .map((tab) => tab.querySelector(".tab-name")?.textContent);

declare global {
  interface Window {
    __TAURI_INTERNALS__: { runCallback: (id: number, payload: unknown) => void };
  }
}

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";

type Lineage = NonNullable<OpenChat["from"]>;

/** A chat working in `workspace`, as the core lists it. */
function chat(
  session: number,
  workspace: string,
  more: Partial<OpenChat> = {},
): OpenChat & { workspace: string } {
  return {
    session,
    name: String(session),
    cwd: `${PLANE}/workspaces/${workspace}`,
    harness: "claude",
    in_front: session === 1,
    resumed: null,
    fresh: null,
    profile: null,
    persona: "steward",
    unreported: null,
    card: null,
    guessed: null,
    pinned: false,
    label: null,
    from: null,
    ...more,
    workspace,
  };
}

/** Started by chat `asker`, which the operator saw as `name` in `workspace`. */
function by(
  asker: number,
  mode: "handoff" | "task",
  name = `steward ${asker}`,
  workspace = "alpha",
): Lineage {
  return {
    chat: asker,
    name,
    workspace,
    task: mode === "task",
    tab: mode === "handoff",
    reported: false,
    unreported: false,
  };
}

/** A fixture's chat as the core sends it: the workspace is where it is filed, not a field. */
function asListed(one: OpenChat & { workspace: string }): OpenChat {
  const sent: OpenChat & { workspace?: string } = { ...one };
  delete sent.workspace;
  return sent;
}

type Asked = { cmd: string; args: Record<string, unknown> };

/** What the pretend core says chats used (#1500): task 3 reported, every other none yet. */
function usedFor(a: Record<string, unknown>) {
  return {
    chats: ((a.chats as number[]) ?? []).map((session) =>
      session === 3
        ? { session, tokens: "12k in, 3k out", unsaid: null }
        : { session, tokens: null, unsaid: "not_yet" },
    ),
    finished: [],
    total: null,
  };
}

/**
 * The core, holding `open` chats in two workspaces. It answers `open_chat_tab` the way the
 * record does: the chat has a tab from then on, so a second window on it draws one.
 */
function core(open: (OpenChat & { workspace: string })[], finished: FinishedTask[] = []) {
  const asked: Asked[] = [];
  /** Every tab as the window last said it (`window_layout`, #4751): a reload is answered it.
   *  At the launch, a tab for each chat the record kept a tab for, on its workspace's strip, as
   *  the stored layout keeps them (#4758): every session, and a task or handoff that has one. */
  let laidOut: unknown = aTabForEachChat(
    open.filter((one) => one.from == null || one.from.tab),
    (session) => open.find((one) => one.session === session)?.workspace ?? null,
  );
  const listeners = new Map<string, number>();
  /** Every listener of an event: `plane-changed` has one per answer the window reads. */
  const everyListener = new Map<string, number[]>();
  const now = () => open.map(asListed);
  /** The queue the core said last: what its asks registry says waits on a reply (#1690). */
  let queued: number[] = [];
  /** The task questions the registry lists (#4564): with their asking chat, and reached you. */
  let withAsker: { session: number; asker: string; since: number }[] = [];
  let reachedYou: { session: number; since: number }[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: a });
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      listeners.set(event, handler);
      everyListener.set(event, [...(everyListener.get(event) ?? []), handler]);
      return 1;
    }
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "asks_waiting")
      return {
        plane: PLANE,
        asks: queued
          .map((session) => {
            const one = open.find((chat) => chat.session === session);
            return {
              session,
              ask: `question:${session}`,
              says: "Waiting on your reply",
              options: [],
              source: "question",
              chain: [one?.label ?? one?.name ?? `chat ${session}`],
              answer: { via: "in-its-pane" },
            };
          })
          .concat(
            reachedYou.map(({ session, since }) => ({
              session,
              ask: `task-question:${session}:1`,
              says: "Which host?",
              options: [],
              source: "task-question",
              chain: [`chat ${session}`],
              answer: { via: "task-question", why: "passed-on", from: "steward 1", note: null },
              since,
            })) as never[],
          ),
        with_asking_chat: withAsker,
      };
    if (cmd === "opened_chats") return now();
    if (cmd === "finished_tasks") return [...finished];
    // Both workspaces on the strip, so a test can focus either (#1655).
    if (cmd === "plane_pins") return { project: false, workspaces: ["alpha", "beta"], missing: [] };
    if (cmd === "open_chat_tab") {
      const one = open.find((chat) => chat.session === a.session);
      if (one?.from) one.from = { ...one.from, tab: true };
      return null;
    }
    if (cmd === "window_layout") {
      // The core keeps every tab as the window last said it (#4751), and a reload asks for it.
      laidOut = a.layout;
      return null;
    }
    if (cmd === "reopened_layout") return laidOut;
    if (cmd === "stopping_chats") return [];
    // Stop all tasks (#1498): the tasks at work below the session, deepest first.
    if (cmd === "all_tasks_ending") return { name: `steward ${String(a.session)}`, tasks: [3, 2] };
    if (cmd === "stop_all_tasks") return (a.tasks as number[]).length;
    if (cmd === "plane_sidebar")
      return {
        root: PLANE,
        personas: ["steward", "devops"],
        persona: "steward",
        unfiled: [],
        workspaces: ["alpha", "beta"].map((name) => ({
          name,
          path: `${PLANE}/workspaces/${name}`,
          vision: "",
          todos: [],
          colour: null,
          live: false,
          chats: open.filter((chat) => chat.workspace === name).map(asListed),
        })),
      };
    if (cmd === "workspace_panels")
      return {
        workspace: a.workspace,
        repos: [],
        paths: {},
        absent: [],
        refused: [],
        todos: [],
        todos_refused: null,
        personas: ["steward", "devops"],
        persona: "steward",
      };
    if (cmd === "workspace_repos")
      return { workspace: a.workspace, repos: [], cache_refused: null };
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    if (cmd === "alerts_everywhere") return [{ plane: PLANE, alerts: [], stopped: null }];
    if (cmd === "tasks_used") return usedFor(a);
    return null;
  });
  return {
    asked,
    /**
     * **The core says how one of its chats stands has changed** (#1484): `change` is made to
     * what it holds, and it says the sidebar's answer moved, as it does when a task's question
     * opens or is answered and when a report lands (`Held::rows_changed`). The window reads
     * the sidebar again; nothing else tells it.
     */
    rowsChange: async (session: number, change: (from: Lineage) => Lineage) => {
      const one = open.find((chat) => chat.session === session);
      if (one?.from == null) throw new Error(`chat ${session} was started by no chat`);
      one.from = change(one.from);
      const handlers = everyListener.get("plane-changed") ?? [];
      if (handlers.length === 0) throw new Error("the window is not listening for changes");
      await act(async () => {
        for (const handler of handlers)
          window.__TAURI_INTERNALS__.runCallback(handler, {
            event: "plane-changed",
            id: 1,
            payload: {
              plane: PLANE,
              changes: [{ kind: "chats", workspace: null, persona: null, path: "" }],
              answers: [{ answer: "sidebar" }],
            },
          });
        await Promise.resolve();
      });
    },
    /**
     * **The asks registry lists task `session`'s question where it now stands** (#4564):
     * `with` its asking chat, `reached` the person, or `gone`, asked or reached `since`
     * (seconds since 1970). It says its asks changed, as the core does.
     */
    question: async (
      session: number,
      standing: "with" | "reached" | "gone",
      since = Math.floor(Date.now() / 1000),
    ) => {
      withAsker = withAsker.filter((one) => one.session !== session);
      reachedYou = reachedYou.filter((one) => one.session !== session);
      if (standing === "with") withAsker.push({ session, asker: "steward 1", since });
      if (standing === "reached") reachedYou.push({ session, since });
      await act(async () => {
        for (const one of everyListener.get("asks-changed") ?? [])
          window.__TAURI_INTERNALS__.runCallback(one, {
            event: "asks-changed",
            id: 1,
            payload: { plane: PLANE },
          });
        await new Promise((done) => setTimeout(done, 80));
      });
    },
    /** The core says a chat another chat started has arrived. */
    arrive: (one: OpenChat & { workspace: string }) => {
      const handler = listeners.get("handoff-arrived");
      if (handler === undefined) throw new Error("the window is not listening for arrivals");
      act(() => {
        window.__TAURI_INTERNALS__.runCallback(handler, {
          event: "handoff-arrived",
          id: 1,
          payload: {
            plane: PLANE,
            session: one.session,
            name: one.name,
            label: one.label,
            from: one.from,
            workspace: one.workspace,
            persona: one.persona,
            harness: one.harness,
          },
        });
      });
    },
    /** The core says chat `session`'s stop is at `phase`. One that has ended is gone from
     *  what the core lists, as it is from the core. */
    stop: (session: number, phase: "stopping" | "stopped") => {
      const handler = listeners.get("chat-stop");
      if (handler === undefined) throw new Error("the window is not listening for stops");
      if (phase === "stopped")
        open.splice(
          open.findIndex((chat) => chat.session === session),
          1,
        );
      act(() => {
        window.__TAURI_INTERNALS__.runCallback(handler, {
          event: "chat-stop",
          id: 1,
          payload: { plane: PLANE, session, phase },
        });
      });
    },
    /** The core says chat `session` moved to `state`. */
    move: (
      session: number,
      state: State,
      at: number,
      queue: number[] = [],
      children: Moved["children"] = [],
      needs: Moved["needs"] = null,
      reports: string[] = [],
      stopped: Moved["stopped"] = null,
    ) => {
      const handlers = everyListener.get(CHAT_EVENTS) ?? [];
      if (handlers.length === 0) throw new Error("the window is not listening for moves");
      queued = queue;
      const moved: Moved = {
        plane: PLANE,
        session,
        state,
        needs_you: queue.includes(session),
        queue,
        moved_at: at,
        sequence: at,
        reports,
        refusals: [],
        children,
        needs,
        stopped,
      };
      // To every listener, as the core's event reaches every one: the asks registry reads its
      // list again on a move too, and which of the two listened last is a race (#1695).
      act(() => {
        for (const one of handlers)
          heard(one, { event: CHAT_EVENTS, id: 1, payload: aBatchOf("moved", moved) });
      });
    },
  };
}

const section = () => findTree("Chats of this project");

/** The tree family's sheet, in the `components` layer above `App.css` (#2911, #3198). */
const components = cascadeOf("ui/tree/tree.css");

/** What the window draws `element` with: the components layer's declaration where it has one,
 *  since that layer is above `App.css`'s whatever the specificity, and `App.css`'s where not. */
const drawnAs = (element: Element, property: string, state: Drawn = {}) =>
  components(element, property, state) ?? drawnWith(element, property, state);

/** Each row of the section as `level name`, top to bottom. */
const shape = (tree: HTMLElement) =>
  rowsOf(tree).map(
    (row) => `${row.getAttribute("aria-level")} ${row.querySelector(".session")?.textContent}`,
  );

const row = (tree: HTMLElement, name: string) => {
  const found = rowsOf(tree).find((one) => one.querySelector(".session")?.textContent === name);
  if (found === undefined) throw new Error(`no row is named ${name}`);
  return found;
};

/** What a row says its chat is doing: the word a person reads on it, and its mark's shape. */
/** Each Chat state's shape, as the mark draws it (#6012). */
const GLYPH: Readonly<Record<string, string>> = Object.fromEntries(
  Object.entries(CHAT_STATE_SAID).map(([state, { shape }]) => [state, shape]),
);
const says = (on: HTMLElement) => {
  const mark = on.querySelector('[data-scope="chat-mark"][data-part="root"]');
  const word = on.querySelector('[data-scope="chat-mark"][data-part="word"]');
  return {
    word: (word ?? on.querySelector(".shown-state .word"))?.textContent,
    shape:
      mark === null
        ? on.querySelector(".shown-state .shape")?.getAttribute("data-shape")
        : GLYPH[mark.getAttribute("data-variant") ?? ""],
  };
};

/** What a task's row says its question waits on, and for how long (#4564), or nothing. */
const waitsOn = (on: HTMLElement) => on.querySelector(".question-waits")?.textContent ?? null;

/** What row `name`'s card says (#1675). */
const cardOf = (tree: HTMLElement, name: string) => cardOfRow(row(tree, name));

const strip = () => stripNamed("Tabs");
const tabNames = () =>
  within(strip())
    .queryAllByRole("tab")
    .map((tab) => tab.querySelector(".tab-name")?.textContent);

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
});
afterEach(() => {
  cleanup();
  clearMocks();
  drawn.marks.length = 0;
  Reflect.deleteProperty(globalThis, GLOBAL);
});

/** What the title bar's ⌄ says of `workspace` (#2916): its name, and what waits in it. */
const countsOn = (workspace: string) => rowSays(workspace);

describe("the Chats section", () => {
  it("lists every running chat of the project as a tree of which chat started which", async () => {
    core([
      chat(1, "alpha"),
      chat(2, "alpha", { from: by(1, "task"), label: "drop commons" }),
      chat(3, "alpha", { from: by(2, "task", "drop commons") }),
      chat(4, "beta", { persona: "devops" }),
    ]);
    render(<App />);
    const tree = await section();
    // Every workspace's, which the list shows on the person's word (#1655).
    await userEvent.click(await screen.findByRole("radio", { name: "All" }));

    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "3 steward 3", "1 devops 4"]),
    );
    // Each row says who runs it and what it is doing, and its card says where (#1675).
    const first = row(tree, "steward 1");
    expect(first.querySelector('[data-persona="steward"]')?.getAttribute("data-initials")).toBe(
      "ST",
    );
    expect(within(first).getByText("running (no detail from claude)")).toBeTruthy();
    expect((await cardOf(tree, "steward 1")).facts.Workspace).toBe("alpha");
    expect((await cardOf(tree, "devops 4")).facts.Workspace).toBe("beta");
  });
  it("nests a chat that works in another workspace under the chat that asked, and names its workspace", async () => {
    core([chat(1, "alpha"), chat(2, "beta", { persona: "devops", from: by(1, "task") })]);
    render(<App />);
    const tree = await section();

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2"]));
    expect((await cardOf(tree, "devops 2")).facts.Workspace).toBe("beta");

    expect(screen.queryByRole("list", { name: /started in other workspaces/ })).toBeNull();
  });

  it("draws a chat handed off in the same workspace by its own row, with no badge", async () => {
    core([chat(1, "alpha"), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    // A handoff is a row of its own at the top (#1492).
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 2"]));

    expect(screen.queryByRole("list", { name: /started in other workspaces/ })).toBeNull();
  });

  it("leaves a chat whose parent has closed at the top, saying where it came from", async () => {
    // Chat 7 handed off and was closed since; what it started is still running.
    core([
      chat(1, "alpha"),
      chat(8, "alpha", { from: by(7, "handoff", "release notes") }),
      chat(9, "beta", { from: by(8, "task", "steward 8") }),
    ]);
    render(<App />);
    const tree = await section();

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 8", "2 steward 9"]));
    expect((await cardOf(tree, "steward 8")).text).toContain("from release notes");
    // A chat drawn under its parent needs no note: the nesting says it.
    expect((await cardOf(tree, "steward 9")).text).not.toContain("from steward 8");
  });

  it("says a task whose asking chat has closed was asked by that chat, closed", async () => {
    // V100-64 (#1513): a task works on after the chat that asked closed, at the top.
    core([chat(1, "alpha"), chat(8, "alpha", { from: by(7, "task", "steward 7") })]);
    render(<App />);
    const tree = await section();

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 8"]));
    expect((await cardOf(tree, "steward 8")).text).toContain("asked by steward 7 (closed)");
  });

  it("says on the asking chat's row how many of its dispatches wait on memory (#1617)", async () => {
    core([
      chat(1, "alpha", { waiting_on_memory: 1 }),
      chat(2, "alpha", { from: by(1, "task"), label: "drop commons" }),
      chat(4, "beta", { persona: "devops", waiting_on_memory: 3 }),
    ]);
    render(<App />);
    const tree = await section();
    await userEvent.click(await screen.findByRole("radio", { name: "All" }));
    await waitFor(() => expect(shape(tree)).toHaveLength(3));

    const one = await screen.findByTestId("on-memory-1");
    expect(one.textContent).toBe("1 dispatch waits on memory");
    // Where they are named, on the line's hover.
    expect(tipOf(one)).toContain("The Dispatches tab lists them under Not started.");
    expect((await screen.findByTestId("on-memory-4")).textContent).toBe(
      "3 dispatches wait on memory",
    );
    // A chat none of whose dispatches waits says nothing of memory.
    expect(screen.queryByTestId("on-memory-2")).toBeNull();
  });

  it("says a task's asker that waits to start after a launch is not open, not closed", async () => {
    core([
      chat(1, "alpha"),
      chat(8, "alpha", { from: { ...by(7, "task", "steward 7"), asker_waiting: true } }),
    ]);
    render(<App />);
    const tree = await section();

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 8"]));
    expect((await cardOf(tree, "steward 8")).text).toContain("asked by steward 7 (not open)");
  });

  it("marks the chat that needs you, and takes the mark off when it stops asking", async () => {
    const { move } = core([chat(1, "alpha"), chat(2, "alpha")]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    move(2, "waiting", 10, [2]);

    expect(says(row(tree, "steward 2"))).toEqual({ word: "needs you", shape: "hand" });
    expect(within(row(tree, "steward 1")).queryByText("needs you")).toBeNull();

    move(2, "running", 11, []);
    expect(says(row(tree, "steward 2"))).toEqual({ word: "working", shape: "ring" });
  });
});

/** One asker in alpha and six task chats under it, none of which the person has opened. */
const sixTasks = () => [
  chat(1, "alpha"),
  ...[2, 3, 4, 5, 6, 7].map((session) =>
    chat(session, session % 2 === 0 ? "alpha" : "beta", {
      persona: "devops",
      from: by(1, "task"),
    }),
  ),
];

describe("a task chat", () => {
  it("is listed under its asker and adds no tab: six of them, six rows, one tab", async () => {
    core(sixTasks());
    render(<App />);
    const tree = await section();

    await waitFor(() =>
      expect(shape(tree)).toEqual([
        "1 steward 1",
        "2 devops 2",
        "2 devops 3",
        "2 devops 4",
        "2 devops 5",
        "2 devops 6",
        "2 devops 7",
      ]),
    );
    expect(tabNames()).toEqual(["steward 1"]);
    expect(row(tree, "devops 4").getAttribute("data-tab")).toBe("false");
    expect(row(tree, "steward 1").getAttribute("data-tab")).toBe("true");
  });

  it("says its tokens in its row's card, read once the pointer rests and only for that row (#1500)", async () => {
    const { asked } = core(sixTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(row(tree, "devops 3")).toBeInTheDocument());
    const reads = () => asked.filter((one) => one.cmd === "tasks_used").map((one) => one.args);

    // A pointer passing over a row brings up no card, and reads nothing.
    fireEvent.pointerEnter(row(tree, "devops 4"));
    fireEvent.pointerLeave(row(tree, "devops 4"));
    // One that rests reads that row's figure, for a hover: no time, no total.
    await userEvent.hover(row(tree, "devops 3"));
    await waitFor(() => expect(card()).toHaveTextContent("Tokens: 12k in, 3k out"), {
      timeout: 3000,
    });
    expect(reads()).toEqual([
      { plane: PLANE, scope: "hover", own: null, chats: [3], finished: [] },
    ]);
    await userEvent.unhover(row(tree, "devops 3"));

    await userEvent.hover(row(tree, "devops 5"));
    await waitFor(() => expect(card()).toHaveTextContent("Tokens: — (nothing reported yet)"), {
      timeout: 3000,
    });
    await userEvent.unhover(row(tree, "devops 5"));
    // The session's own row is no task, and says no tokens.
    expect((await cardOf(tree, "steward 1")).text).not.toContain("Tokens");
    expect(reads().map((one) => one.chats)).toEqual([[3], [5]]);
  });

  it("is shown in the focused pane when its row is clicked, and no tab is added (#4757)", async () => {
    const { asked } = core(sixTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(7));

    await userEvent.click(row(tree, "devops 4"));

    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 4"));
    // The one tab, named for the chat its pane shows now (#4762's tab face).
    expect(tabNames()).toEqual(["devops 4"]);
    expect(frontTab()).toEqual(["devops 4"]);
    // No tab of its own was made for it: the core is told of none, only of the pane it is in,
    // and its row says it is in a pane.
    expect(asked.filter((one) => one.cmd === "open_chat_tab")).toEqual([]);
    expect(row(tree, "devops 4").getAttribute("data-tab")).toBe("true");

    // A second click changes nothing, and another task takes the first one's place.
    await userEvent.click(row(tree, "devops 4"));
    expect(screen.getByTestId("pane").textContent).toBe("session 4");
    await userEvent.click(row(tree, "devops 6"));
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 6"));
    expect(tabNames()).toEqual(["devops 6"]);
  });

  it("goes back with Ctrl+Shift+H to the chat its pane showed before, and swaps again (#4757)", async () => {
    core(sixTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(7));
    await userEvent.click(row(tree, "devops 4"));
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 4"));
    await userEvent.click(row(tree, "devops 6"));
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 6"));

    await userEvent.keyboard("{Control>}{Shift>}H{/Shift}{/Control}");
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 4"));
    expect(row(tree, "devops 4")).toHaveAttribute("aria-current", "true");

    await userEvent.keyboard("{Control>}{Shift>}H{/Shift}{/Control}");
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 6"));
    expect(tabNames()).toEqual(["devops 6"]);
  });

  it("brings its own workspace forward when it works in another one (#4757)", async () => {
    core(sixTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(7));

    await userEvent.click(row(tree, "devops 3"));

    // Chat 3 works in beta, a task of steward 1 in alpha: beta's strip comes forward. Beta has
    // no tab yet, so it gets one, until every workspace keeps its own (#4758).
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 3"));
    expect(tabNames()).toEqual(["devops 3"]);
  });

  it("is still listed, and still what its pane shows, after the window is loaded again, where its session gets no tab back (#4758)", async () => {
    // The same core across both windows: a reload, and a relaunch that put the chats back,
    // both ask it what is open and which chat was in front.
    const open = sixTasks();
    const { asked } = core(open);
    const first = render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(7));
    await userEvent.click(row(tree, "devops 4"));
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 4"));
    // What the tab shows is in the layout the core was told (#4751): chat 4, in its pane.
    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "window_layout").at(-1)?.args).toMatchObject({
        plane: PLANE,
        layout: { tabs: [{ tree: { kind: "chat", chat: 4 } }] },
      }),
    );
    first.unmount();
    forgetThisLaunch();

    render(<App />);
    const again = await section();

    await waitFor(() =>
      expect(shape(again)).toEqual([
        "1 steward 1",
        "2 devops 2",
        "2 devops 3",
        "2 devops 4",
        "2 devops 5",
        "2 devops 6",
        "2 devops 7",
      ]),
    );
    // Chat 4 comes back in its pane. Steward 1, in no pane since chat 4 took its place, gets
    // no tab: a launch draws the tabs the layout kept and no others (#4758).
    expect(tabNames()).toEqual(["devops 4"]);
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 4"));
    expect(row(again, "devops 2").getAttribute("data-tab")).toBe("false");
  });

  it("comes back as the tab it was, for a task an earlier purlis opened as a tab of its own", async () => {
    // The record says this task has a tab: one was opened for it before tasks lived inside
    // the pane they return to, or its session has gone. It is still a tab.
    core([
      chat(1, "alpha"),
      chat(4, "alpha", { persona: "devops", from: { ...by(1, "task"), tab: true } }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    expect(tabNames()).toEqual(["steward 1", "devops 4"]);
    await userEvent.click(row(tree, "devops 4"));
    await waitFor(() => expect(frontTab()).toEqual(["devops 4"]));
    expect(tabNames()).toEqual(["steward 1", "devops 4"]);
  });

  it("arrives as a row and no tab, and so does a handoff, as a row of its own (#4758)", async () => {
    const open = [chat(1, "alpha")];
    const { arrive } = core(open);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1"]));

    open.push(chat(2, "alpha", { persona: "devops", from: by(1, "task") }));
    arrive(open[1]);
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2"]));
    expect(tabNames()).toEqual(["steward 1"]);

    open.push(chat(3, "alpha", { persona: "devops", from: by(1, "handoff") }));
    arrive(open[2]);
    // A handoff takes no pane and no tab either (#4758): it is a row of its own at the top, not
    // a task of the chat it came from (#1492).
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "1 devops 3"]));
    expect(tabNames()).toEqual(["steward 1"]);
    expect((await cardOf(tree, "devops 3")).text).toContain("from steward 1");
  });
});

describe("a chat moving, with fifty chats listed", () => {
  it("redraws that chat's marks and no other row's", async () => {
    const { move } = core(
      Array.from({ length: 50 }, (_, at) =>
        chat(at + 1, at % 2 === 0 ? "alpha" : "beta", at === 0 ? {} : { from: by(1, "task") }),
      ),
    );
    // Not under StrictMode, which draws everything twice: what is counted is draws.
    renderBare(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(50));
    for (let turn = 0; turn < 10; turn += 1) await act(async () => {});
    drawn.marks.length = 0;

    move(31, "running", 10);

    // Chat 31 is a task chat with no tab: its row here draws its state, and forty-nine other
    // rows draw nothing. The explorer draws no chat (#1673).
    expect(drawn.marks).toEqual(["working"]);
    expect(within(row(tree, "steward 31")).getByText("working")).toBeTruthy();
  });
});

/**
 * 1 in alpha asked 2 in alpha for a task, which asked the task chat 3 in beta. 4 is on its own.
 * 2 was given a tab of its own, so it is where 3 opens. A handoff would not be under 1 (#1492).
 */
const threeDeep = () => [
  chat(1, "alpha"),
  chat(2, "alpha", { from: { ...by(1, "task"), tab: true }, label: "drop commons" }),
  chat(3, "beta", { persona: "devops", from: by(2, "task", "drop commons") }),
  chat(4, "alpha"),
];

/** The hand a row wears for a chat below it: a control of the row's own (#3198). */
const rolledUp = (tree: HTMLElement, name: string) =>
  row(tree, name).querySelector<HTMLElement>("button.rolled-up");

/** The ⋯ on chat `name`'s pane's head, and not the one on its row. */
const paneMore = (name: string) => {
  const found = screen
    .getAllByRole("button", { name: `More for ${name}` })
    .find((one) => rowAround(one) === null);
  if (found === undefined) throw new Error(`${name}'s pane has no ⋯`);
  return found;
};

/** A row's twist: the tree family's, React Aria's toggle of its rows (#3198). */
const twistOf = (tree: HTMLElement, name: string) => {
  const found = row(tree, name).querySelector<HTMLElement>('[data-part="twist"]');
  if (found === null) throw new Error(`${name} has no twist`);
  return found;
};

/** The same, where a test is about pressing it. */
const theRolledUp = (tree: HTMLElement, name: string) => {
  const found = rolledUp(tree, name);
  if (found === null) throw new Error(`${name} wears no hand for a chat below it`);
  return found;
};

describe("the needs-you mark rolling up the tree (#1448)", () => {
  it("is on the chat that needs you and on every row above it, and on no other", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    move(3, "waiting", 10, [3]);

    expect(says(row(tree, "devops 3"))).toEqual({ word: "needs you", shape: "hand" });
    expect(rolledUp(tree, "drop commons")?.getAttribute("aria-label")).toBe(
      "Go to devops 3 below drop commons, which needs you",
    );
    expect(rolledUp(tree, "steward 1")?.getAttribute("aria-label")).toBe(
      "Go to devops 3 below steward 1, which needs you",
    );
    expect(rolledUp(tree, "steward 4")).toBeNull();
    expect(within(row(tree, "steward 4")).queryByText("needs you")).toBeNull();
    // Its own row wears the mark and no button: the row itself goes to it.
    expect(rolledUp(tree, "devops 3")).toBeNull();

    move(3, "running", 11, []);
    expect(rolledUp(tree, "steward 1")).toBeNull();
    expect(rolledUp(tree, "drop commons")).toBeNull();
  });

  it("makes the hand a control of its row, named and reached by → from it (#3658, #3198)", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    move(3, "waiting", 10, [3]);
    const steward = row(tree, "steward 1");
    const hand = rolledUp(tree, "steward 1");
    expect(hand).not.toBeNull();

    // In a cell of its row, where a treegrid lets a control be (axe's
    // `aria-required-children`), named, and out of the Tab order: the arrows reach it.
    expect(rowAround(hand)).toBe(steward);
    expect(hand?.closest("[aria-hidden]")).toBeNull();
    expect(hand).toHaveAccessibleName("Go to devops 3 below steward 1, which needs you");
    expect(hand?.getAttribute("tabindex")).toBe("-1");
    act(() => steward.focus());
    for (let step = 0; step < 8 && document.activeElement !== hand; step += 1)
      await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(hand);
    // And the row says which chat below needs you.
    expect(steward.getAttribute("aria-description")).toMatch(/\. devops 3 below it needs you\.$/);
  });

  it("still shows on a row folded again over a chat two levels down that needs you", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    expect(row(tree, "steward 1").getAttribute("aria-expanded")).toBe("true");
    expect(row(tree, "steward 4").getAttribute("aria-expanded")).toBeNull();

    // The grandchild asks (its path is opened, #1675), and the person folds its rows away.
    move(3, "waiting", 10, [3]);
    await userEvent.click(twistOf(tree, "steward 1"));
    expect(shape(tree)).toEqual(["1 steward 1", "1 steward 4"]);
    expect(row(tree, "steward 1").getAttribute("aria-expanded")).toBe("false");

    expect(rolledUp(tree, "steward 1")?.getAttribute("data-leads-to")).toBe("3");
  });

  it("goes to the chat that needs you when the rolled-up mark is pressed", async () => {
    const { asked, move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    await userEvent.click(twistOf(tree, "steward 1"));
    move(3, "waiting", 10, [3]);

    await userEvent.click(theRolledUp(tree, "steward 1"));

    // Chat 3 is a task in beta, asked for by drop commons in alpha: a press shows it on its own
    // workspace's strip (#4757). Beta has no tab yet, so it gets one until every workspace keeps
    // its own (#4758); the core is told of no tab for it, only of the pane it is in.
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 3"));
    expect(tabNames()).toEqual(["devops 3"]);
    expect(frontTab()).toEqual(["devops 3"]);
    expect(asked.filter((one) => one.cmd === "open_chat_tab")).toEqual([]);
  });

  it("folds and opens a row from the keyboard", async () => {
    core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    row(tree, "drop commons").focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "1 steward 4"]);
    await userEvent.keyboard("{ArrowRight}");
    expect(shape(tree)).toHaveLength(4);
  });

  it("keeps a fold set by hand when the window is drawn again, as a reload draws it (#1459)", async () => {
    core(threeDeep());
    const first = render(<App />);
    let tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    row(tree, "drop commons").focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "1 steward 4"]);

    // The window again, from nothing: what a reload of the webview draws.
    first.unmount();
    forgetThisLaunch();
    render(<App />);
    tree = await section();

    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "1 steward 4"]),
    );
    row(tree, "drop commons").focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(shape(tree)).toHaveLength(4);
  });

  it("reads the sidebar again when a task's turn ends, and not when one begins (#1468)", async () => {
    const { asked, move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    const reads = () => asked.filter((one) => one.cmd === "plane_sidebar").length;
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    const before = reads();

    // A task's turn begins: no report can have come with it, so nothing is read again.
    move(3, "running", 10);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(reads()).toBe(before);

    // Its turn ends, which is when a report it made is followed: the sidebar is read again.
    move(3, "waiting", 11);
    await waitFor(() => expect(reads()).toBeGreaterThan(before));
  });

  it("counts a task on the workspace of the tab it lives in, not the one it works in", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    move(3, "waiting", 10, [3]);

    // Chat 3 works in beta and is a task of drop commons, whose tab is on alpha's strip: that
    // tab wears it, so alpha's workspace tab counts it and beta's, which holds no tab, does not.
    await waitFor(async () => expect(await countsOn("alpha")).toBe("alpha, 1 waiting"));
    expect(await countsOn("beta")).toBe("beta");
    expect(
      screen.queryByRole("button", { name: /the strip is not showing, where 1 chat needs you$/ }),
    ).toBeNull();
  });

  it("goes to a task from the Inbox the title bar opens, on its own workspace's strip", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "waiting", 10, [3]);

    await userEvent.click(await screen.findByRole("button", { name: "1 thing waits on you" }));
    const inbox = await screen.findByRole("tabpanel", { name: "Asks" });
    await userEvent.click(await within(inbox).findByRole("button", { name: /^Go to chat / }));

    // A Go is a press (#4757): chat 3 works in beta, whose strip comes forward with it.
    await waitFor(() => expect(screen.getByTestId("pane").textContent).toBe("session 3"));
    expect(frontTab()).toEqual(["devops 3"]);
  });
});

describe("what needs you (#1448)", () => {
  it("draws no item for a report that reached the chat that asked", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // The core's word when chat 2 reports to chat 1, which is open: chat 1 has a report to
    // read, and nothing is in the queue.
    move(1, "running", 10, [], [], null, ["drop commons"]);

    expect(screen.queryByRole("button", { name: /needs? you$/ })).toBeNull();
    expect(tree.querySelector('[data-mark="needs-you"]')).toBeNull();
  });

  it("says a report has nowhere to go, on the chat that wrote it", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    move(3, "running", 10, [3], [], [{ kind: "report_undelivered", asker: "drop commons" }]);

    await userEvent.click(await screen.findByRole("button", { name: "1 thing waits on you" }));
    await screen.findByRole("tabpanel", { name: "Asks" });
    // An update, about that chat (#1694): information, not a decision it waits on, so it is
    // listed in Updates and not where the hand lands (#5644).
    const inbox = await showUpdates();
    const said = await within(inbox).findByText(
      /its report has nowhere to go because drop commons has closed or its program has ended/,
    );
    expect(said.closest('[role="row"]')?.getAttribute("data-kind")).toBe("report-undelivered");
  });

  it("puts the update away and never the ask of a chat that also asks something", async () => {
    const { move, asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // Chat 3's turn ended on the person, and its report has nowhere to go: the registry lists
    // its reply as an ask, and what the app found as an update (#1694).
    move(3, "waiting", 10, [3], [], [{ kind: "report_undelivered", asker: "drop commons" }]);

    await userEvent.click(await screen.findByRole("button", { name: /things? waits? on you$/ }));
    await screen.findByRole("tabpanel", { name: "Asks" });
    const inbox = await showUpdates();
    const said = await within(inbox).findByText(/its report has nowhere to go because/);
    const row = said.closest<HTMLElement>('[role="row"]');
    if (row === null) throw new Error("the update has no row");
    const dismiss = within(row).getByRole("button", { name: /^Dismiss: / });
    // An icon button's tooltip is its name, then its hint (#5649: Dismiss is the row's ×).
    expect(tipOf(dismiss)).toContain("Put this update away. What the chat asks stays");
    await userEvent.click(dismiss);

    // Dismissing an update answers no ask: the chat's needs-you item is not ignored.
    expect(asked.some((one) => one.cmd === "ignore_needs_you")).toBe(false);
  });
});

describe("one list per chat, on the row, the pane and the palette (#4753)", () => {
  /** The rows of the menu a press opened, its submenus' first rows too, then shut. */
  async function listed(open: () => Promise<void> | void): Promise<(string | null)[]> {
    await open();
    await screen.findByRole("menu");
    const names = menuNames();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    return names;
  }

  it("draws the same list on a row's right-click, its ⋯, its Shift+F10 and its pane's ⋯", async () => {
    core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    const own = row(tree, "steward 1");
    const byRightClick = await listed(() => {
      fireEvent.contextMenu(own);
    });
    // Not a short list: the chat's rows, and the ways to end it.
    expect(byRightClick).toEqual(expect.arrayContaining(["Rename chat…", "Open", "Stop", "End…"]));

    const more = own.querySelector<HTMLElement>(".chat-more button");
    if (more == null) throw new Error("steward 1's row has no ⋯");
    // A control of the row's (#3198): out of the Tab order, reached by → from the row.
    expect(rowAround(more)).toBe(own);
    expect(more.getAttribute("tabindex")).toBe("-1");
    expect(await listed(() => userEvent.click(more))).toEqual(byRightClick);

    const byKeys = await listed(() => {
      own.focus();
      fireEvent.keyDown(own, { key: "F10", shiftKey: true });
    });
    expect(byKeys).toEqual(byRightClick);

    const pane = paneMore("steward 1");
    expect(await listed(() => userEvent.click(pane))).toEqual(byRightClick);
  });

  it("gives a task with no tab the whole list on its row", async () => {
    core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    const task = await listed(() => {
      fireEvent.contextMenu(row(tree, "devops 3"));
    });
    // Its name, its reads, its run and its two ends; no End…, which is not a task's.
    expect(task).toEqual(
      expect.arrayContaining(["Rename chat…", "Open", "Restart", "Stop and get its report"]),
    );
    expect(task).not.toContain("End…");
  });
});

describe("stopping a chat (#1448)", () => {
  const stops = (asked: Asked[]) =>
    asked.filter((one) => one.cmd === "stop_chat").map((one) => one.args);

  it("offers both stops on a row's menu, and asks before it stops anything", async () => {
    const { asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // The session's own row: a task under it is not stopped as a chat is, and has its own two
    // ways to end (#1488), so the stops are a session's.
    // One *Stop* row on the menu, which opens the ways to stop it (the menus' rule 3).
    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    const ways = await openSubmenus("Stop");
    expect(within(ways).getByRole("menuitem", { name: "Stop" })).toBeTruthy();
    await userEvent.click(
      within(ways).getByRole("menuitem", { name: "Stop and everything below it" }),
    );

    const question = await screen.findByRole("alertdialog", {
      name: "Stop chat steward 1 and everything below it?",
    });
    expect(question.textContent).toContain("steward 1 and the 2 chats below it end");
    expect(stops(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Stop 3 chats" }));

    await waitFor(() => expect(stops(asked)).toEqual([{ plane: PLANE, session: 1, below: true }]));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("stops nothing when the question is cancelled", async () => {
    const { asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    await pressMenuPath("Stop", "Stop");
    const question = await screen.findByRole("alertdialog", { name: "Stop chat steward 1?" });
    // A session reports to nobody: it ends, and that is all the question has to say.
    expect(question.textContent).toContain("steward 1 ends. There is no undo.");
    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));

    expect(stops(asked)).toEqual([]);
    expect(shape(tree)).toHaveLength(4);
  });

  it("says a chat with nothing below it has nothing below it", async () => {
    core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    fireEvent.contextMenu(row(tree, "steward 4"));
    await screen.findByRole("menu");
    const below = within(await openSubmenus("Stop")).getByRole("menuitem", {
      name: "Stop and everything below it",
    });

    expect(below.getAttribute("aria-disabled")).toBe("true");
    // Why it cannot run is the one line under its words.
    expect(below.querySelector('[data-part="description"]')).toHaveTextContent(
      "steward 4 started no chat that is still running.",
    );
  });

  it("offers both stops on the chat's pane's ⋯ too, and none on its tab (#4753)", async () => {
    const { asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // A tab holds a layout: its menu has no chat's rows.
    fireEvent.contextMenu(within(strip()).getByRole("tab", { name: /^steward 1/ }));
    await screen.findByRole("menu");
    expect(menuNames()).not.toContain("Stop");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());

    // The chat's own pane, in front: its ⋯ is the chat's list.
    await userEvent.click(paneMore("steward 1"));
    await screen.findByRole("menu");
    const ways = await openSubmenus("Stop");
    expect(
      within(ways).getByRole("menuitem", { name: "Stop and everything below it" }),
    ).toBeTruthy();
    await userEvent.click(within(ways).getByRole("menuitem", { name: "Stop" }));
    const question = await screen.findByRole("alertdialog", { name: "Stop chat steward 1?" });
    // The person started this one: nobody is waiting on what it would write.
    expect(question.textContent).toContain("steward 1 ends. There is no undo.");
    await userEvent.click(within(question).getByRole("button", { name: "Stop chat" }));

    await waitFor(() => expect(stops(asked)).toEqual([{ plane: PLANE, session: 1, below: false }]));
  });

  it("says a chat is stopping, and takes its row and its tab away when it has ended", async () => {
    const { asked, stop } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    expect(tabNames()).toContain("steward 1");

    stop(1, "stopping");
    expect(row(tree, "steward 1").querySelector(".stopping")?.textContent).toBe("Stopping…");
    // Pressed again, it ends without waiting, and the row says so.
    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    expect(
      within(await openSubmenus("Stop")).getByRole("menuitem", { name: "End now" }),
    ).toBeTruthy();
    await userEvent.keyboard("{Escape}");

    stop(1, "stopped");

    // Its tasks go on, and stand at the top now that the chat they hung from is gone.
    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 drop commons", "2 devops 3", "1 steward 4"]),
    );
    expect(tabNames()).not.toContain("steward 1");
    // The core ended it: the window does not end it a second time.
    expect(asked.filter((one) => one.cmd === "close_session")).toEqual([]);
  });
});

describe("how the tree reads to a screen reader (#1448)", () => {
  it("says on a row that a chat below it needs you, and keeps the fold out of the tree", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    move(3, "waiting", 10, [3]);

    // After its persona and state (#3198), each row above says which chat below needs you.
    const below = /\. devops 3 below it needs you\.$/;
    expect(row(tree, "steward 1").getAttribute("aria-description")).toMatch(below);
    expect(row(tree, "drop commons").getAttribute("aria-description")).toMatch(below);
    // The chat itself wears the mark, which its state says; no description repeats it.
    expect(row(tree, "devops 3").getAttribute("aria-description")).not.toMatch(/below it/);
    expect(row(tree, "steward 4").getAttribute("aria-description")).not.toMatch(/below it/);
    // The fold is the tree family's twist (#3198): React Aria's toggle in the row, which the
    // row says as expanded and folds on the arrows, never a Tab stop.
    const fold = twistOf(tree, "steward 1");
    expect(rowAround(fold)).toBe(row(tree, "steward 1"));
    expect(fold.getAttribute("tabindex")).toBe("-1");
  });

  it("says a task waits on its request, and what that means, on its row and in its card (#10654)", async () => {
    const waits = {
      reported: true,
      request: 12,
      waiting: { id: "01M", repo: "app", reported: null },
    };
    const { move } = core(
      threeDeep().map((one) =>
        one.session === 3 && one.from ? { ...one, from: { ...one.from, ...waits } } : one,
      ),
    );
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "waiting", 10, []);
    const SAYS =
      "Waiting on request 12 of `app`. Its asking chat can still send it fixes. It ends when " +
      "the request merges or closes.";
    const task = row(tree, "devops 3");
    await waitFor(() =>
      expect(task.getAttribute("aria-description")).toContain("waiting on request 12"),
    );
    expect(task.getAttribute("aria-description")).toContain(SAYS);
    expect(task.getAttribute("aria-description")).not.toMatch(/done/);
    expect(task.querySelector('[data-scope="chat-mark"][data-part="root"]')).toHaveAttribute(
      "data-variant",
      "waiting",
    );

    await userEvent.keyboard("{Shift}");
    act(() => task.focus());
    expect(await theCard()).toHaveTextContent(SAYS);
  });

  // #3886: the card's `aria-describedby` overrides the row's `aria-description`, so what the
  // row says has to be in the card too; and the memory hint was on the line's hover alone.
  it("says what a row says with its card up as well as down, and draws it in the card (#3886)", async () => {
    const { move } = core(
      threeDeep().map((one) => (one.session === 1 ? { ...one, waiting_on_memory: 2 } : one)),
    );
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "waiting", 10, [3]);
    const steward = row(tree, "steward 1");
    const HINT = "The Dispatches tab lists them under Not started.";

    // The card down: the row's own description says the chat below, the count and the hint.
    expect(card()).toBeNull();
    expect(steward.getAttribute("aria-describedby")).toBeNull();
    expect(steward.getAttribute("aria-description")).toMatch(
      /^steward, [^.]*\. devops 3 below it needs you\. 2 dispatches wait on memory\. This machine is short on memory: .* The Dispatches tab lists them under Not started\.$/,
    );

    // The keyboard rests on the row: the card comes up, describes the row, and says it all,
    // where a sighted keyboard user reads it with no hover.
    await userEvent.keyboard("{Shift}");
    act(() => steward.focus());
    const shown = await theCard();
    expect(steward.getAttribute("aria-describedby")).toBe(shown.id);
    expect(shown).toHaveTextContent("devops 3 below it needs you");
    expect(shown).toHaveTextContent("2 dispatches wait on memory");
    expect(shown).toHaveTextContent(HINT);
    expect(steward).toHaveAccessibleDescription(
      expect.stringContaining("devops 3 below it needs you"),
    );
    expect(steward).toHaveAccessibleDescription(expect.stringContaining(HINT));

    // A row that says nothing has nothing more in its card.
    act(() => row(tree, "steward 4").focus());
    await waitFor(() => expect(card()).toHaveTextContent("steward 4"));
    expect(card()).not.toHaveTextContent("needs you");
    expect(card()).not.toHaveTextContent("memory");
  });
});

describe("what the chat that asked is shown of a stop (#1448)", () => {
  it("says the chat it started was stopped, and not that it reported back", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // Chat 1 is waiting on you for its own turn's end, and the chat it started was stopped.
    move(1, "waiting", 10, [1], [], null, [], ["drop commons"]);

    await userEvent.click(await screen.findByRole("button", { name: "1 thing waits on you" }));
    const inbox = await screen.findByRole("tabpanel", { name: "Asks" });
    const said = await within(inbox).findByText(/drop commons was stopped/);
    expect(said.textContent).not.toContain("reported back");
  });

  it("offers everything below on a chat that is already stopping, and says what it adds", async () => {
    const { asked, stop } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    stop(1, "stopping");

    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    await pressMenuPath("Stop", "Stop and everything below it");
    const question = await screen.findByRole("alertdialog", {
      name: "Stop chat steward 1 and everything below it?",
    });
    expect(question.textContent).toContain("steward 1 is being stopped already.");
    await userEvent.click(within(question).getByRole("button", { name: "Stop 2 chats" }));

    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "stop_chat").map((one) => one.args)).toEqual([
        { plane: PLANE, session: 1, below: true },
      ]),
    );
  });
});

describe("stopping all of a session's tasks (#1498)", () => {
  const stopsAll = (asked: Asked[]) =>
    asked.filter((one) => one.cmd === "stop_all_tasks").map((one) => one.args);

  it("sits beside Stop with everything below it, asks once naming the count, and keeps the session", async () => {
    const { asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    await openSubmenus("Stop");
    expect(menuNames()).toEqual(["Stop", "Stop and everything below it", "Stop all tasks"]);
    await userEvent.click(menuRow("Stop all tasks"));

    const question = await screen.findByRole("alertdialog", {
      name: "Stop all 2 tasks of steward 1?",
    });
    expect(question.textContent).toContain(
      "The 2 tasks at work below steward 1 end, deepest first.",
    );
    expect(question.textContent).toContain("steward 1 keeps running.");
    expect(stopsAll(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Stop 2 tasks" }));

    // The tasks the question named, and no more; the session is not stopped.
    await waitFor(() =>
      expect(stopsAll(asked)).toEqual([{ plane: PLANE, session: 1, tasks: [3, 2] }]),
    );
    expect(asked.some((one) => one.cmd === "stop_chat")).toBe(false);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("stops nothing when the question is cancelled", async () => {
    const { asked } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    fireEvent.contextMenu(row(tree, "steward 1"));
    await screen.findByRole("menu");
    await pressMenuPath("Stop", "Stop all tasks");
    const question = await screen.findByRole("alertdialog", {
      name: "Stop all 2 tasks of steward 1?",
    });
    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));

    expect(stopsAll(asked)).toEqual([]);
  });
});

/** The operator's five: one session in alpha and five tasks of it, two named by a label. */
const fiveTasks = () => [
  chat(1, "alpha"),
  chat(15, "alpha", { persona: "devops", label: "live check talk", from: by(1, "task") }),
  chat(16, "alpha", { persona: "devops", label: "live check queue", from: by(1, "task") }),
  chat(17, "alpha", { persona: "devops", from: by(1, "task") }),
  chat(18, "beta", { persona: "devops", from: by(1, "task") }),
  chat(19, "beta", { persona: "devops", from: by(1, "task") }),
];

describe("a chat's helpers (#1673)", () => {
  it("says in its row's card what it runs on, which the explorer's row said before", async () => {
    core([chat(1, "alpha", { profile: "work" }), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    expect((await cardOf(tree, "steward 1")).facts.Harness).toBe("work (claude)");
    expect((await cardOf(tree, "steward 2")).facts.Harness).toBe("claude");
  });

  it("are said in its row's card in the Chats list, which is the one list of chats", async () => {
    const { move } = core([chat(1, "alpha"), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    move(1, "running", 10, [], [{ agent: "thread-7", state: "running" }]);

    await userEvent.hover(row(tree, "steward 1"));
    const shown = await theCard();
    await waitFor(() => expect(shown).toHaveTextContent("1 helper · 1 working"));
    await userEvent.unhover(row(tree, "steward 1"));
    await waitFor(() => expect(card()).toBeNull());
    expect((await cardOf(tree, "steward 2")).text).not.toContain("helper");
  });
});

describe("a task's helpers (#1490)", () => {
  it("says a task's helpers on its own row", async () => {
    const { move } = core(fiveTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(6));

    move(
      15,
      "running",
      10,
      [],
      [
        { agent: "thread-1", state: "running" },
        { agent: "thread-2", state: "done" },
        { agent: "thread-3", state: "done" },
      ],
    );

    // In its card, and only in the card of a task that has some (#1675).
    expect((await cardOf(tree, "live check talk")).text).toContain("3 helpers · 1 working");
    expect((await cardOf(tree, "live check queue")).text).not.toContain("helper");
  });
});

/** A task of chat 1 as its record stands: how it reported, or whom it is asking. */
const taskOf = (more: Partial<Lineage>): Lineage => ({ ...by(1, "task"), ...more });

/**
 * The same task with a tab of its own, as one the person gave a tab has.
 */
const tabbed = (more: Partial<Lineage> = {}): Lineage => ({ ...taskOf(more), tab: true });

describe("a chat's state, as a word and a shape (#1484)", () => {
  it("tells a finished task from a chat waiting on the person by word and by shape", async () => {
    const { move } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed({ reported: true, outcome: "done" }) }),
      chat(3, "alpha", { label: "sweep", from: tabbed({ reported: true, outcome: "cancelled" }) }),
      chat(4, "alpha", { label: "probe", from: tabbed({ reported: true, outcome: "failed" }) }),
      chat(5, "alpha", { label: "lost", from: tabbed({ unreported: true, outcome: "failed" }) }),
      // Stopped by the person before it reported: purlis's own report, the record `stopped`.
      chat(6, "alpha", {
        label: "halt",
        from: tabbed({ unreported: true, outcome: "closed_by_person" }),
      }),
    ]);
    render(<App />);
    const tree = await section();
    // Not every task under it came out done or cancelled, so the session stays open by
    // itself (#1499): a failure is not folded away.
    await waitFor(() => expect(shape(tree)).toHaveLength(6));

    // Every one of them has ended its turn: the board says the same of them all, and the
    // core keeps a task whose report was delivered out of the queue.
    for (const session of [1, 2, 3, 4]) move(session, "waiting", 10 + session, [1]);
    move(5, "failed", 20, [1]);
    move(6, "failed", 21, [1]);

    const expected = [
      ["steward 1", { word: "needs you", shape: "hand" }],
      // Each in its Chat state's one shape (#6012): Done's tick, Failed's cross.
      ["talk", { word: "done", shape: "tick" }],
      ["sweep", { word: "cancelled", shape: "tick" }],
      ["probe", { word: "failed", shape: "cross" }],
      ["lost", { word: "ended without a report", shape: "cross" }],
      ["halt", { word: "closed by you", shape: "tick" }],
    ] as const;
    for (const [name, state] of expected) {
      expect(says(row(tree, name)), `${name} in the Chats list`).toEqual(state);
    }
    // The word is the text, read once: the mark beside it is decoration.
    expect(within(row(tree, "talk")).getByText("done")).toBeTruthy();
    expect(within(row(tree, "talk")).queryByRole("img", { name: "done" })).toBeNull();
  });

  it("names a task in the Chats list by its name, never by its number", async () => {
    core([
      chat(1, "alpha"),
      chat(17, "alpha", { persona: "devops", label: "live check talk", from: tabbed() }),
      chat(18, "alpha", { persona: "devops", from: tabbed() }),
      chat(19, "alpha", { persona: "devops", from: by(1, "task") }),
    ]);
    render(<App />);
    const tree = await section();

    await waitFor(() =>
      expect(shape(tree)).toEqual([
        "1 steward 1",
        "2 live check talk",
        "2 devops 18",
        "2 devops 19",
      ]),
    );
  });

  it("names a task with no tab by its name where the title bar says it cannot tell purlis it is waiting", async () => {
    core([
      chat(1, "alpha"),
      chat(17, "alpha", {
        persona: "devops",
        harness: "codex",
        label: "live check talk",
        unreported: "Codex never says when it stops mid-turn for your approval.",
        from: by(1, "task"),
      }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    expect(
      await screen.findByRole("button", {
        name: "Nothing has asked for you, but live check talk can't tell purlis it's waiting",
      }),
    ).toBeTruthy();
  });

  it("says a task is asking the chat that dispatched it once the registry lists its question, and stops when it is answered", async () => {
    const { move, question } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);
    const working = { word: "working", shape: "ring" };
    expect(says(row(tree, "talk"))).toEqual(working);

    // It asks from inside a running command: its board state does not move, and nothing but
    // the registry's word that its asks changed has the window read them again.
    await question(2, "with");

    const asking = { word: "asking steward 1", shape: "hourglass" };
    await waitFor(() => expect(says(row(tree, "talk"))).toEqual(asking));

    // Answered, and it goes on inside the same turn.
    await question(2, "gone");

    await waitFor(() => expect(says(row(tree, "talk"))).toEqual(working));
  });

  it("says on a task's row who its question waits on and since when, and adds nothing above while its asking chat has it", async () => {
    const { move, question } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);
    const now = Math.floor(Date.now() / 1000);

    await question(2, "with", now - 185);

    await waitFor(() => expect(waitsOn(row(tree, "talk"))).toBe("asking steward 1 · 3m"));
    // In progress: no hand on the row above, no red, nothing on the ✋.
    expect(rolledUp(tree, "steward 1")).toBeNull();
    expect(screen.queryByRole("button", { name: /^1 (chat needs|thing waits)/ })).toBeNull();

    // It reached the person: from then, timed from when it reached them.
    await question(2, "reached", now - 20);

    await waitFor(() =>
      expect(says(row(tree, "talk"))).toEqual({ word: "needs you", shape: "hand" }),
    );
    expect(waitsOn(row(tree, "talk"))).toBe("needs you · now");
    expect(rolledUp(tree, "steward 1")?.getAttribute("aria-label")).toBe(
      "Go to talk below steward 1, which needs you",
    );
    expect(await screen.findByRole("button", { name: "1 thing waits on you" })).toBeTruthy();
  });

  it("draws a question that reached the person as a quiz at the top of its session's pane, and moves no keyboard (#4565)", async () => {
    const { move, question } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);
    const typing = document.activeElement;

    // With its asking chat, it is on the task's row only: no quiz.
    await question(2, "with");
    expect(screen.queryByTestId("task-quiz")).toBeNull();

    await question(2, "reached");

    const quiz = await screen.findByTestId("task-quiz");
    expect(quiz.getAttribute("data-task")).toBe("2");
    expect(quiz.closest(".pane-top")).not.toBeNull();
    // Whole once it is opened (#5215), and the band is folded until asked.
    expect(screen.getByRole("button", { name: /·\s*Show$/ })).toBeTruthy();
    expect(document.activeElement).toBe(typing);
    fireEvent.click(screen.getByRole("button", { name: /·\s*Show$/ }));
    await waitFor(() => expect(quiz).toBeVisible());
    fireEvent.click(within(quiz).getByRole("button", { name: "Show the whole question" }));
    expect(within(quiz).getByText("steward 1 passed this on.")).toBeTruthy();
    // Still in its count and the Inbox's.
    expect(await screen.findByRole("button", { name: "1 thing waits on you" })).toBeTruthy();

    // Answered elsewhere: gone from the pane with the registry's next list.
    await question(2, "gone");
    await waitFor(() => expect(screen.queryByTestId("task-quiz")).toBeNull());
  });

  const aQuizAtTheTop = async () => {
    const { move, question } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);
    await question(2, "reached");
    return screen.findByTestId("task-quiz");
  };

  /** The note folds into the pane's bell while the window's notices are minimised, so open it. */
  const theNote = async () => {
    const quiz = await aQuizAtTheTop();
    const pane = quiz.closest(".pane-frame") as HTMLElement;
    fireEvent.click(within(pane).getByRole("button", { name: /^Pane notices:/ }));
    return (await within(pane).findByText(FIRST_LINE)).closest(
      '[data-scope="notice"][data-part="root"]',
    ) as HTMLElement;
  };

  it("says once where a task's questions come, and its Change opens Settings at Where you answer (#5213)", async () => {
    const note = await theNote();
    expect(within(note).queryByRole("button", { name: /each session|keep this/i })).toBeNull();

    fireEvent.click(within(note).getByRole("button", { name: CHANGE }));

    expect(await screen.findByText("Where you answer")).toBeVisible();
    // The question band is hidden while Settings shows (spec #9987 story 44): the work under
    // Settings is out of the document, its bands with it.
    expect(screen.queryByTestId("task-quiz")).toBeNull();
  });

  it("puts the note about where questions come away for good with its × (#5213)", async () => {
    const note = await theNote();

    fireEvent.click(within(note).getByRole("button", { name: "Dismiss" }));

    await waitFor(() => expect(screen.queryByText(FIRST_LINE)).toBeNull());
    expect(screen.getByTestId("task-quiz")).toBeTruthy();
  });

  it("closes a question from this pane only: it still waits in the count and the Inbox's (#5213)", async () => {
    const quiz = await aQuizAtTheTop();
    fireEvent.click(screen.getByRole("button", { name: /·\s*Show$/ }));
    await waitFor(() => expect(quiz).toBeVisible());

    fireEvent.click(within(quiz).getByRole("button", { name: CLOSE_QUIZ }));

    await waitFor(() => expect(screen.queryByTestId("task-quiz")).toBeNull());
    expect(await screen.findByRole("button", { name: "1 thing waits on you" })).toBeTruthy();
  });

  it("says how many questions are with their asking chat on a folded row, and draws no hand for them", async () => {
    const { move, question } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);
    await question(2, "with");
    await userEvent.click(twistOf(tree, "steward 1"));

    await waitFor(() => expect(within(row(tree, "steward 1")).getByText("1 asking")).toBeTruthy());
    expect(rolledUp(tree, "steward 1")).toBeNull();
  });

  it("says done, never ended without a report, of a task whose program ends right after its report", async () => {
    const { move, rowsChange } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed() }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(2, "running", 10);

    // The report lands, and the core says the rows changed, before the program is ended.
    await rowsChange(2, (from) => ({ ...from, reported: true, outcome: "done" }));
    await waitFor(() => expect(says(row(tree, "talk")).word).toBe("working"));
    move(2, "done", 11);
    // Its one task is over, so the session folded by itself (#1499): opened by hand.
    await userEvent.click(twistOf(tree, "steward 1"));

    const done = { word: "done", shape: "tick" };
    expect(says(row(tree, "talk"))).toEqual(done);
  });

  it("says needs you of a reported task the person has run again, as the Inbox does", async () => {
    const { move } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { label: "talk", from: tabbed({ reported: true, outcome: "done" }) }),
    ]);
    render(<App />);
    const tree = await section();
    // Its one task is over, so the session folded by itself (#1499): opened by hand.
    await userEvent.click(await waitFor(() => twistOf(tree, "steward 1")));
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    const both = async (state: { word: string; shape: string }) => {
      expect(says(row(tree, "talk"))).toEqual(state);
    };

    // Its turn ended with the report: at rest, out of the queue.
    move(2, "waiting", 10, []);
    await both({ word: "done", shape: "tick" });
    expect(screen.queryByRole("button", { name: /^1 (chat needs|thing waits)/ })).toBeNull();

    // The person types in it: a new turn.
    move(2, "running", 11, []);
    await both({ word: "working", shape: "ring" });

    // That turn ends, and the core queues it: every surface says the person has the move.
    move(2, "waiting", 12, [2]);
    await both({ word: "needs you", shape: "hand" });
    await userEvent.click(await screen.findByRole("button", { name: "1 thing waits on you" }));
    const inbox = await screen.findByRole("tabpanel", { name: "Asks" });
    expect(await within(inbox).findByRole("button", { name: "Go to chat talk" })).toBeTruthy();
    // And the row above wears the hand that leads to it, which now points at a row that
    // wears one.
    expect(rolledUp(tree, "steward 1")?.getAttribute("aria-label")).toBe(
      "Go to talk below steward 1, which needs you",
    );
  });

  it("says what is not known of a chat whose harness sends nothing, and guesses nothing", async () => {
    core([
      chat(1, "alpha", {
        harness: "opencode",
        card: { name: "opencode", title: "opencode", label: "", lines: [], cannot_type: null },
      }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(1));

    // Nothing known is Can't tell (#6012): the word says what is not known, by the harness's name.
    const unheard = { word: "running (no detail from opencode)", shape: "unseen" };
    expect(says(row(tree, "steward 1"))).toEqual(unheard);
  });

  it("says working in both lists once the chat's harness is heard", async () => {
    const { move } = core([chat(1, "alpha")]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(1));

    move(1, "running", 10);

    const working = { word: "working", shape: "ring" };
    expect(says(row(tree, "steward 1"))).toEqual(working);
  });
});

/** Focuses a workspace from the title bar's ⌄ (#2916), which is the axis. */
async function focusWorkspace(name: string) {
  await goToWorkspace(name);
}

describe("the Chats section follows the focused workspace", () => {
  it("lists the focused workspace's chats, and another's once that one is focused", async () => {
    core([
      chat(1, "alpha"),
      // Asked for by alpha's chat and working in beta: it stays under the chat that asked.
      chat(2, "beta", { persona: "devops", from: by(1, "task") }),
      chat(3, "beta", { persona: "devops", in_front: false }),
    ]);
    render(<App />);
    const tree = await section();

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2"]));

    await focusWorkspace("beta");
    await waitFor(() => expect(shape(tree)).toEqual(["1 devops 3"]));
  });

  it("lists every workspace's chats while All is picked, until Workspace is picked again", async () => {
    core([chat(1, "alpha"), chat(3, "beta", { persona: "devops" })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1"]));

    await userEvent.click(screen.getByRole("radio", { name: "All" }));
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 devops 3"]));

    await userEvent.click(screen.getByRole("radio", { name: "Workspace" }));
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1"]));
  });

  it("says a chat in another workspace needs you, with a way to it, and never hides it silently", async () => {
    const { move } = core([chat(1, "alpha"), chat(3, "beta", { persona: "devops" })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1"]));

    move(3, "waiting", 10, [3]);

    await screen.findByText("devops 3 needs you, in another workspace.");
    await userEvent.click(
      screen.getByRole("button", { name: "Go to devops 3, which needs you in another workspace" }),
    );
    // Its tab came forward, which focused its workspace: the list follows.
    await waitFor(() => expect(shape(tree)).toEqual(["1 devops 3"]));
    expect(screen.queryByText("devops 3 needs you, in another workspace.")).toBeNull();
  });
});

/** The scope switch (#1679), and the scope it is on. */
const scopeSwitch = () => screen.getByRole("radiogroup", { name: "Show the chats of" });
const scopeOn = () =>
  within(scopeSwitch())
    .getAllByRole("radio")
    .filter((one) => (one as HTMLInputElement).checked)
    .map((one) => one.closest("label")?.textContent);
const pickScope = (name: "Workspace" | "All") =>
  userEvent.click(within(scopeSwitch()).getByRole("radio", { name }));

describe("the Chats view's scope: the workspace, or all (#1679, #4758)", () => {
  /** Chat 1 in front, with its task working in beta; chat 3 in alpha; chat 4 in beta. */
  const three = () => [
    chat(1, "alpha"),
    chat(2, "beta", { persona: "devops", from: by(1, "task") }),
    chat(3, "alpha", { in_front: false }),
    chat(4, "beta", { persona: "devops", in_front: false }),
  ];

  it("lists the focused workspace's chats until another scope is picked", async () => {
    core(three());
    render(<App />);
    const tree = await section();

    expect(scopeOn()).toEqual(["Workspace"]);
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "1 steward 3"]));
  });

  it("lists every workspace's chats on All", async () => {
    core(three());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(3));

    await pickScope("All");
    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "1 steward 3", "1 devops 4"]),
    );
    await pickScope("Workspace");
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "1 steward 3"]));
  });

  it("remembers the scope picked for the project when the window opens it again", async () => {
    const { asked } = core(three());
    const { unmount } = render(<App />);
    await section();
    await pickScope("All");
    // Kept in the project's entry in layout.json v2 (B-11, #1696).
    const writes = () => asked.filter((one) => one.cmd === "write_layout");
    await waitFor(() => expect(writes().length).toBeGreaterThan(0));
    const document: unknown = JSON.parse(String(writes().at(-1)?.args.text));
    expect(document).toMatchObject({ projects: { [PLANE]: { chats: { scope: "all" } } } });
    unmount();
    forgetThisLaunch();
    // The next launch is handed the file the window wrote.
    (globalThis as Record<string, unknown>)[GLOBAL] = {
      layout: { path: "layout.json", found: true, document, trouble: null },
      theme: { path: "theme.json", found: false, document: null, trouble: null },
    };

    render(<App />);
    const tree = await section();
    expect(scopeOn()).toEqual(["All"]);
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
  });

  it("picks the next scope on a single arrow", async () => {
    // One Tab stop, as `Window.keyboard.test.tsx` walks it.
    core(three());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(3));
    const radios = within(scopeSwitch()).getAllByRole("radio");

    act(() => radios[0].focus());
    await userEvent.keyboard("{ArrowRight}");

    await waitFor(() => expect(scopeOn()).toEqual(["All"]));
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
  });

  it("names a chat in another workspace that needs you, by its name", async () => {
    const { move } = core(three());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(3));

    move(4, "waiting", 10, [4]);
    move(2, "waiting", 11, [4, 2]);

    // Chat 2 is listed under the chat that asked it, so only chat 4 is hidden.
    await screen.findByText("devops 4 needs you, in another workspace.");
    expect(
      screen.getByRole("button", { name: "Go to devops 4, which needs you in another workspace" }),
    ).toBeTruthy();
  });

  it("names both what the filter hides and what the scope leaves out, Go going to the first", async () => {
    const { move } = core(three());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(3));
    move(4, "waiting", 10, [4]);
    move(3, "waiting", 11, [4, 3]);

    act(() =>
      screen
        .getByRole("searchbox", { name: "Filter chats by name, persona, workspace or state" })
        .focus(),
    );
    await userEvent.keyboard("devops");

    await waitFor(() =>
      expect(document.querySelector(".chats-hidden")?.textContent).toBe(
        "steward 3 needs you, and the filter hides it. The filter hides 1 of 3 chats." +
          " devops 4 needs you, in another workspace.",
      ),
    );
    expect(
      screen.getByRole("button", { name: "Go to steward 3, which needs you and the filter hides" }),
    ).toBeTruthy();
  });

  it("names on All only what the filter hides", async () => {
    const { move } = core(three());
    render(<App />);
    const tree = await section();
    await pickScope("All");
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(4, "waiting", 10, [4]);

    // Typed with the keyboard brought to the box: jsdom lays nothing out for a pointer.
    act(() =>
      screen
        .getByRole("searchbox", { name: "Filter chats by name, persona, workspace or state" })
        .focus(),
    );
    await userEvent.keyboard("steward");

    await screen.findByText(/devops 4 needs you, and the filter hides it\./);
    expect(
      screen.getByRole("button", { name: "Go to devops 4, which needs you and the filter hides" }),
    ).toBeTruthy();
  });
});

describe("one tree style, in the Chats tree and the explorer (#1672)", () => {
  it("draws a level of either as one step in and one straight guide", async () => {
    core([
      chat(1, "alpha"),
      chat(2, "alpha", { from: by(1, "task"), label: "drop commons" }),
      chat(3, "alpha", { from: by(2, "task", "drop commons") }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "3 steward 3"]),
    );
    // The Explorer view is mounted beside Chats and hidden while Chats is open (#1673).
    // Both are the tree family's: the explorer since #2911, the Chats tree since #3198.
    const explorer = await screen.findByRole("treegrid", {
      name: "Repos and branches",
      hidden: true,
    });
    expect(tree).toHaveAttribute("data-scope", "tree");
    expect(explorer).toHaveAttribute("data-scope", "tree");

    // Each row is one step in a level, by its depth, which the family draws its guides from.
    const depth = (name: string) => row(tree, name).style.getPropertyValue("--tree-depth");
    expect([depth("steward 1"), depth("drop commons"), depth("steward 3")]).toEqual([
      "0",
      "1",
      "2",
    ]);
    expect(drawnAs(row(tree, "steward 3"), "padding-inline-start")).toBe(
      drawnAs(within(explorer).getAllByRole("row")[0], "padding-inline-start"),
    );
    // And no row is drawn inside another: no second indent.
    expect(rowAround(row(tree, "steward 3").parentElement)).toBeNull();

    // The explorer is nested, its rows stepped by their own `aria-level`. Its levels were this
    // fixture's chats until the explorer stopped drawing chats (#1673), and a chat fixture has
    // no clones, so its levels are held where there are levels to draw: `Explorer.test.tsx`
    // and `editor/BranchTree.test.tsx`.
  });
});

describe("the chat in front, as the Chats tree draws it (#1672)", () => {
  it("is drawn selected, and a row under the pointer is drawn differently", async () => {
    core([chat(1, "alpha"), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 2"]));
    expect(tree).toHaveAttribute("data-scope", "tree");

    const front = row(tree, "steward 1");
    const other = row(tree, "steward 2");
    expect(front.getAttribute("aria-current")).toBe("true");
    // Selected is its own fill and an edge; under the pointer is the window's hover.
    expect(drawnAs(front, "background")).toBe("var(--list-selected)");
    expect(drawnAs(front, "box-shadow")).toContain("var(--list-selected-edge)");
    expect(drawnAs(other, "background", { hover: true })).toBe("var(--surface-hover)");
    expect(drawnAs(other, "box-shadow", { hover: true })).toBeUndefined();
    // And the pointer over the selected row does not take its selection away.
    expect(drawnAs(front, "background", { hover: true })).toBe("var(--list-selected)");

    // Another chat brought forward is the one drawn selected.
    await userEvent.click(other);
    await waitFor(() => expect(frontTab()).toEqual(["steward 2"]));
    await waitFor(() => expect(drawnAs(other, "background")).toBe("var(--list-selected)"));
    expect(drawnAs(front, "background")).not.toBe("var(--list-selected)");
  });

  it("rings the row the keyboard is on, which is not how it says selected", async () => {
    core([chat(1, "alpha"), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    const front = row(tree, "steward 1");
    const other = row(tree, "steward 2");

    // The keyboard on a row that is not selected: a ring, and no selection's fill or edge.
    expect(drawnAs(other, "outline", { focusVisible: true })).toBe(
      "var(--focus-ring-width) solid var(--focus-ring)",
    );
    expect(drawnAs(other, "background", { focusVisible: true })).not.toBe("var(--list-selected)");
    // Selected and not focused: the fill and the edge, and no ring.
    expect(drawnAs(front, "outline")).toBe("none");
    // Both at once: each is still there.
    expect(drawnAs(front, "outline", { focusVisible: true })).toBe(
      "var(--focus-ring-width) solid var(--focus-ring)",
    );
    expect(drawnAs(front, "background", { focusVisible: true })).toBe("var(--list-selected)");
  });
});

describe("a tidy Chats list (DS-11, #1843)", () => {
  it("draws every chat as the shared tree row, named and on the arrows' way", async () => {
    core([
      chat(1, "alpha"),
      chat(2, "alpha", { from: by(1, "task"), label: "drop commons" }),
      chat(3, "alpha", { persona: null, from: by(1, "handoff") }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(3));

    for (const one of rowsOf(tree)) {
      const name = one.querySelector(".session")?.textContent ?? "";
      expect(one, name).toHaveAttribute("data-scope", "tree");
      expect(one, name).toHaveAttribute("data-part", "root");
      // Named by its chat, at its level, and one stop of the roving group (the arrows').
      expect(one.textContent, name).toContain(name);
      expect(one).toHaveAccessibleName(new RegExp(`^${name}\\b`));
      expect(one.getAttribute("aria-level"), name).not.toBeNull();
      expect(one.getAttribute("data-session"), name).not.toBeNull();
      expect(["0", "-1"], name).toContain(one.getAttribute("tabindex"));
      // The shared row's height and no padding of the Chats list's own above or below it.
      // The tree family's small row, a side view's (#3198): the chrome's height.
      expect(drawnAs(one, "min-block-size"), name).toBe("var(--size-chrome)");
      expect(drawnAs(one, "padding-block"), name).toBe("0");
      expect(drawnWith(one, "padding"), name).toBeUndefined();
    }
    // The tree's first row is the one Tab reaches; the others wait for the arrows.
    expect(rowsOf(tree).filter((one) => one.tabIndex === 0)).toHaveLength(1);
  });

  it("leads each row with the persona's mark, or a shell's, the state a dot on it (#3342)", async () => {
    core([chat(1, "alpha"), chat(2, "alpha", { persona: null, from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    const rows = rowsOf(tree);
    for (const one of rows) {
      const name = one.querySelector(".session")?.textContent ?? "";
      const lead = one.querySelector('[data-part="lead"]') as HTMLElement;
      // The lead holds the persona's mark with the state on it, in a column as wide on every row.
      expect(
        [...lead.children].map((part) => part.getAttribute("data-scope")),
        name,
      ).toEqual(["chat-mark"]);
      expect(drawnAs(lead, "inline-size"), name).toBe("var(--chats-mark)");
      const persona = lead.firstElementChild as Element;
      // Inside the grip that stands in its `who` (#5290).
      const mark = persona.querySelector('[data-part="who"] [data-scope="grip"][data-part="mark"]')
        ?.firstElementChild as Element;
      // The one icon's size (#4762, `chat-mark.css`), which the Chats list sets to its mark's.
      const sized = "var(--chat-mark-size, calc(var(--space-6) + var(--space-2)))";
      expect(drawnWith(mark, "inline-size"), name).toBe(sized);
      expect(drawnWith(mark, "block-size"), name).toBe(sized);
      const holder = tree.closest(".chats-section") as Element;
      expect(drawnWith(holder, "--chat-mark-size"), name).toBe("var(--chats-mark)");
      expect(mark.getAttribute("aria-hidden"), name).toBe("true");
      expect(persona.querySelector('[data-part="word"]'), name).not.toBeNull();
    }
    // One wears a persona's mark, the other, with no persona, a shell's.
    expect(
      rows.map(
        (one) =>
          one.querySelector('[data-part="who"] [data-scope="grip"][data-part="mark"]')
            ?.firstElementChild?.tagName,
      ),
    ).toEqual(["SPAN", "svg"]);
  });

  it("says the persona and the state in the mark's tooltip, a terminal's too (#3342)", async () => {
    const { move } = core([
      chat(1, "alpha"),
      chat(2, "alpha", { persona: null, from: by(1, "handoff") }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    move(1, "running", 10);
    move(2, "running", 11);

    const steward = row(tree, "steward 1").querySelector('[data-part="who"] .persona-mark');
    await waitFor(() => expect(tipOf(steward)).toBe("steward, working"));
    const terminal = rowsOf(tree)
      .map((one) => one.querySelector('[data-part="who"] [data-part="mark"] > svg'))
      .find((one) => one !== null);
    // Read from inside the tree (#3198), as a grid's marks are (`tipInTable`): a treegrid hands
    // the keyboard coming from outside it back to its row, so the row has it first.
    act(() => rowAround(terminal)?.focus());
    expect(tipOf(terminal)).toBe("terminal, working");
  });

  it("draws a state's mark on the persona in every state, and Can't tell where nothing is known (#5340, #6012)", async () => {
    const { move } = core([chat(1, "alpha"), chat(2, "alpha")]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    const badge = () => row(tree, "steward 1").querySelector('[data-part="badge"]');
    const mark = () => row(tree, "steward 1").querySelector('[data-part="root"]');

    // Nothing heard: Can't tell, and nothing more claimed.
    expect(mark()).toHaveAttribute("data-variant", "cant-tell");

    for (const [state, queue, drawn] of [
      ["running", 0, "working"],
      ["waiting", 0, "idle"],
      ["done", 0, "ended"],
    ] as const) {
      move(1, state, 10);
      await waitFor(() => expect(mark()).toHaveAttribute("data-variant", drawn));
      expect(badge()).not.toBeNull();
      void queue;
    }
  });

  it("draws a twist only on a row with chats under it, and its press folds without opening", async () => {
    core([
      chat(1, "alpha"),
      chat(2, "alpha", { persona: "devops", from: by(1, "task") }),
      chat(3, "alpha", { from: by(1, "handoff") }),
    ]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "1 steward 3"]));
    // No empty placeholder on a leaf, and none of the old fold at all.
    expect(tree.querySelector(".twist")).toBeNull();
    expect(row(tree, "steward 1").querySelectorAll('[data-part="twist"]')).toHaveLength(1);
    for (const leaf of ["devops 2", "steward 3"]) {
      expect(row(tree, leaf).querySelector('[data-part="twist"]'), leaf).toBeNull();
      expect(row(tree, leaf).getAttribute("aria-expanded"), leaf).toBeNull();
    }
    // The parent says it is open, and its twist hangs in the step before its name.
    expect(row(tree, "steward 1").getAttribute("aria-expanded")).toBe("true");
    const twist = twistOf(tree, "steward 1");
    expect(drawnAs(twist, "position")).toBe("absolute");

    await userEvent.click(twist);

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "1 steward 3"]));
    expect(row(tree, "steward 1").getAttribute("aria-expanded")).toBe("false");
    // Folding is all the press did: the chat in front is the one that was.
    expect(frontTab()).toEqual(["steward 1"]);
  });

  it("fills its sticky head with the panel's own fill, not the window's (#3331)", async () => {
    core([chat(1, "alpha")]);
    render(<App />);
    await section();

    // The view's top (#3342), the panel family's, drawn on the panel's fill.
    const head = screen
      .getByTestId("chats-section")
      .querySelector('[data-part="top"]') as HTMLElement;
    expect(cascadeOf("ui/panel/panel.css")(head, "background-color")).toBe("var(--panel-fill)");
    // The panel it sits in says its fill to what it holds; a theme's `panel.root.fill` writes
    // the same property (`purlis_core::theme::parts`).
    const panel = head.closest('[data-scope="panel"][data-part="root"]') as HTMLElement;
    expect(panel).not.toBeNull();
    expect(cascadeOf("ui/panel/panel.css")(panel, "--panel-fill")).toBe("var(--surface-base)");
  });

  it("keeps no empty line under the filter: its notes stand on the title's line", async () => {
    core([chat(1, "alpha"), chat(2, "alpha", { from: by(1, "handoff") })]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));

    const view = screen.getByTestId("chats-section");
    const head = view.querySelector('[data-part="top"]') as HTMLElement;
    const filter = within(view).getByRole("search", { name: "Filter the chats" });
    // The view's top, as Q1 A stacks it (#3342): the title's line, the filter, the scope, the
    // chips; nothing else, and nothing between the top and the rows.
    expect(
      [...head.children]
        .filter((one) => !one.hasAttribute("data-top-slot"))
        .map((one) => one.getAttribute("role") ?? one.className),
    ).toEqual(["chats-top", "search", "radiogroup", "group"]);
    expect(head.contains(filter)).toBe(true);
    // The notes are on the title's line, still in the tree, saying nothing.
    const notes = view.querySelector(".chats-top .chats-notes") as HTMLElement;
    expect(notes).not.toBeNull();
    expect([...notes.querySelectorAll('[role="status"]')].map((one) => one.textContent)).toEqual([
      "",
      "",
    ]);
    // And they draw no line of their own: on the title's line, one line high (`1lh`) whether
    // they say something or nothing, so their words never move a row (chats-list.e2e).
    expect(drawnWith(notes, "height")).toBe("1lh");
    expect(drawnWith(notes, "flex")).toBe("1 1 0");
  });

  it("starts the filter's text where a top-level chat's name starts, by the same tokens", async () => {
    core([chat(1, "alpha")]);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(1));
    const view = screen.getByTestId("chats-section");

    // A name: one tree step, the marks' column and the row's gap in. The e2e measures it.
    // On the tree family (#3198): the tree's inset, a small row's own, one step and the gap.
    expect(drawnWith(view, "--chats-name-at")?.replace(/\s+/g, " ")).toBe(
      "calc( var(--space-2) + var(--space-3) + var(--space-5) + var(--space-1) + var(--chats-mark) + var(--space-3) )",
    );
    expect(components(tree, "padding")).toBe("var(--space-2)");
    expect(components(tree, "--tree-step")).toBe("calc(var(--space-5) + var(--space-1))");
    expect(components(row(tree, "steward 1"), "--tree-pad")).toBe("var(--space-3)");
    expect(components(row(tree, "steward 1"), "column-gap")).toBe("var(--space-3)");
    // The filter: the field family's box with a leading glass (#1856, #2905), handed the marks'
    // column and size for its glass, and the gap that starts its text at the names, past its
    // hairline.
    const box = within(view).getByRole("searchbox");
    const holder = box.parentElement as Element;
    expect(holder).toHaveAttribute("data-scope", "text-input");
    const field = holder.parentElement as Element;
    expect(field).toHaveClass("chats-filter-box");
    expect(drawnWith(field, "--text-input-start")).toBe("var(--space-5)");
    expect(drawnWith(field, "--text-input-icon")).toBe("var(--chats-mark)");
    // Less the step the view's top stands in further than the rows (#3342).
    expect(drawnWith(field, "--text-input-gap")?.replace(/\s+/g, " ")).toBe(
      "calc( var(--chats-name-at) - 1px - var(--space-5) - var(--chats-mark) - var(--space-1) )",
    );
    const glass = view.querySelector(".chats-filter-glass") as Element;
    expect(glass.closest('[data-part="icon"]')).toHaveAttribute("aria-hidden", "true");
  });
});

/** One session in alpha, with three tasks: one in beta on a branch of its own. */
const threeTasks = () => [
  chat(1, "alpha"),
  chat(2, "alpha", { persona: "devops", from: by(1, "task") }),
  chat(3, "beta", {
    persona: "devops",
    from: by(1, "task"),
    cwd: `${PLANE}/workspaces/beta/.worktrees/api/fix-the-login`,
  }),
  chat(4, "alpha", { persona: "devops", from: by(1, "task") }),
];

describe("a chat's row moves its chat (#4764)", () => {
  it("picks its chat up for placement mode on a press of its grip, the persona's mark (#5290)", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "running", 13);
    const one = row(tree, "devops 3");
    // No Move… on the row: its persona's mark is the grip, in the chat mark's `who`, with the
    // state's badge beside it.
    expect(one.querySelector(".chat-row-place")).toBeNull();
    const grip = one.querySelector<HTMLElement>(
      '[data-scope="chat-mark"][data-part="who"] > [data-scope="grip"][data-part="root"]',
    );
    expect(grip).not.toBeNull();
    expect(grip?.querySelector(".persona-mark")).not.toBeNull();
    expect(
      grip
        ?.closest('[data-scope="chat-mark"][data-part="root"]')
        ?.querySelector('[data-part="badge"]'),
    ).not.toBeNull();
    // Inside the row, which is the control: no control itself, and nothing more is heard.
    expect(grip).not.toHaveAttribute("role");
    expect(grip).not.toHaveAttribute("tabindex");
    expect(grip?.querySelector('[data-part="dots"]')).toHaveAttribute("aria-hidden", "true");
    fireEvent.click(grip as HTMLElement);
    await waitFor(() =>
      expect(document.querySelector("[data-pane-drag-said]")?.textContent).toMatch(
        /^Picked up devops 3\. Arrow keys choose a side/,
      ),
    );
    // Drawn and said where it is seen, never inside a section that hides itself (the Inbox's
    // Notices hide with none to show, and once held this layer).
    expect(document.querySelector("[data-pane-drag-said]")?.closest("[hidden]")).toBeNull();
    // The keyboard is on placement mode's first target.
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-place-target"));
  });

  it("picks its chat up from its list's Move…, which Shift+F10 opens, and Esc gives the row back the keyboard", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "running", 13);
    const one = row(tree, "devops 3");
    // The row's own keyboard route to its list (D10): the ⋯ is the pointer's.
    act(() => one.focus());
    fireEvent.keyDown(one, { key: "F10", shiftKey: true });
    await screen.findByRole("menu");
    const place = menuRow("Move…");
    // Its key, which does the same from the row, said at the row's end.
    expect(place.querySelector('[data-part="shortcut"]')?.getAttribute("data-key")).toMatch(
      /(⌘⇧M|Ctrl\+Shift\+M)/,
    );
    await userEvent.click(place);
    await waitFor(() => expect(placingSaid()).toMatch(/^Picked up devops 3\. Arrow keys/));
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-place-target"));

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(placingSaid()).toBe("Put back. Nothing moved."));
    expect(document.activeElement).toBe(row(tree, "devops 3"));
  });
});

describe("a tab's menu places its tab (#4764)", () => {
  it("picks the tab up from its right-click's Move…, offering the strip's new place", async () => {
    core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    const tab = within(strip()).getByRole("tab", { name: /^steward 1/ });
    fireEvent.contextMenu(tab);
    await screen.findByRole("menu");
    await userEvent.click(menuRow("Move…"));
    await waitFor(() => expect(placingSaid()).toMatch(/^Picked up steward 1\. Arrow keys/));
    await waitFor(() => expect(document.activeElement).toHaveAttribute("data-place-target"));

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(placingSaid()).toBe("Put back. Nothing moved."));
    expect(document.activeElement).toBe(within(strip()).getByRole("tab", { name: /^steward 1/ }));
  });
});

/** What placement mode last told a reader (#4764). */
const placingSaid = () => document.querySelector("[data-pane-drag-said]")?.textContent ?? "";

describe("a chat's row is one line, with a hover card (#1675)", () => {
  it("draws its persona's badge with its state on it, and its name, and nothing more", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    for (const session of [1, 2, 3, 4]) move(session, "running", 10 + session);

    for (const name of ["steward 1", "devops 3"]) {
      const one = row(tree, name);
      // One line, and no second line: the name, then the state, which is drawn first and
      // heard after the name, then the persona's badge at the row's end (DS-11).
      expect(one.querySelector(".line.two")).toBeNull();
      // The tree family's row (#3198): its mark, its name and its end, in its one cell. The
      // twist is React Aria's toggle beside them.
      const cell = one.querySelector('[role="gridcell"]') as HTMLElement;
      const parts = [...cell.querySelectorAll(":scope > [data-part]")].filter(
        (part) => !part.matches('[data-part="twist"], [hidden]'),
      );
      expect(parts.map((part) => part.getAttribute("data-part"))).toEqual([
        "lead",
        "label",
        "trail",
      ]);
      // The persona's mark leads, with the state on it, and both are said (#3342): the row is
      // named by its chat, and its description says the persona and the state after it.
      expect(parts[0].children[0]).toHaveAttribute("data-scope", "chat-mark");
      expect(parts[0].querySelector('[data-part="who"] .persona-mark')).not.toBeNull();
      const persona = name.split(" ")[0];
      expect(one).toHaveAccessibleName(name);
      expect(heardOf(one)).toBe(`${name} ${persona}, working`);
      // The state is its mark on the row; its word is out of sight.
      const word = one.querySelector('[data-part="word"]') as HTMLElement;
      expect(word.textContent).toBe("working");
      expect(drawnWith(word, "clip-path")).toBe("inset(50%)");
    }
    // An open row's tasks are its rows below it: no count, no workspace, no branch beside it.
    expect(row(tree, "steward 1").querySelector(".task-count")).toBeNull();
    expect(row(tree, "devops 3").textContent).not.toContain("beta");
    expect(row(tree, "devops 3").textContent).not.toContain("fix-the-login");
    // And the details are no native tooltip.
    expect(tipOf(row(tree, "devops 3"))).toBeNull();
  });

  it("shows its details in a card under a resting pointer, and takes it down when it leaves", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    move(3, "running", 10);

    await userEvent.hover(row(tree, "devops 3"));
    const shown = await theCard();

    expect(shown).toHaveTextContent("devops 3");
    expect(shown).toHaveTextContent("working");
    expect(facts(shown)).toMatchObject({
      Persona: "devops",
      Harness: "claude",
      Workspace: "beta",
      Branch: "fix-the-login",
    });
    // The tokens are read as the card comes up, for this task alone (#1500).
    await waitFor(() => expect(card()).toHaveTextContent("Tokens: 12k in, 3k out"));

    await userEvent.unhover(row(tree, "devops 3"));
    await waitFor(() => expect(card()).toBeNull());
  });

  it("keeps the card up while the pointer crosses to it, and on it (WCAG 1.4.13)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    await userEvent.hover(row(tree, "devops 3"));
    const shown = await theCard();
    // Off the row and onto the card, as a pointer reading it goes.
    await userEvent.unhover(row(tree, "devops 3"));
    await userEvent.hover(shown);
    await new Promise((done) => setTimeout(done, CARD_LEAVE_MS * 2));
    expect(card()).toBe(shown);

    await userEvent.unhover(shown);
    await waitFor(() => expect(card()).toBeNull());
  });

  it("takes the card down when the pointer left the window, with no leave on the row (#4628)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    await userEvent.hover(row(tree, "devops 3"));
    await theCard();
    await act(async () => void fireEvent.pointerOut(document, { relatedTarget: null }));

    await waitFor(() => expect(card()).toBeNull());
  });

  it("keeps a card the keyboard raised when the pointer leaves the window (#4628)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    act(() => row(tree, "devops 2").focus());
    const shown = await theCard();
    await act(async () => void fireEvent.pointerOut(document, { relatedTarget: null }));
    await new Promise((done) => setTimeout(done, CARD_LEAVE_MS * 2));

    expect(card()).toBe(shown);
  });

  it("says a session's tasks in its card", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    for (const session of [2, 3, 4]) move(session, "running", 10 + session);

    await userEvent.hover(row(tree, "steward 1"));
    expect(facts(await theCard()).Tasks).toBe("3 working");
  });

  it("opens the card from the keyboard, once the keyboard rests on the row, and Escape closes it", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    act(() => row(tree, "devops 2").focus());
    const shown = await theCard();
    expect(shown).toHaveTextContent("devops 2");
    // What the card says is what the row is described by while it is up.
    expect(row(tree, "devops 2").getAttribute("aria-describedby")).toBe(shown.id);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(card()).toBeNull());
  });

  it("brings up no card for a press that focused the row, and does once the keyboard is used", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    await userEvent.click(row(tree, "devops 2"));
    await act(() => new Promise((done) => setTimeout(done, 1200)));
    expect(card()).toBeNull();

    // The keyboard used, then a row focused: that is a rest of the keyboard.
    await userEvent.keyboard("{Shift}");
    act(() => row(tree, "devops 3").focus());
    expect(facts(await theCard())).toMatchObject({ Workspace: "beta" });
  });

  it.each([
    ["a right-click, before the card is up", "right-click", false],
    ["its ⋯, before the card is up", "⋯", false],
    ["a right-click, with the card up", "right-click", true],
    ["its ⋯, with the card up", "⋯", true],
  ] as const)(
    "brings up no card beside the row's menu, opened by %s (#10826)",
    async (_, by, up) => {
      core(threeTasks());
      render(<App />);
      const tree = await section();
      await waitFor(() => expect(shape(tree)).toHaveLength(4));

      const one = row(tree, "devops 2");
      await userEvent.hover(one);
      if (up) expect(await theCard()).toHaveTextContent("devops 2");
      if (by === "⋯") {
        await userEvent.click(one.querySelector(".chat-more button") as HTMLElement);
      } else {
        await userEvent.pointer({ keys: "[MouseRight]", target: one });
      }
      await screen.findByRole("menu");

      // Longer than a rest: a wait the press did not end would have brought the card up by now.
      await act(() => new Promise((done) => setTimeout(done, CARD_DELAY_MS + 200)));
      expect(card()).toBeNull();
      expect(screen.getByRole("menu")).toBeInTheDocument();
    },
  );

  it("has one card up at a time: the keyboard's goes when the pointer brings up another (#1687)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    // The keyboard rests on one row, and its card comes up.
    await userEvent.keyboard("{Shift}");
    act(() => row(tree, "devops 2").focus());
    expect(await theCard()).toHaveTextContent("devops 2");

    // The pointer rests on another: its card, and that one alone.
    await userEvent.hover(row(tree, "devops 3"));
    await waitFor(() => expect(card()).toHaveTextContent("devops 3"));
    expect(screen.getAllByRole("tooltip")).toHaveLength(1);
    expect(row(tree, "devops 2").getAttribute("aria-describedby")).toBeNull();
  });

  it("brings the next row's card up at once while one is up, as an editor's hovers do (#1687)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    await userEvent.hover(row(tree, "devops 2"));
    expect(await theCard()).toHaveTextContent("devops 2");

    // From one row to the next: no second wait.
    await userEvent.unhover(row(tree, "devops 2"));
    await userEvent.hover(row(tree, "devops 3"));
    await new Promise((done) => setTimeout(done, CARD_DELAY_MS / 5));
    expect(card()).toHaveTextContent("devops 3");
    expect(screen.getAllByRole("tooltip")).toHaveLength(1);

    // Once every card has been down a while, a row is rested on again before its card comes.
    await userEvent.unhover(row(tree, "devops 3"));
    await waitFor(() => expect(card()).toBeNull());
    await new Promise((done) => setTimeout(done, CARD_SKIP_MS * 2));
    await userEvent.hover(row(tree, "devops 4"));
    await new Promise((done) => setTimeout(done, CARD_DELAY_MS / 5));
    expect(card()).toBeNull();
    expect(await theCard()).toHaveTextContent("devops 4");
  });

  it("still waits for the keyboard while a card is up: only the pointer skips the rest (#1687)", async () => {
    core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));

    await userEvent.hover(row(tree, "devops 2"));
    expect(await theCard()).toHaveTextContent("devops 2");

    // The keyboard comes to another row while that card is up: no card at once for it.
    await userEvent.keyboard("{Shift}");
    act(() => row(tree, "devops 3").focus());
    await new Promise((done) => setTimeout(done, CARD_DELAY_MS / 5));
    expect(card()?.textContent ?? "").not.toContain("devops 3");

    // It still comes, after the whole rest, and alone.
    await waitFor(() => expect(card()).toHaveTextContent("devops 3"));
    expect(screen.getAllByRole("tooltip")).toHaveLength(1);
  });

  it("shows a folded chat's tasks as a small count, and an open one's as its rows with guides", async () => {
    const { move } = core(threeTasks());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    for (const session of [2, 3, 4]) move(session, "running", 10 + session);

    // Open: the tasks are rows a level in, each under the session's guide.
    expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "2 devops 3", "2 devops 4"]);
    // A level in, under the session's guide, which the family draws from its depth.
    expect(row(tree, "devops 3").style.getPropertyValue("--tree-depth")).toBe("1");
    expect(row(tree, "steward 1").querySelector(".task-count")).toBeNull();

    await userEvent.click(twistOf(tree, "steward 1"));

    expect(shape(tree)).toEqual(["1 steward 1"]);
    const count = row(tree, "steward 1").querySelector(".task-count");
    expect(count?.querySelector('[aria-hidden="true"]')?.textContent).toBe("3");
    // Heard as what it counts.
    expect(count).toHaveTextContent("3 tasks");
  });

  it("opens the rows above a task that needed you before its row was listed", async () => {
    const open = [chat(1, "alpha"), chat(2, "alpha", { persona: "devops", from: by(1, "task") })];
    const { arrive, move } = core(open);
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(2));
    // The click leaves the focus on the list, which is not the keyboard's and holds nothing.
    focusIsNotTheKeyboards();
    await userEvent.click(twistOf(tree, "steward 1"));
    expect(shape(tree)).toEqual(["1 steward 1"]);
    // The pointer leaves the list, which holds no arrival back then (V100-47).
    fireEvent.pointerLeave(tree.closest(".chats-list") as HTMLElement);

    // The board says a task needs you before the list has a row for it.
    move(3, "waiting", 10, [3]);
    open.push(chat(3, "alpha", { persona: "devops", from: by(1, "task") }));
    arrive(open[2]);

    await waitFor(() => expect(shape(tree)).toEqual(["1 steward 1", "2 devops 2", "2 devops 3"]));
  });

  it("opens the rows above a task that comes to need you, under a fold set by hand", async () => {
    const { move } = core(threeDeep());
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(shape(tree)).toHaveLength(4));
    await userEvent.click(twistOf(tree, "steward 1"));
    expect(shape(tree)).toEqual(["1 steward 1", "1 steward 4"]);

    move(3, "waiting", 10, [3]);

    await waitFor(() =>
      expect(shape(tree)).toEqual(["1 steward 1", "2 drop commons", "3 devops 3", "1 steward 4"]),
    );
    // Opened once, for the asking: a fold set again afterwards is the person's, and holds.
    await userEvent.click(twistOf(tree, "steward 1"));
    expect(shape(tree)).toEqual(["1 steward 1", "1 steward 4"]);
    move(3, "waiting", 11, [3]);
    expect(shape(tree)).toEqual(["1 steward 1", "1 steward 4"]);
    expect(rolledUp(tree, "steward 1")?.getAttribute("data-leads-to")).toBe("3");
  });
});
