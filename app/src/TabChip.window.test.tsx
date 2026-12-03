// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode, useEffect, useRef } from "react";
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
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { FinishedTask, Moved, OpenChat } from "./bindings";
import type { State } from "./chatState";
import { facts } from "./chatCard.testkit";
import { CARD_DELAY_MS } from "./ChatsSection";
import { forgetKeyboard } from "./paneKeyboard";
import { forgetThisLaunch } from "./regions";
import { GRACE_MS, REST_MS } from "./tabTasks";
import { goToWorkspace, stripNamed } from "./test-strips";
import { hoverPlacementOf, hoverTipOf } from "./ui/tooltip/tooltip.testkit";
import { heard } from "./frame.testkit";
import { onTheWire } from "./chatEvents.testkit";
import { openTasksMenu } from "./paneTasks.testkit";
import { aTabForEachChat } from "./laidOut.testkit";
import { findTree, rowsOf } from "./ui/tree/tree.testkit";

/**
 * **A chat's tab wears a chip of its tasks, which opens the menu to switch between them**
 * (#1487), against the whole window and a core that is a fixture, as
 * `TaskInTab.window.test.tsx` has it: a task is a chat whose `from` says `task: true`.
 *
 * What a pointer does over the real strip, and how wide a tab is, are the scenario spec's
 * (`e2e/specs/tab-chip.e2e.ts`): jsdom lays nothing out.
 */

/** Which tabs' chips were drawn, by their session's number: the render count (SC-3). */
const chips = vi.hoisted(() => ({ drawn: [] as number[] }));

vi.mock("./tabTasks", async (original) => {
  const real = await original<typeof import("./tabTasks")>();
  return {
    ...real,
    // A chip counts once each time it is drawn, and nothing else counts.
    countsOf: (...args: Parameters<typeof real.countsOf>) => {
      chips.drawn.push(args[0][0]?.session ?? -1);
      return real.countsOf(...args);
    },
  };
});

vi.mock("./SessionPane", async () => {
  const { invoke } = await import("@tauri-apps/api/core");
  const { paneDrawn } = await import("./paneKeyboard");
  return {
    /** A pane that takes the keyboard when the window gives it, as a terminal does, and sends
     *  what is typed in it to its own session, as a terminal does. */
    SessionPane: ({ plane, session }: { plane: string; session: number }) => {
      const pane = useRef<HTMLDivElement>(null);
      useEffect(() => paneDrawn(plane, session, () => pane.current?.focus()), [plane, session]);
      return (
        <div
          data-testid="pane"
          data-session={session}
          data-chat-keyboard=""
          tabIndex={-1}
          ref={pane}
          onKeyDown={(event) => void invoke("send_input", { plane, session, text: event.key })}
        >
          session {session}
        </div>
      );
    },
  };
});

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";

type Lineage = NonNullable<OpenChat["from"]>;
type Listed = OpenChat & { workspace: string };

function chat(session: number, workspace: string, more: Partial<OpenChat> = {}): Listed {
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

function taskOf(asker: number, more: Partial<Lineage> = {}): Lineage {
  return {
    chat: asker,
    name: `steward ${asker}`,
    workspace: "alpha",
    task: true,
    tab: false,
    reported: false,
    unreported: false,
    ...more,
  };
}

function asListed(one: Listed): OpenChat {
  const sent: OpenChat & { workspace?: string } = { ...one };
  delete sent.workspace;
  return sent;
}

type Asked = { cmd: string; args: Record<string, unknown> };

/** A finished task of chat `asker`, as the core lists one. */
function finishedTask(asker: number, name: string, more: Partial<FinishedTask> = {}): FinishedTask {
  return {
    id: `${asker}-${name}`,
    asker,
    name,
    persona: "devops",
    chat: null,
    chat_id: null,
    did_not_start: false,
    attempts: 0,
    waits: null,
    how: "done",
    outcome: "done",
    folds: true,
    report: `What ${name} found.`,
    changed: null,
    ended: null,
    place: "alpha",
    branch: null,
    reopens: false,
    not_reopened: null,
    ...more,
  };
}

/** The task questions the asks registry lists as with their asking chat (#4564). */
let withAskingChat: { session: number; asker: string; since: number }[] = [];

function core(open: Listed[], finished: FinishedTask[] = []) {
  const asked: Asked[] = [];
  /** Every tab as the window last said it (`window_layout`, #4751): a reload is answered it.
   *  Before the window has said any, the layout stored gives a tab to each chat its lineage
   *  says has one (#4758): a task sits in its asker's chip until the person opens it. */
  let laidOut: unknown = aTabForEachChat(
    open.filter((one) => one.from?.tab !== false),
    (session) => open.find((one) => one.session === session)?.workspace ?? null,
  );
  const listeners = new Map<string, number[]>();
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: a });
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      listeners.set(event, [...(listeners.get(event) ?? []), handler]);
      return 1;
    }
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "asks_waiting") return { plane: PLANE, asks: [], with_asking_chat: withAskingChat };
    if (cmd === "opened_chats") return open.map(asListed);
    if (cmd === "window_layout") {
      // The core keeps every tab as the window last said it (#4751), and a reload asks for it.
      laidOut = a.layout;
      return null;
    }
    if (cmd === "reopened_layout") return laidOut;
    if (cmd === "dispatch_grants_needed") return [];
    // The Brief panel's read (#1494): this core holds no dispatch records.
    if (cmd === "task_brief") throw "This project holds no record of that task.";
    // The question a task asking its asker is paused on (#1551).
    if (cmd === "task_question") {
      const one = open.find((chat) => chat.session === a.session);
      return withAskingChat.some((asking) => asking.session === one?.session) && one?.from
        ? { task: one.label, asked: one.from.name, number: 2, question: "Which branch?" }
        : null;
    }
    if (cmd === "vault_refusals") return [];
    if (cmd === "owed_restarts") return [];
    if (cmd === "finished_tasks") return [...finished];
    if (cmd === "stopping_chats") return [];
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
    return null;
  });
  const said = async (event: string, payload: unknown) => {
    [event, payload] = onTheWire(event, payload);
    const handlers = listeners.get(event) ?? [];
    if (handlers.length === 0) throw new Error(`the window is not listening for ${event}`);
    await act(async () => {
      for (const handler of handlers) heard(handler, { event, id: 1, payload });
      await Promise.resolve();
    });
  };
  /** The core says the rows changed, and the window reads its list again. */
  const rowsChanged = () =>
    said("plane-changed", {
      plane: PLANE,
      changes: [{ kind: "chats", workspace: null, persona: null, path: "" }],
      answers: [{ answer: "sidebar" }],
    });
  return {
    asked,
    open,
    rowsChanged,
    said,
    /** Task `session` reported `outcome` to the chat that asked, and the core says so. */
    reported: async (session: number, outcome: string) => {
      const one = open.find((chat) => chat.session === session);
      if (!one?.from) throw new Error(`chat ${session} is no task`);
      one.from = { ...one.from, reported: true, outcome };
      await rowsChanged();
    },
    /** Task `session` ended at its report: its chat is gone from the list, and `row` is its
     *  finished row under the chat that asked. */
    finishes: async (session: number, row: FinishedTask) => {
      open.splice(
        open.findIndex((chat) => chat.session === session),
        1,
      );
      finished.push(row);
      await said("chat-stop", { plane: PLANE, session, phase: "stopped" });
      await rowsChanged();
    },
    /** The core says chat `session`'s stop has ended it: it is gone from what the core lists. */
    ended: async (session: number) => {
      open.splice(
        open.findIndex((chat) => chat.session === session),
        1,
      );
      await said("chat-stop", { plane: PLANE, session, phase: "stopped" });
    },
    /** The core says chat `session` moved to `state`, with `queue` asking for the person. */
    move: async (session: number, state: State, at: number, queue: number[] = []) => {
      const moved: Moved = {
        plane: PLANE,
        session,
        state,
        needs_you: queue.includes(session),
        queue,
        moved_at: at,
        sequence: at,
        reports: [],
        refusals: [],
        children: [],
        needs: null,
        stopped: null,
      };
      await said("chat-moved", moved);
    },
  };
}

const section = () => findTree("Chats of this project");
/** The chats' rows of the tree: not their finished tasks', which are rows too (#3198). */
const treeRows = (tree: HTMLElement) =>
  rowsOf(tree).filter((one) => one.classList.contains("chat"));
const treeRow = (tree: HTMLElement, name: string) => {
  const found = treeRows(tree).find((one) => one.querySelector(".session")?.textContent === name);
  if (found === undefined) throw new Error(`no row is named ${name}`);
  return found;
};

const strip = () => stripNamed("Tabs");

/** The tab of the session called `name`. */
const tab = (name: string) => {
  const found = within(strip())
    .getAllByRole("tab")
    .find((one) => one.querySelector(".tab-name")?.textContent === name);
  if (found === undefined) throw new Error(`no tab is ${name}'s`);
  return found;
};

/** The cell of the strip that chat's tab is drawn in: the tab, its chip and its close. */
const cell = (name: string) => tab(name).closest<HTMLElement>(".tab") as HTMLElement;

/** What a tasks button is described by: its counts, in words. */
const describedAs = (button: Element) =>
  document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent ?? "";

/** **The tasks button of chat `name`** (#5341): the state word on the head of the pane showing
 *  it, which says its counts as its description and opens its menu. A tab draws none. */
const chip = (name: string) =>
  [...document.querySelectorAll<HTMLElement>('.pane-state-mark [aria-haspopup="menu"]')].find(
    (one) => describedAs(one).startsWith(`Tasks of ${name}`),
  ) ?? null;

/** The chip, which is there. */
const theChip = (name: string) => {
  const found = chip(name);
  if (found === null) throw new Error(`${name}'s tab wears no chip`);
  return found;
};

/**
 * A press of a chip, as a click and nothing before it. `userEvent` sends a pointer going down
 * first, at 0,0 where jsdom lays everything out, and the window's region dividers take that
 * as a press on a divider and take the keyboard: a thing no real pointer on a chip does.
 */
const press = (on: Element) => fireEvent.click(on);

/** The hand on a session's chip, where it wears one. */
const hand = (name: string) => within(cell(name)).queryByRole("button", { name: /needs? you\./ });

/** The menu that is open, if one is. */
const menu = () => screen.queryByRole("menu", { name: /^Tasks of / });

/** The summary at the foot of the open menu (#5341). */
const summary = () =>
  within(
    (menu() as HTMLElement).closest('[data-scope="popover"][data-part="root"]') as HTMLElement,
  ).getByTestId("tasks-summary");

/** Every menu that is open, by whose tasks it names. */
const menus = () => screen.queryAllByRole("menu").map((one) => one.getAttribute("aria-label"));

/** The open menu's rows, as a person reads each: its chats and its fold. The one line that
 *  opens the ways to end a task (#1488) is not a chat's, and is held in `TaskEnd.window.test.tsx`. */
const lines = () =>
  within(menu() as HTMLElement)
    .getAllByRole("menuitem")
    // The lines that are no chat's: the ways to end a task, and the session's Activity.
    .filter(
      (item) =>
        !item.classList.contains("tasks-menu-end") &&
        !item.classList.contains("tasks-menu-activity"),
    )
    .map((item) => item.textContent?.replace(/\s+/g, " ").trim());

const line = (name: string) => {
  const found = within(menu() as HTMLElement)
    .getAllByRole("menuitem")
    .find((item) => item.querySelector(".name")?.textContent === name);
  if (found === undefined) throw new Error(`the menu has no line for ${name}`);
  return found;
};

/** The sessions the panes on screen show, left to right. */
const onScreen = () =>
  screen.queryAllByTestId("pane").map((pane) => Number(pane.getAttribute("data-session")));

const pane = (session: number) => {
  const found = screen.queryAllByTestId("pane").find((one) => one.dataset.session === `${session}`);
  if (found === undefined) throw new Error(`no pane shows ${session}`);
  return found;
};

const commandsOf = (asked: Asked[], cmd: string) =>
  asked.filter((one) => one.cmd === cmd).map((one) => one.args);

/**
 * steward 1 in alpha dispatched three tasks: talk (4) and sweep (5) in alpha, probe (6) in
 * beta. talk dispatched deep (7). steward 2 is another session in alpha, with no tasks.
 */
const withTasks = () => [
  chat(1, "alpha"),
  chat(2, "alpha"),
  chat(4, "alpha", { persona: "devops", label: "talk", from: taskOf(1) }),
  chat(5, "alpha", { persona: "devops", label: "sweep", from: taskOf(1) }),
  chat(6, "beta", { persona: "devops", label: "probe", from: taskOf(1) }),
  chat(7, "alpha", { persona: "devops", label: "deep", from: taskOf(4, { name: "talk" }) }),
];

/** The window, drawn, with every chat of `open` listed. */
async function drawn(open: Listed[], finished: FinishedTask[] = []) {
  const held = core(open, finished);
  render(<App />);
  const tree = await section();
  await waitFor(() => expect(treeRows(tree)).toHaveLength(open.length));
  return { ...held, tree };
}

/** A key pressed with the chord the window's own keys take here: Ctrl+Shift, off a Mac. */
const chord = (key: string, code?: string) =>
  fireEvent.keyDown(document.activeElement ?? document.body, {
    key,
    code,
    ctrlKey: true,
    shiftKey: true,
  });

/** Only the clocks a rest and a grace run on, so the window's own promises still settle, and
 *  the frames: a menu takes the keyboard on one (`focusSafely`), which `pass` has to run, or
 *  whether it landed hangs on what real time the test before left running (#4628). */
const fakeClocks = (more: { shouldAdvanceTime?: boolean } = {}) =>
  vi.useFakeTimers({
    toFake: [
      "setTimeout",
      "clearTimeout",
      "setInterval",
      "clearInterval",
      "requestAnimationFrame",
      "cancelAnimationFrame",
      "Date",
    ],
    ...more,
  });

const pass = (ms: number) => act(() => void vi.advanceTimersByTime(ms));

/** The pointer comes onto `on` and moves a little, as a hand brings a mouse onto a thing. A
 *  rest is counted from that move: coming on alone is what the engine also sends when the
 *  thing moved under a pointer that did not. */
const over = (on: Element, at = { clientX: 10, clientY: 10 }) => {
  fireEvent.pointerEnter(on, { pointerType: "mouse", ...at });
  fireEvent.pointerMove(on, { pointerType: "mouse", ...at, clientX: at.clientX + 2 });
};
const off = (on: Element) => fireEvent.pointerLeave(on, { pointerType: "mouse" });

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
  forgetKeyboard();
  chips.drawn.length = 0;
});
afterEach(() => {
  withAskingChat = [];
  cleanup();
  // A focused element taken out of the page starts jsdom's frame loop (31's focus fixup) on
  // whatever `setInterval` is the global then. Under the fake clocks that is a fake one, which
  // giving the real clocks back would drop with the loop still marked as running, and no frame
  // would come again in this file (jsdom/jsdom#4455, not to be fixed there). So the fake clocks
  // run one frame first, and the loop ends itself.
  if (vi.isFakeTimers()) vi.advanceTimersByTime(20);
  vi.useRealTimers();
  clearMocks();
});

/** The state button on the head of the pane in front: the one that opens its chat's tasks. */
const headTasks = () => {
  const found = document.querySelector<HTMLElement>(
    '.pane-frame[data-focused] .pane-state-mark [aria-haspopup="menu"]',
  );
  if (found === null) throw new Error("the head in front has no tasks button");
  return found;
};

describe("what a tab shows of its tasks (#5341)", () => {
  it("draws no count on a tab: its tasks are on its chat's head", async () => {
    await drawn(withTasks());

    expect(cell("steward 1").querySelector("[data-count]")).toBeNull();
    expect(within(cell("steward 1")).queryByRole("button", { name: /^Tasks of / })).toBeNull();
    // The head says the chat's state, and that word is the button its menu opens from.
    expect(headTasks()).toHaveAccessibleDescription("Tasks of steward 1: 4 working");
    expect(headTasks().closest(".pane-state-mark")?.querySelector(".shown-state")).not.toBeNull();
  });

  it("opens the tasks menu from the head's state button: each task, End a task, Activity and its summary", async () => {
    await drawn(withTasks());

    press(headTasks());

    const open = await waitFor(() => {
      const found = menu();
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(open).toHaveAccessibleName("Tasks of steward 1");
    expect(lines()).toEqual(
      ["steward 1", "talk", "deep", "sweep", "probe"].map((name) => expect.stringContaining(name)),
    );
    expect(within(open).getByRole("menuitem", { name: "End a task" })).toBeTruthy();
    expect(within(open).getByRole("menuitem", { name: "Activity" })).toBeTruthy();
    // Its summary, at the foot of the surface the menu stands on, under its rows.
    const surface = open.closest<HTMLElement>('[data-scope="popover"][data-part="root"]');
    expect(within(surface as HTMLElement).getByTestId("tasks-summary").textContent).toMatch(
      /4 working/,
    );
  });

  it("opens the same menu on ⌘⇧J", async () => {
    await drawn(withTasks());
    pane(1).focus();

    chord("J", "KeyJ");

    await waitFor(() => expect(menu()).not.toBeNull());
    expect(
      within(menu() as HTMLElement).getByRole("menuitem", { name: "End a task" }),
    ).toBeTruthy();
    expect(screen.queryAllByRole("menu")).toHaveLength(1);
  });

  it("says on a tab's hover how many tasks are running", async () => {
    const { ended } = await drawn(withTasks());
    // A task whose program has ended runs no more.
    await ended(7);

    // Under the chat's number and name (#6212).
    expect(await hoverTipOf(tab("steward 1"))).toBe("#1 · steward 1\n3 tasks running");
  });

  it("keeps a chat with no tasks' head as it was: its state, and no menu", async () => {
    await drawn([chat(1, "alpha"), chat(2, "alpha")]);

    expect(
      document.querySelector('.pane-frame[data-focused] .pane-state-mark [aria-haspopup="menu"]'),
    ).toBeNull();
  });
});

describe("the chip on a chat's tab", () => {
  it("is not worn by a tab with no tasks, which is drawn as it always was", async () => {
    // What a tab's cell holds in a window where nothing has a task.
    await drawn([chat(1, "alpha"), chat(2, "alpha")]);
    const shape = (name: string) =>
      [...cell(name).children].map((child) => `${child.tagName}.${child.className}`);
    const before = shape("steward 2");
    const said = tab("steward 2").textContent;
    cleanup();
    clearMocks();

    await drawn(withTasks());

    expect(chip("steward 2")).toBeNull();
    expect(cell("steward 2").querySelector(".tab-tasks")).toBeNull();
    expect(shape("steward 2")).toEqual(before);
    expect(tab("steward 2").textContent).toBe(said);
    // And the tab beside it, which has tasks, wears one.
    expect(chip("steward 1")).not.toBeNull();
  });

  it("counts its tasks by how they stand, each count with its state's shape", async () => {
    const { move, reported } = await drawn(withTasks());
    await move(4, "running", 1);
    await move(5, "running", 2);
    await reported(6, "failed");
    await reported(7, "done");

    const worn = theChip("steward 1");
    expect(describedAs(worn)).toBe("Tasks of steward 1: 2 working, 1 failed, 1 done");
    // Drawn in its menu's summary, each count with its state's shape.
    press(worn);
    expect(
      [...summary().querySelectorAll("[data-count]")].map(
        (count) => `${count.getAttribute("data-count")} ${count.textContent}`,
      ),
    ).toEqual(["working 2", "failed 1", "done 1"]);
  });

  it("counts a task that is idle or needs you as waiting, and never as working", async () => {
    const { move } = await drawn(withTasks());
    await move(4, "running", 1);
    await move(5, "waiting", 2);
    await move(6, "waiting", 3, [6]);

    const worn = theChip("steward 1");
    // talk works, deep has said nothing yet (its program runs); sweep is idle, probe needs you.
    expect(describedAs(worn)).toBe("Tasks of steward 1: 2 working, 2 waiting");
    press(worn);
    expect(
      [...summary().querySelectorAll("[data-count]")].map((count) =>
        count.getAttribute("data-count"),
      ),
    ).toEqual(["working", "waiting"]);
    press(worn);

    // And when every task is waiting, no ring is drawn at all.
    await move(4, "waiting", 4, [6]);
    await move(7, "waiting", 5, [6]);
    expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 4 waiting");
    press(theChip("steward 1"));
    expect(summary().querySelector('[data-count="working"]')).toBeNull();
  });

  it("draws nothing for a count of none", async () => {
    await drawn(withTasks());

    const worn = theChip("steward 1");
    expect(describedAs(worn)).toBe("Tasks of steward 1: 4 working");
    press(worn);
    expect(summary().querySelectorAll("[data-count]")).toHaveLength(1);
  });

  it("moves its counts as its tasks move, with nothing pressed", async () => {
    const { move, reported, ended } = await drawn(withTasks());
    expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 4 working");

    await reported(5, "done");
    expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 3 working, 1 done");

    // A task whose program ended while it still owed its report: ended without one.
    await move(6, "failed", 3);
    expect(describedAs(theChip("steward 1"))).toBe(
      "Tasks of steward 1: 2 working, 1 failed, 1 done",
    );

    // And one that is gone from the list is counted no more.
    await ended(5);
    await waitFor(() =>
      expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 2 working, 1 failed"),
    );
  });

  it("wears the hand for a task that needs you off screen, and a press goes to that task", async () => {
    const { move } = await drawn(withTasks());
    expect(hand("steward 1")).toBeNull();

    await move(5, "waiting", 1, [5]);

    const worn = hand("steward 1");
    expect(worn?.getAttribute("aria-label")).toBe("sweep needs you. Go to sweep");
    // The plain mark the tab's own button wore is gone: the hand is the chip's, and pressed.
    expect(within(tab("steward 1")).queryByRole("img", { name: /needs you/ })).toBeNull();

    await userEvent.click(worn as HTMLElement);

    await waitFor(() => expect(onScreen()).toEqual([5]));
    expect(document.activeElement).toBe(pane(5));
    // It is on screen now, in the focused pane (#4757): the tab is named for it and wears no
    // hand for it. And the pane stays on it.
    expect(hand("sweep")).toBeNull();
    await move(5, "running", 2, []);
    expect(onScreen()).toEqual([5]);
  });

  it("goes to the one that has waited longest, and says how many more wait", async () => {
    const { move } = await drawn(withTasks());
    await move(6, "waiting", 1, [6]);
    await move(4, "waiting", 2, [6, 4]);

    expect(hand("steward 1")?.getAttribute("aria-label")).toBe(
      "probe and 1 more need you. Go to probe",
    );
    await userEvent.click(hand("steward 1") as HTMLElement);

    // probe works in beta: the press brings beta's strip forward with it and shows probe in a
    // pane there (#4757). Steward 1's tab stays on alpha's strip, still showing steward 1.
    await waitFor(() => expect(onScreen()).toEqual([6]));
    expect(tab("probe")).toBeTruthy();
    // Back on alpha, beta's strip is not drawn, so probe is off screen again and still first.
    await goToWorkspace("alpha");
    await waitFor(() => expect(onScreen()).toEqual([1]));
    expect(hand("steward 1")?.getAttribute("aria-label")).toBe(
      "probe and 1 more need you. Go to probe",
    );
  });
});

describe("the menu a chip opens", () => {
  it("lists the session's own chat first, then its tasks under who asked for them", async () => {
    const { move } = await drawn(withTasks());
    await move(1, "waiting", 1);
    await move(4, "running", 2);

    press(theChip("steward 1"));

    expect(lines()).toEqual([
      // Its turn has ended while the four tasks below it work: the word its row says, from
      // the one reading the Chats list takes too (#1491).
      "steward 1, shown now waiting on 4 tasks",
      "talk working",
      "deep, asked by talk running (no detail from claude)",
      "sweep running (no detail from claude)",
      "probe in beta running (no detail from claude)",
    ]);
    const levels = within(menu() as HTMLElement)
      .getAllByRole("menuitem")
      .map((item) => item.getAttribute("data-level"));
    // The last two are the line that opens the ways to end a task and the session's Activity
    // (#1495): no chat's, and at no level.
    expect(levels).toEqual(["1", "2", "3", "2", "2", null, null]);
    // Each wears its persona's mark, and the chat the tab shows now is marked.
    expect(line("steward 1").hasAttribute("data-current")).toBe(true);
    expect(line("talk").hasAttribute("data-current")).toBe(false);
    expect(line("talk").querySelector(".shown-state .word")?.textContent).toBe("working");
  });

  it("says how long a chat has been in its state, only where the window saw it begin", async () => {
    // The clocks are pretended from the start, and run on while the window is drawn: the one
    // tick every row's time is read on has to be one of them.
    fakeClocks({ shouldAdvanceTime: true });
    const { tree, move } = await drawn(withTasks());
    await move(4, "running", 1);
    await move(5, "running", 2);
    // The first word about talk told the window nothing of when it began. Its next does.
    await move(4, "waiting", 3);
    // A row's time is read on one tick for every row, twice a minute: two and a half minutes
    // on, the last tick was at two minutes or later.
    pass(150_000);

    press(theChip("steward 1"));

    expect(line("talk").querySelector(".since")?.textContent).toBe("2m");
    expect(line("sweep").querySelector(".since")).toBeNull();
    expect(line("probe").querySelector(".since")).toBeNull();
    // One clock: the Chats list's own row's card says the same time of the same chat (#1675).
    // `press` is a screen reader's press: the menu's hand-on of the keyboard, a frame later, first.
    pass(50);
    act(() => treeRow(tree, "talk").focus());
    pass(CARD_DELAY_MS);
    expect(facts(screen.getByRole("tooltip"))["In this state"]).toBe("2m");
  });

  it("shows the row picked in the focused pane, closes, and puts the keyboard in that chat", async () => {
    const { asked } = await drawn(withTasks());
    await openTasksMenu("steward 1", "talk");

    await userEvent.click(line("sweep"));

    await waitFor(() => expect(onScreen()).toEqual([5]));
    expect(menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane(5)));
    // No tab was added, and the core was told of none. A line is a press (#4757): sweep took
    // steward 1's place in the pane, and the tab is named for it. (Where the menu marks the
    // chat on screen is "opens the fold by itself", below.)
    expect(within(strip()).getAllByRole("tab")).toHaveLength(2);
    expect(commandsOf(asked, "open_chat_tab")).toEqual([]);
    expect(tab("sweep")).toBeTruthy();
  });

  it("folds done and cancelled into Finished (n), and leaves a failure a row of its own", async () => {
    const { reported } = await drawn(withTasks());
    await reported(5, "done");
    await reported(6, "cancelled");
    await reported(7, "failed");

    press(theChip("steward 1"));

    expect(lines()).toEqual([
      "steward 1, shown now running (no detail from claude)",
      "talk running (no detail from claude)",
      "deep, asked by talk failed",
      "Finished (2)",
    ]);
    const fold = within(menu() as HTMLElement).getByRole("menuitem", { name: "Finished (2)" });
    expect(fold.getAttribute("aria-expanded")).toBe("false");

    // Unfolding keeps the menu, and a finished task can still be gone to.
    await userEvent.click(fold);
    expect(lines()).toEqual([
      "steward 1, shown now running (no detail from claude)",
      "talk running (no detail from claude)",
      "deep, asked by talk failed",
      "Finished (2)",
      "sweep done",
      "probe in beta cancelled",
    ]);
    await userEvent.click(line("sweep"));
    await waitFor(() => expect(onScreen()).toEqual([5]));
  });

  it("marks the chat its own pane shows, and not a task shown in the pane beside it", async () => {
    const { tree } = await drawn(withTasks());
    // Beside its session (Space), so steward 1 keeps its pane: a plain press would show sweep
    // in steward 1's place (#4757).
    treeRow(tree, "sweep").focus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(onScreen()).toEqual([1, 5]));

    press(theChip("steward 1"));

    expect(line("steward 1").hasAttribute("data-current")).toBe(true);
    expect(line("sweep").hasAttribute("data-current")).toBe(false);
  });
});

describe("what the menu says of the work (#1493, #1494, #1495)", () => {
  it("says on a working task's line what it is doing, and nothing on a line that is not", async () => {
    const { move, said } = await drawn(withTasks());
    await move(4, "running", 1);
    await said("chat-doing", {
      plane: PLANE,
      session: 4,
      sequence: 1,
      doing: { kind: "command", name: "cargo", count: 0, over: false },
    });

    press(theChip("steward 1"));

    await waitFor(() =>
      expect(line("talk").querySelector(".doing .chat-doing")?.textContent).toBe("running cargo"),
    );
    // One line, and out of what a screen reader is told of the line: its name says it.
    expect(line("talk").querySelector(".chat-doing")?.getAttribute("aria-hidden")).toBe("true");
    expect(line("sweep").querySelector(".chat-doing")).toBeNull();
    // The line is described by it (#1551), asked for, never announced, as a Chats-list row is;
    // by an id of the menu's own, since the row's is the row's.
    expect(line("talk")).toHaveAccessibleDescription("running cargo");
    expect(line("sweep")).toHaveAccessibleDescription("");
    const ids = [...document.querySelectorAll(".chat-doing[id]")].map((one) => one.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  // #3361: a strip's tooltips stand below it, read from where the target stands, so a menu
  // the strip opens (portalled out of it) keeps its targets' tooltips at their end (R166).
  it("stands the strip's tooltips below it, and the menu it opens keeps them beside", async () => {
    await drawn(withTasks());
    const plus = screen.getByRole("button", { name: "New tab" });
    expect(["bottom", "top"]).toContain(await hoverPlacementOf(plus));
    press(theChip("steward 1"));
    const brief = line("talk").querySelector<HTMLElement>('[data-says="Brief of talk"]');
    expect(["right", "left"]).toContain(await hoverPlacementOf(brief));
  });

  it("opens a task's Brief from the end of its line, and the session's own has none", async () => {
    await drawn(withTasks());
    press(theChip("steward 1"));

    expect(line("steward 1").querySelector('[data-says^="Brief of"]')).toBeNull();
    const brief = line("talk").querySelector<HTMLElement>('[data-says="Brief of talk"]');
    expect(brief).not.toBeNull();
    // The pointer's button names the keyboard's way to the same panel.
    expect(await hoverTipOf(brief)).toBe("Brief of talkAlso in its row's menu in the Chats list");
    press(brief as HTMLElement);

    expect(await screen.findByRole("dialog", { name: /Brief of talk/ })).toBeTruthy();
    expect(menu()).toBeNull();
  });

  it("answers an asking task's question from the end of its line, and offers it on no other", async () => {
    // The registry says task 4's question is with its asking chat (#4564).
    withAskingChat = [{ session: 4, asker: "steward 1", since: 1 }];
    const { asked } = await drawn(withTasks());
    press(theChip("steward 1"));
    await waitFor(() =>
      expect(line("talk").querySelector(`[data-says="Answer talk's question"]`)).not.toBeNull(),
    );

    expect(line("sweep").querySelector('[data-says^="Answer"]')).toBeNull();
    expect(line("steward 1").querySelector('[data-says^="Answer"]')).toBeNull();
    const answer = line("talk").querySelector<HTMLElement>(`[data-says="Answer talk's question"]`);
    expect(answer).not.toBeNull();
    // The pointer's button names the keyboard's way to the same dialog.
    expect(await hoverTipOf(answer)).toBe(
      "Answer talk's questionAlso in its row's menu in the Chats list",
    );
    press(answer as HTMLElement);

    const dialog = await screen.findByRole("dialog", { name: "Answer talk's question" });
    expect(menu()).toBeNull();
    const box = await within(dialog).findByRole("textbox", { name: "Your answer" });
    await userEvent.type(box, "main{Enter}");

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(commandsOf(asked, "answer_task_question")).toEqual([
      {
        plane: PLANE,
        session: 4,
        number: 2,
        question: "Which branch?",
        text: "main",
        overrides: false,
      },
    ]);
  });

  it("opens the session's Activity in a tab of its own", async () => {
    await drawn(withTasks());
    await openTasksMenu("steward 1", "talk");

    const activity = within(menu() as HTMLElement)
      .getAllByRole("menuitem")
      .find((item) => item.classList.contains("tasks-menu-activity"));
    expect(activity?.querySelector(".name")?.textContent).toBe("Activity");
    await userEvent.click(activity as HTMLElement);

    expect(await within(strip()).findByRole("tab", { name: /Activity · steward 1/ })).toBeTruthy();
  });
});

describe("opening and closing the menu", () => {
  it("opens on a press of the chip, and closes on a second", async () => {
    await drawn(withTasks());

    press(theChip("steward 1"));
    expect(menu()).not.toBeNull();
    expect(theChip("steward 1").getAttribute("aria-expanded")).toBe("true");

    press(theChip("steward 1"));
    expect(menu()).toBeNull();
  });

  it("opens when the pointer has rested on the chip, and not a moment before", async () => {
    await drawn(withTasks());
    pane(1).focus();
    fakeClocks();

    over(theChip("steward 1"));
    pass(REST_MS - 1);
    expect(menu()).toBeNull();

    pass(1);
    expect(menu()).not.toBeNull();
    // It took no keyboard: whoever was typing in the chat goes on typing there.
    pass(50);
    expect(document.activeElement).toBe(pane(1));
  });

  it("never opens for a pointer that passes over the tab and the chip", async () => {
    await drawn(withTasks());
    fakeClocks();

    over(tab("steward 1"));
    pass(40);
    off(tab("steward 1"));
    over(theChip("steward 1"));
    pass(60);
    off(theChip("steward 1"));
    over(tab("steward 2"));
    pass(5_000);

    expect(menu()).toBeNull();
  });

  it("does not open for a pointer resting on the tab itself", async () => {
    await drawn(withTasks());
    fakeClocks();

    over(tab("steward 1"));
    pass(5_000);

    expect(menu()).toBeNull();
  });

  it("counts a rest from where the pointer stopped, not from where it came on", async () => {
    await drawn(withTasks());
    fakeClocks();
    const on = theChip("steward 1");

    over(on, { clientX: 10, clientY: 10 });
    pass(REST_MS - 50);
    fireEvent.pointerMove(on, { pointerType: "mouse", clientX: 30, clientY: 10 });
    pass(REST_MS - 50);
    expect(menu()).toBeNull();

    // A tremor is not a move: the rest it is in goes on.
    fireEvent.pointerMove(on, { pointerType: "mouse", clientX: 32, clientY: 11 });
    pass(50);
    expect(menu()).not.toBeNull();
  });

  it("closes a moment after the pointer has left both the chip and the menu", async () => {
    await drawn(withTasks());
    pane(1).focus();
    fakeClocks();
    over(theChip("steward 1"));
    pass(REST_MS);
    expect(menu()).not.toBeNull();

    // From the chip across the gap to the menu: it stays.
    off(theChip("steward 1"));
    pass(GRACE_MS - 1);
    over(menu() as HTMLElement);
    pass(5_000);
    expect(menu()).not.toBeNull();

    // Off the menu, and back in time: it stays. Off for good: it goes.
    off(menu() as HTMLElement);
    pass(GRACE_MS - 1);
    over(theChip("steward 1"));
    pass(GRACE_MS);
    expect(menu()).not.toBeNull();
    off(theChip("steward 1"));
    pass(GRACE_MS - 1);
    expect(menu()).not.toBeNull();
    pass(1);
    expect(menu()).toBeNull();
    // The keyboard is where it was all along.
    pass(50);
    expect(document.activeElement).toBe(pane(1));
  });

  it("keeps a menu the rest opened when the chip is then pressed", async () => {
    await drawn(withTasks());
    fakeClocks();
    over(theChip("steward 1"));
    pass(REST_MS);

    press(theChip("steward 1"));

    expect(menu()).not.toBeNull();
    // It has the keyboard now: its rows are walked with the arrows.
    expect(menu()?.contains(document.activeElement)).toBe(true);
    // And it is a pressed menu from here on: the pointer going away does not close it.
    off(theChip("steward 1"));
    pass(5_000);
    expect(menu()).not.toBeNull();
  });

  it("keeps a menu a press opened when the pointer drifts off it, so the next keys find it", async () => {
    await drawn(withTasks());
    pane(1).focus();
    fakeClocks();
    over(theChip("steward 1"));
    press(theChip("steward 1"));
    expect(menu()).not.toBeNull();

    off(theChip("steward 1"));
    pass(5_000);
    over(menu() as HTMLElement);
    off(menu() as HTMLElement);
    pass(5_000);

    expect(menu()).not.toBeNull();
    // Nothing gave the keyboard back to the terminal meanwhile.
    expect(menu()?.contains(document.activeElement)).toBe(true);
  });

  it("keeps a menu the keyboard opened when the pointer crosses it and leaves", async () => {
    await drawn(withTasks());
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(menu()).not.toBeNull());
    fakeClocks();

    over(menu() as HTMLElement);
    off(menu() as HTMLElement);
    pass(5_000);

    expect(menu()).not.toBeNull();
  });

  it("opens nothing for a chip that comes under a pointer that has not moved", async () => {
    await drawn(withTasks());
    fakeClocks();
    const on = theChip("steward 1");

    // What the engine sends when a count appears or the strip shifts under a parked pointer:
    // the pointer "came on", and then is "still" at the very same point.
    fireEvent.pointerEnter(on, { pointerType: "mouse", clientX: 10, clientY: 10 });
    pass(5_000);
    fireEvent.pointerMove(on, { pointerType: "mouse", clientX: 10, clientY: 10 });
    pass(5_000);
    expect(menu()).toBeNull();

    // With a button held it is a selection or a drag passing over, and not a rest either.
    fireEvent.pointerMove(on, { pointerType: "mouse", clientX: 20, clientY: 10, buttons: 1 });
    pass(5_000);
    expect(menu()).toBeNull();
  });

  it("closes on Escape, and the keyboard goes back to where it was", async () => {
    await drawn(withTasks());
    pane(1).focus();
    await openTasksMenu("steward 1", "talk");

    await userEvent.keyboard("{Escape}");

    expect(menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane(1)));
  });

  it("closes on a press outside it", async () => {
    const { tree } = await drawn(withTasks());
    press(theChip("steward 1"));
    expect(menu()).not.toBeNull();

    await userEvent.click(tree);

    await waitFor(() => expect(menu()).toBeNull());
  });

  it("keeps an Escape that closes a rested menu from the chat that has the keyboard", async () => {
    const { asked } = await drawn(withTasks());
    pane(1).focus();
    fakeClocks();
    over(theChip("steward 1"));
    pass(REST_MS);
    pass(10);
    expect(menu()).not.toBeNull();

    fireEvent.keyDown(pane(1), { key: "Escape" });
    pass(10);

    expect(menu()).toBeNull();
    expect(commandsOf(asked, "send_input")).toEqual([]);
  });
});

describe("the keys for the chats inside a tab", () => {
  // #4304: a screen reader's press lands where the keyboard's own open does, not on the list.
  it("lands a screen reader's press of the head's word on the chat's first task", async () => {
    await drawn(withTasks());
    press(theChip("steward 1"));
    await waitFor(() => expect(menu()).not.toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));
  });

  it("opens from the keyboard on the chat's first task, and every row is reached", async () => {
    await drawn(withTasks());
    pane(1).focus();

    chord("J");

    await waitFor(() => expect(menu()).not.toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));
    // Down the rows, and Enter goes to the one the keyboard is on.
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}");
    expect(document.activeElement).toBe(line("probe"));
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(onScreen()).toEqual([6]));
    expect(menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane(6)));
  });

  it("finds a row by the letters of its name", async () => {
    await drawn(withTasks());
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    await userEvent.keyboard("sw");

    expect(document.activeElement).toBe(line("sweep"));
  });

  it("gives the keyboard back to the chat when the menu it opened is left with Escape", async () => {
    await drawn(withTasks());
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    await userEvent.keyboard("{Escape}");

    expect(menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane(1)));
  });

  it("opens nothing with Down on a tab: a tab has no menu of tasks (#5341)", async () => {
    await drawn(withTasks());
    tab("steward 1").focus();

    await userEvent.keyboard("{ArrowDown}");

    expect(menu()).toBeNull();
  });

  it("says nothing of tasks on the tab, and its counts on the head's word, which opens a menu", async () => {
    await drawn(withTasks());

    const one = tab("steward 1");
    expect(one.getAttribute("aria-haspopup")).toBeNull();
    expect(one.getAttribute("aria-describedby") ?? "").not.toMatch(/-tasks-/);
    expect(theChip("steward 1")).toHaveAccessibleDescription("Tasks of steward 1: 4 working");
    expect(theChip("steward 1").getAttribute("aria-haspopup")).toBe("menu");
  });

  describe("asked for from the keyboard", () => {
    /** Two sessions with tasks: steward 2 asked for notes (8). */
    const twoWithTasks = () => [
      ...withTasks(),
      chat(8, "alpha", { persona: "devops", label: "notes", from: taskOf(2) }),
    ];

    /** The name of the menu ⌘⇧J opened (#5058), which names itself. */
    const asked = () => menu()?.getAttribute("aria-label");

    it("opens the focused chat's tasks each time its key is pressed, on another tab too", async () => {
      await drawn(twoWithTasks());
      pane(1).focus();
      chord("J");
      await waitFor(() => expect(asked()).toBe("Tasks of steward 1"));
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(menus()).toEqual([]));

      await userEvent.click(tab("steward 2"));
      await waitFor(() => expect(onScreen()).toEqual([2]));
      pane(2).focus();
      chord("J");

      await waitFor(() => expect(asked()).toBe("Tasks of steward 2"));
      expect(menus()).toHaveLength(1);
    });

    it("closes it when asked again while it is open, and the keyboard is back where it was", async () => {
      await drawn(twoWithTasks());
      pane(1).focus();
      chord("J");
      await waitFor(() => expect(document.activeElement).toBe(line("talk")));

      chord("J");

      await waitFor(() => expect(menus()).toEqual([]));
      await waitFor(() => expect(document.activeElement).toBe(pane(1)));
      // And a third ask opens it again, with Escape still knowing the way back.
      chord("J");
      await waitFor(() => expect(document.activeElement).toBe(line("talk")));
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(document.activeElement).toBe(pane(1)));
    });
  });

  describe("where the window's keys are not the window's", () => {
    /** Something on the page that the keyboard is in, taken away after the test. */
    function typingIn(html: string): HTMLElement {
      const holder = document.createElement("div");
      holder.innerHTML = html;
      document.body.append(holder);
      const field = holder.querySelector("input") as HTMLElement;
      field.focus();
      return field;
    }

    afterEach(() => {
      for (const one of document.querySelectorAll("[data-typing-in]")) one.parentElement?.remove();
    });

    it("leaves every chord alone while a dialog has the keyboard", async () => {
      await drawn(withTasks());
      const field = typingIn('<div role="dialog" data-typing-in><input /></div>');

      for (const [key, code] of [["J"], ["}", "BracketRight"], ["H"]]) {
        const reached = fireEvent.keyDown(field, { key, code, ctrlKey: true, shiftKey: true });
        expect(reached).toBe(true);
      }

      expect(menu()).toBeNull();
      expect(onScreen()).toEqual([1]);
    });

    it("leaves a chord whose row cannot run to the text field it was typed in", async () => {
      await drawn(withTasks());
      await userEvent.click(tab("steward 2"));
      await waitFor(() => expect(onScreen()).toEqual([2]));
      const field = typingIn("<input data-typing-in />");

      // steward 2 has no tasks: its tasks row cannot run.
      const reached = fireEvent.keyDown(field, { key: "J", ctrlKey: true, shiftKey: true });

      expect(reached).toBe(true);
    });

    it("still takes a chord whose row can run, wherever it was typed", async () => {
      await drawn(withTasks());
      const field = typingIn("<input data-typing-in />");

      const reached = fireEvent.keyDown(field, { key: "J", ctrlKey: true, shiftKey: true });

      expect(reached).toBe(false);
      await waitFor(() => expect(menu()).not.toBeNull());
    });
  });

  it("goes to the next tab with Ctrl+Shift+], not to the next chat in this one (#4767)", async () => {
    await drawn(withTasks());
    pane(1).focus();

    // The key that stepped through a tab's chats brings the next tab forward now, round the
    // strip's end, and the tab's own chat keeps its pane.
    chord("}", "BracketRight");
    await waitFor(() => expect(onScreen()).toEqual([2]));
    chord("}", "BracketRight");
    await waitFor(() => expect(onScreen()).toEqual([1]));
    // No tab was added on the way.
    expect(within(strip()).getAllByRole("tab")).toHaveLength(2);
  });

  it("takes nothing from a chat: the same letters without Shift reach its terminal", async () => {
    const { asked } = await drawn(withTasks());
    pane(1).focus();

    for (const key of ["j", "h", "[", "]"]) {
      const reached = fireEvent.keyDown(pane(1), { key, ctrlKey: true });
      // Not prevented, which is what reaching the shell means.
      expect(reached).toBe(true);
    }

    expect(commandsOf(asked, "send_input").map((one) => one.text)).toEqual(["j", "h", "[", "]"]);
    expect(onScreen()).toEqual([1]);
    expect(menu()).toBeNull();
  });

  it("does nothing, and reaches no chat, on a tab with no tasks", async () => {
    const { asked } = await drawn(withTasks());
    await userEvent.click(tab("steward 2"));
    await waitFor(() => expect(onScreen()).toEqual([2]));
    pane(2).focus();

    chord("J");
    chord("H");

    expect(menu()).toBeNull();
    expect(onScreen()).toEqual([2]);
    expect(commandsOf(asked, "send_input")).toEqual([]);
  });
});

describe("the focused chat's own tasks, on its key (#5058, ruled on #4699)", () => {
  /** The rows of the menu that is open, by name. */
  const named = () =>
    within(menu() as HTMLElement)
      .getAllByRole("menuitem")
      .map((item) => item.querySelector(".name")?.textContent);
  /** The tab in front, by name. */
  const inFront = () =>
    within(strip())
      .getAllByRole("tab")
      .find((one) => one.getAttribute("aria-selected") === "true")
      ?.querySelector(".tab-name")?.textContent;

  it("lists the tasks the focused chat dispatched, and nothing else's", async () => {
    await drawn([
      ...withTasks(),
      chat(8, "alpha", { persona: "devops", label: "notes", from: taskOf(2) }),
    ]);
    pane(1).focus();

    chord("J");

    await waitFor(() => expect(menu()?.getAttribute("aria-label")).toBe("Tasks of steward 1"));
    // The menu its head opens (#5341): itself, its tasks under who asked for them, and nothing
    // of steward 2's.
    expect(named()).toEqual([
      "steward 1",
      "talk",
      "deep",
      "sweep",
      "probe",
      "End a task",
      "Activity",
    ]);
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));
  });

  it("shows the task picked in the focused pane, whichever workspace it is filed in", async () => {
    await drawn(withTasks());
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    // probe is filed in beta: a press from the sidebar would take it to beta's strip.
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowDown}{Enter}");

    await waitFor(() => expect(onScreen()).toEqual([6]));
    expect(menu()).toBeNull();
    // The same tab, on alpha's strip, and no tab was added.
    expect(within(strip()).getAllByRole("tab")).toHaveLength(2);
    expect(tab("steward 2")).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(pane(6)));
  });

  it("jumps to a task already on screen, and replaces nothing", async () => {
    await drawn([
      chat(1, "alpha"),
      chat(2, "alpha"),
      chat(4, "alpha", { persona: "devops", label: "talk", from: taskOf(1, { tab: true }) }),
    ]);
    await waitFor(() => expect(within(strip()).getAllByRole("tab")).toHaveLength(3));
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(onScreen()).toEqual([4]));
    expect(inFront()).toBe("talk");
    expect(within(strip()).getAllByRole("tab")).toHaveLength(3);
    // steward 1's own tab still shows it.
    await userEvent.click(tab("steward 1"));
    await waitFor(() => expect(onScreen()).toEqual([1]));
  });

  it("lists a task that has finished by how it ended, and a pick of it shows nothing", async () => {
    await drawn(
      [chat(1, "alpha"), chat(4, "alpha", { persona: "devops", label: "talk", from: taskOf(1) })],
      [finishedTask(1, "probe", { how: "failed", outcome: "failed", folds: false })],
    );
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));
    expect(line("probe").textContent).toContain("failed");

    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(line("probe"));
    await userEvent.keyboard("{Enter}");

    // Its report opens under it, and nothing is gone to.
    expect(menu()).not.toBeNull();
    expect(onScreen()).toEqual([1]);
  });

  it("gives the keyboard back to the chat when it is left with Escape", async () => {
    await drawn(withTasks());
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    await userEvent.keyboard("{Escape}");

    expect(menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(pane(1)));
    expect(onScreen()).toEqual([1]);
  });
});

describe("tasks that have finished", () => {
  /** steward 1 with one open task, talk (4), and steward 2 with none. */
  const some = () => [
    chat(1, "alpha"),
    chat(2, "alpha"),
    chat(4, "alpha", { persona: "devops", label: "talk", from: taskOf(1) }),
  ];
  const failed = { how: "failed", outcome: "failed", folds: false } as const;
  const closed = {
    how: "closed_by_person",
    outcome: "closed by you",
    folds: false,
  } as const;

  it("are counted on the head's word by how each ended, for a chat with no task still open", async () => {
    await drawn(some(), [
      finishedTask(2, "old"),
      finishedTask(2, "older", { how: "cancelled", outcome: "cancelled" }),
      finishedTask(2, "probe", failed),
      // Closed by the person: its row never folds, and it did not fail: one of the done.
      finishedTask(2, "halt", closed),
    ]);

    await userEvent.click(tab("steward 2"));
    await waitFor(() => expect(onScreen()).toEqual([2]));

    await waitFor(() =>
      expect(describedAs(theChip("steward 2"))).toBe("Tasks of steward 2: 1 failed, 3 done"),
    );
  });

  it("each have a line in the menu: a failure and one the person closed alone, the rest in the fold", async () => {
    await drawn(some(), [
      finishedTask(1, "old"),
      finishedTask(1, "probe", { ...failed, place: "beta" }),
      finishedTask(1, "halt", closed),
    ]);
    await waitFor(() =>
      expect(describedAs(theChip("steward 1"))).toBe(
        "Tasks of steward 1: 1 working, 1 failed, 2 done",
      ),
    );

    press(theChip("steward 1"));

    expect(lines()).toEqual([
      "steward 1, shown now running (no detail from claude)",
      "talk running (no detail from claude)",
      "probe in beta failed",
      "halt closed by you",
      "Finished (1)",
    ]);
  });

  it("are reached with the arrows, and Enter opens a finished task's report in place", async () => {
    await drawn(some(), [
      finishedTask(1, "probe", { ...failed, report: "The deploy is red: the image is missing." }),
    ]);
    await waitFor(() => expect(describedAs(theChip("steward 1"))).toContain("failed"));
    pane(1).focus();
    chord("J");
    await waitFor(() => expect(document.activeElement).toBe(line("talk")));

    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(line("probe"));
    await userEvent.keyboard("{Enter}");

    expect(menu()).not.toBeNull();
    expect(document.activeElement).toBe(line("probe"));
    // Under its words, and the line's description while it is open.
    expect(line("probe").querySelector(".tasks-menu-report")?.textContent).toBe(
      "The deploy is red: the image is missing.",
    );
    expect(line("probe")).toHaveAccessibleDescription(/The deploy is red: the image is missing\./);
    // Nothing was gone to: a finished task has no chat.
    expect(onScreen()).toEqual([1]);
  });

  it("stand under the task that asked for them", async () => {
    await drawn(
      [...some(), chat(7, "alpha", { persona: "devops", label: "deep", from: taskOf(4) })],
      [finishedTask(4, "dig", failed)],
    );
    await waitFor(() => expect(describedAs(theChip("steward 1"))).toContain("failed"));

    press(theChip("steward 1"));

    expect(lines()).toEqual([
      "steward 1, shown now running (no detail from claude)",
      "talk running (no detail from claude)",
      "deep, asked by talk running (no detail from claude)",
      "dig, asked by talk failed",
    ]);
    expect(line("dig").getAttribute("data-level")).toBe("3");
  });

  it("move from the open rows to the finished ones as a task ends at its report", async () => {
    const { finishes } = await drawn(some());
    expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 1 working");

    await finishes(4, finishedTask(1, "talk"));

    await waitFor(() =>
      expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 1 done"),
    );
    press(theChip("steward 1"));
    expect(lines()).toEqual([
      "steward 1, shown now running (no detail from claude)",
      "Finished (1)",
    ]);
  });
});

describe("a strip of many tabs", () => {
  /** Thirty sessions, each with one task. */
  const many = () =>
    Array.from({ length: 30 }, (_, at) => at + 1).flatMap((session) => [
      chat(session, "alpha"),
      chat(100 + session, "alpha", {
        persona: "devops",
        label: `task of ${session}`,
        from: taskOf(session),
      }),
    ]);

  async function settled() {
    const held = await drawn(many());
    await waitFor(() => expect(theChip("steward 1")).toBeTruthy());
    for (let turn = 0; turn < 10; turn += 1) await act(async () => {});
    chips.drawn.length = 0;
    return held;
  }

  it("redraws the head's tasks button for its own chat's tasks, and for no other tab's", async () => {
    const { move, reported } = await settled();

    // A task of a tab in the background moves: no head draws it (#5341), and its tab only its
    // hand.
    await move(105, "running", 1);
    expect(chips.drawn).toEqual([]);
    await move(105, "waiting", 2, [105]);
    expect(chips.drawn).toEqual([]);
    expect(hand("steward 5")).not.toBeNull();
    await move(105, "waiting", 3, []);
    expect(hand("steward 5")).toBeNull();

    // The chat in front's own task: its head's button is drawn, and only it.
    await move(101, "running", 4);
    expect(new Set(chips.drawn)).toEqual(new Set([1]));
    expect(chips.drawn.length).toBeLessThanOrEqual(2);

    // A move that changes nothing it says draws it no more.
    chips.drawn.length = 0;
    await move(101, "running", 5);
    expect(chips.drawn).toEqual([]);

    // Its turn ends and it reports: the list is read again, and the button says it.
    await move(101, "waiting", 6);
    await reported(101, "done");
    await waitFor(() =>
      expect(describedAs(theChip("steward 1"))).toBe("Tasks of steward 1: 1 done"),
    );
  });
});

describe("the menu a rest opened, the pointer gone from the window (#3095)", () => {
  it("closes a moment after the pointer left the window with no leave on the chip (#3095)", async () => {
    await drawn(withTasks());
    pane(1).focus();
    fakeClocks();
    over(theChip("steward 1"));
    pass(REST_MS);
    expect(menu()).not.toBeNull();
    await act(async () => void fireEvent.pointerOut(document, { relatedTarget: null }));
    pass(GRACE_MS);
    expect(menu()).toBeNull();
  });
});
