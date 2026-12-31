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
import { openTasksMenu } from "./paneTasks.testkit";
import type { FinishedTask, OpenChat, TaskEnding } from "./bindings";
import { forgetKeyboard } from "./paneKeyboard";
import { forgetThisLaunch } from "./regions";
import { stripNamed } from "./test-strips";
import { aTabForEachChat } from "./laidOut.testkit";
import { findTree, rowAround, rowsOf } from "./ui/tree/tree.testkit";
import { paneMore } from "./menus.testkit";
import { rowName } from "./menus.testkit";

/**
 * **The person ends a task with Stop and get its report or Close now** (#1488, V100-5,
 * V100-18), against the whole window: the two rows on a task's row menu, the two buttons on
 * the breadcrumb's line while a tab shows the task, the second step every ending takes (in
 * place for an idle task, the one modal question for a task mid-turn), and the words its row
 * says afterwards. **Nothing here ends a task on one press**, and no close ends one at all.
 *
 * The core here is a fixture. It answers `task_ending` with what ending a task would do, as
 * the real one reads it from its own records, and takes `end_task`. What the chat that asked
 * is then told is the core's, and is tested there.
 */

vi.mock("./SessionPane", async () => {
  const { paneDrawn } = await import("./paneKeyboard");
  return {
    SessionPane: ({ plane, session }: { plane: string; session: number }) => {
      const pane = useRef<HTMLDivElement>(null);
      useEffect(() => paneDrawn(plane, session, () => pane.current?.focus()), [plane, session]);
      return (
        <div data-testid="pane" data-session={session} tabIndex={-1} ref={pane}>
          session {session}
        </div>
      );
    },
  };
});

declare global {
  interface Window {
    __TAURI_INTERNALS__: { runCallback: (id: number, payload: unknown) => void };
  }
}

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";

type Lineage = NonNullable<OpenChat["from"]>;
type Listed = OpenChat & { workspace: string };

function chat(session: number, more: Partial<OpenChat> = {}): Listed {
  return {
    session,
    name: String(session),
    cwd: `${PLANE}/workspaces/alpha`,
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
    workspace: "alpha",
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

/** What ending an idle task that can be asked for a report would do: nothing to ask about. */
function idle(name: string, more: Partial<TaskEnding> = {}): TaskEnding {
  return {
    name,
    working: false,
    no_report: null,
    below: [],
    stopping: false,
    reported: false,
    can_merge: null,
    any_can_merge: null,
    ...more,
  };
}

type Asked = { cmd: string; args: Record<string, unknown> };

/**
 * The core: steward 1 dispatched talk (4), which dispatched deep (7), and sweep (5). `endings`
 * is what it answers `task_ending` with, by chat; a task not in it is idle.
 */
function core(
  endings: Record<number, Partial<TaskEnding>> = {},
  sweepHasATab = false,
  sweepRunsOn = "claude",
  /** A second session, steward 2, with a tab of its own. */
  another = false,
) {
  const open: Listed[] = [
    chat(1),
    ...(another ? [chat(2)] : []),
    chat(4, { persona: "devops", label: "talk", from: taskOf(1) }),
    chat(5, {
      persona: "devops",
      label: "sweep",
      harness: sweepRunsOn,
      from: taskOf(1, { tab: sweepHasATab }),
    }),
    chat(7, { persona: "devops", label: "deep", from: taskOf(4, { name: "talk" }) }),
  ];
  const asked: Asked[] = [];
  const listeners = new Map<string, number[]>();
  const finished: FinishedTask[] = [];
  /** What `end_task` is refused with, while the test says it is. */
  const refuses: { why?: string } = {};
  /** What the window is answered when it asks which chats are being stopped. */
  const snapshot: { taken: number[] | Promise<number[]> } = { taken: [] };
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: a });
    if (cmd === "plugin:event|listen") {
      const { event, handler } = args as { event: string; handler: number };
      listeners.set(event, [...(listeners.get(event) ?? []), handler]);
      return 1;
    }
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return open.map(asListed);
    // A tab for each chat the record kept one for, as the stored layout keeps it (#4758): the
    // sessions, and sweep where it has one.
    if (cmd === "reopened_layout")
      return aTabForEachChat(
        open.filter((one) => one.from == null || one.from.tab),
        () => "alpha",
      );
    if (cmd === "task_ending") {
      const session = a.session as number;
      const one = open.find((chat) => chat.session === session);
      if (one === undefined || !one.from?.task)
        throw new Error("That chat is not a task, so it is not ended this way.");
      return idle(one.label ?? one.name, endings[session]);
    }
    if (cmd === "end_task") {
      if (refuses.why !== undefined) throw new Error(refuses.why);
      return null;
    }
    // Stop all tasks (#1498): every open task below the session, deepest first.
    if (cmd === "all_tasks_ending") return { name: "steward 1", tasks: [7, 4, 5] };
    if (cmd === "stop_all_tasks") return (a.tasks as number[]).length;
    if (cmd === "close_chat_tab") {
      // The core's half of sending a task's tab back: it has no tab from here on.
      const one = open.find((chat) => chat.session === a.session);
      if (!one?.from?.task) throw new Error("Only a task goes back to the Chats list.");
      one.from = { ...one.from, tab: false };
      return null;
    }
    if (cmd === "finished_tasks") return [...finished];
    if (cmd === "stopping_chats") return snapshot.taken;
    if (cmd === "dispatch_grants_needed" || cmd === "vault_refusals") return [];
    if (cmd === "owed_restarts") return [];
    if (cmd === "plane_sidebar")
      return {
        root: PLANE,
        personas: ["steward", "devops"],
        persona: "steward",
        unfiled: [],
        workspaces: [
          {
            name: "alpha",
            path: `${PLANE}/workspaces/alpha`,
            vision: "",
            todos: [],
            colour: null,
            live: false,
            chats: open.map(asListed),
          },
        ],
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
    const handlers = listeners.get(event) ?? [];
    if (handlers.length === 0) throw new Error(`the window is not listening for ${event}`);
    await act(async () => {
      for (const handler of handlers)
        window.__TAURI_INTERNALS__.runCallback(handler, { event, id: 1, payload });
      await Promise.resolve();
    });
  };
  return {
    asked,
    finished,
    refuses,
    snapshot,
    /** The core says chat `session`'s program ended, and that it still waits on its request. */
    stillWaiting: (session: number) =>
      said("chat-stop", { plane: PLANE, session, phase: "still_waiting" }),
    /** The core says chat `session` is being stopped. */
    stopping: (session: number) => said("chat-stop", { plane: PLANE, session, phase: "stopping" }),
    /** The core says chat `session` has ended: it is gone from what the core lists. */
    ended: async (session: number) => {
      open.splice(
        open.findIndex((chat) => chat.session === session),
        1,
      );
      await said("chat-stop", { plane: PLANE, session, phase: "stopped" });
    },
  };
}

const section = () => findTree("Chats of this project");

const row = (tree: HTMLElement, name: string) => {
  const found = rowsOf(tree).find((one) => one.querySelector(".session")?.textContent === name);
  if (found === undefined) throw new Error(`no row is named ${name}`);
  return found;
};

const onScreen = () =>
  screen.queryAllByTestId("pane").map((pane) => Number(pane.getAttribute("data-session")));

const ends = (asked: Asked[]) =>
  asked.filter((one) => one.cmd === "end_task").map((one) => one.args);

/** A task's two ways to end, as its own row's menu names them: the menu is about the task. */
const STOP_IT = "Stop and get its report";
const CLOSE_IT = "Close now";
/** And as the tab's chip names them, in a list of every open task's ways: each names its task. */
const STOP = "Stop and get its report: task talk";
const CLOSE = "Close now: task talk";
const STOP_SWEEP = "Stop and get its report: task sweep";
const CLOSE_SWEEP = "Close now: task sweep";

/** The second step, where it is asked: the group named by what it asks. */
const second = (says: string) => screen.findByRole("group", { name: says });

async function drawn(
  endings: Record<number, Partial<TaskEnding>> = {},
  sweepHasATab = false,
  sweepRunsOn = "claude",
  another = false,
) {
  const held = core(endings, sweepHasATab, sweepRunsOn, another);
  render(<App />);
  const tree = await section();
  await waitFor(() => expect(rowsOf(tree)).toHaveLength(another ? 5 : 4));
  return { ...held, tree };
}

/** Opens the menu of the row called `name`. */
async function menuOf(tree: HTMLElement, name: string) {
  fireEvent.contextMenu(row(tree, name));
  await screen.findAllByRole("menuitem");
  return screen.getAllByRole("menuitem").map(rowName);
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
  forgetKeyboard();
});
afterEach(() => {
  cleanup();
  clearMocks();
});

describe("a task's row menu", () => {
  it("offers Stop and get its report and Close now, and nothing of a chat's close", async () => {
    const { tree } = await drawn();

    const items = await menuOf(tree, "talk");

    expect(items).toContain(STOP_IT);
    expect(items).toContain(CLOSE_IT);
    // One vocabulary: a task is not stopped as a chat is, and is never smart-closed.
    for (const item of items)
      expect(item).not.toMatch(/^Stop chat|Smart close|^End chat|Close tab/);
  });

  it("keeps a session's own Stop rows on the session, which is no task", async () => {
    const { tree } = await drawn();

    const items = await menuOf(tree, "steward 1");

    // Behind one row, which opens the ways to stop a chat.
    expect(items).toContain("Stop");
    expect(items.filter((item) => item?.startsWith("Stop and get its report"))).toEqual([]);
    expect(items.filter((item) => item?.startsWith("Close now"))).toEqual([]);
  });

  it("does not offer Stop on a harness purlis types nothing into, and says why on the row", async () => {
    const { tree } = await drawn({}, false, "opencode");

    await menuOf(tree, "sweep");

    const stop = screen.getByRole("menuitem", { name: STOP_IT });
    expect(stop).toHaveAttribute("aria-disabled", "true");
    expect(stop).toHaveAccessibleDescription(expect.stringContaining("purlis does not type into"));
    expect(stop).toHaveAccessibleDescription(expect.stringContaining("Close now ends it."));
    expect(screen.getByRole("menuitem", { name: CLOSE_IT })).not.toHaveAttribute("aria-disabled");
  });
});

describe("the second step, for a task that is not in the middle of a turn", () => {
  it("ends nothing on the press: it asks on the task's own row, with the keyboard on Keep", async () => {
    const { tree, asked } = await drawn();

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const step = await second("Stop sweep and get its report?");
    // On its row, in the list, and no dialog: nothing else in the window is taken away.
    expect(rowAround(step)).toBe(row(tree, "sweep"));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(
      within(step)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Keep", "Stop it"]);
    expect(within(step).getByRole("button", { name: "Keep" })).toHaveFocus();
    expect(ends(asked)).toEqual([]);

    // A stray Return is Keep: nothing ends, and the keyboard is back on the row.
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(screen.queryByRole("group", { name: /^Stop sweep/ })).toBeNull());
    expect(ends(asked)).toEqual([]);
    expect(row(tree, "sweep")).toHaveFocus();
  });

  it("does it on the answer: Stop it, or Close it", async () => {
    const { tree, asked } = await drawn();

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));
    await userEvent.click(
      within(await second("Stop sweep and get its report?")).getByRole("button", {
        name: "Stop it",
      }),
    );

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "report", below: false }]),
    );
    await waitFor(() => expect(screen.queryByRole("group", { name: /^Stop sweep/ })).toBeNull());

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    const step = await second("Close sweep now, with no report?");
    await waitFor(() => expect(within(step).getByRole("button", { name: "Keep" })).toHaveFocus());
    await userEvent.click(within(step).getByRole("button", { name: "Close it" }));

    await waitFor(() => expect(ends(asked)).toHaveLength(2));
    expect(ends(asked)[1]).toEqual({ plane: PLANE, session: 5, way: "now", below: false });
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("is Keep on Escape, and ends nothing", async () => {
    const { tree, asked } = await drawn();
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    await second("Close sweep now, with no report?");

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("group", { name: /^Close sweep/ })).toBeNull());
    expect(ends(asked)).toEqual([]);
  });

  it("asks a task that has reported only whether to close it, and for no second report", async () => {
    const { tree, asked } = await drawn({
      5: { reported: true, no_report: "'sweep' has reported already." },
    });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));
    const step = await second("sweep has reported. Close it?");
    await userEvent.click(within(step).getByRole("button", { name: "Close it" }));

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
    );
  });

  describe("a task that waits on its request (#10654)", () => {
    const waits = (more: Partial<TaskEnding>): Partial<TaskEnding> => ({
      reported: true,
      no_report: "'sweep' has reported already.",
      request: 12,
      any_can_merge: false,
      ...more,
    });
    const MERGES =
      "`sweep` waits on request 12. If you close it, `steward 1` can still merge the request, " +
      "but no chat can push fixes to it until its branch is given to another task.";
    const ONLY_YOU =
      "`sweep` waits on request 12. If you close it, only you can merge the request.";

    it.each([
      ["the chat that can still merge it", { can_merge: "steward 1", any_can_merge: true }, MERGES],
      ["that only the person can", {}, ONLY_YOU],
    ])("says %s before it is closed, whichever way was pressed", async (_who, more, says) => {
      const { tree, asked } = await drawn({ 5: waits(more) });
      for (const way of [STOP_IT, CLOSE_IT]) {
        await menuOf(tree, "sweep");
        await userEvent.click(screen.getByRole("menuitem", { name: way }));
        const step = await second(`${says} Close it?`);
        if (way === STOP_IT)
          await userEvent.click(within(step).getByRole("button", { name: "Keep" }));
        else await userEvent.click(within(step).getByRole("button", { name: "Close it" }));
      }
      await waitFor(() =>
        expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
      );
    });

    it("says it in the one question too, where tasks below it are at work", async () => {
      const { tree } = await drawn({ 5: waits({ below: ["deep"] }) });
      await menuOf(tree, "sweep");
      await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
      const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
      expect(question).toHaveTextContent(ONLY_YOU);
    });
  });

  it("keeps the core's refusal where the answer was given, and the task as it was", async () => {
    const { tree, refuses } = await drawn();
    refuses.why = "That chat is not open any more.";
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));

    await userEvent.click(
      within(await second("Close sweep now, with no report?")).getByRole("button", {
        name: "Close it",
      }),
    );

    const step = await second("Close sweep now, with no report?");
    expect(await within(step).findByRole("alert")).toHaveTextContent(
      "That chat is not open any more.",
    );
    expect(row(tree, "sweep")).toBeTruthy();
  });
});

describe("the one question, for a task in the middle of a turn", () => {
  it("asks once, in V100-18's words, and ends nothing until it is answered", async () => {
    const { tree, asked } = await drawn({ 5: { working: true } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
    expect(question.textContent).toContain("It is working.");
    const answers = within(question)
      .getAllByRole("button")
      .map((button) => button.textContent);
    expect(answers).toEqual(["Cancel", "Close now", "Stop and get its report"]);
    // Stop and get its report is the default: it has the keyboard.
    expect(within(question).getByRole("button", { name: "Stop and get its report" })).toHaveFocus();
    expect(ends(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(ends(asked)).toEqual([]);
  });

  it("does what was answered: Stop and get its report, or Close now", async () => {
    for (const [answer, way] of [
      ["Stop and get its report", "report"],
      ["Close now", "now"],
    ] as const) {
      const { tree, asked } = await drawn({ 5: { working: true } });
      await menuOf(tree, "sweep");
      await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));
      const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });

      await userEvent.click(within(question).getByRole("button", { name: answer }));

      await waitFor(() =>
        expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way, below: false }]),
      );
      await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
      cleanup();
      clearMocks();
    }
  });

  it("is never the standard close dialog: no Smart close, no End chat, and no session is closed", async () => {
    const { tree, asked } = await drawn({ 5: { working: true } });
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const question = await screen.findByRole("alertdialog");

    expect(question.textContent).not.toMatch(/Smart close|End chat|session record/);
    expect(screen.queryByRole("alertdialog", { name: /^End chat/ })).toBeNull();
    await userEvent.click(within(question).getByRole("button", { name: "Close now" }));
    await waitFor(() => expect(ends(asked)).toHaveLength(1));
    const closes = asked.filter((one) =>
      [
        "close_session",
        "smart_close",
        "smart_close_offer",
        "close_chat_stopping",
        "stop_chat",
      ].includes(one.cmd),
    );
    expect(closes).toEqual([]);
  });

  it("keeps the core's refusal in the question, and the task as it was", async () => {
    const { tree, refuses } = await drawn({ 5: { working: true } });
    refuses.why = "That chat is not open any more.";
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    const question = await screen.findByRole("alertdialog");

    await userEvent.click(within(question).getByRole("button", { name: "Close now" }));

    expect(await within(question).findByRole("alert")).toHaveTextContent(
      "That chat is not open any more.",
    );
    // Behind the question, its row is still there.
    expect(tree.querySelectorAll(".session")).toHaveLength(4);
  });
});

describe("a task that has a tab of its own", () => {
  /** The tab called `name`, on the strip. */
  const tabOf = (name: string) =>
    within(stripNamed("Tabs"))
      .queryAllByRole("tab")
      .find((one) => one.querySelector(".tab-name")?.textContent === name);
  /** The close on the strip of the tab called `name`. */
  const closeOf = (name: string) => {
    const close = tabOf(name)
      ?.closest(".tab")
      ?.querySelector<HTMLElement>('button[data-part="closer"]');
    if (!close) throw new Error(`no tab called ${name} has a close`);
    return close;
  };
  const ending = [
    "end_task",
    "close_session",
    "smart_close",
    "smart_close_offer",
    "close_chat_stopping",
    "stop_chat",
  ];

  it("ends nothing when its tab is closed: the tab goes, and the task is back in the list", async () => {
    // Mid-turn, which is where a close that ended it would lose the most.
    const { tree, asked } = await drawn({ 5: { working: true } }, true);
    expect(tabOf("sweep")).toBeDefined();
    // The cross says what it does, and is not drawn as one that ends a chat.
    expect(closeOf("sweep").getAttribute("aria-label")).toBe("Send sweep back to its row");
    expect(closeOf("sweep").className).not.toContain("ends-a-chat");

    await userEvent.click(closeOf("sweep"));

    // No question of any kind: there is nothing to lose.
    await waitFor(() => expect(tabOf("sweep")).toBeUndefined());
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked.filter((one) => one.cmd === "close_chat_tab").map((one) => one.args)).toEqual([
      { plane: PLANE, session: 5 },
    ]);
    expect(asked.filter((one) => ending.includes(one.cmd))).toEqual([]);
    // Still a task of steward 1, still listed, and its row opens it again.
    expect(row(tree, "sweep")).toBeTruthy();
    await userEvent.click(row(tree, "sweep"));
    await waitFor(() => expect(onScreen()).toEqual([5]));
  });

  it("is sent back by the close shortcut too, and a session's own close ends nothing either", async () => {
    const { tree, asked } = await drawn({}, true);

    act(() => tabOf("sweep")?.focus());
    await userEvent.keyboard("{Delete}");

    await waitFor(() => expect(tabOf("sweep")).toBeUndefined());
    expect(asked.filter((one) => ending.includes(one.cmd))).toEqual([]);
    expect(row(tree, "sweep")).toBeTruthy();
    // A session's close closes its tab and ends nothing (#4756): nothing is asked.
    await userEvent.click(closeOf("steward 1"));
    await waitFor(() => expect(tabOf("steward 1")).toBeUndefined());
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked.filter((one) => ending.includes(one.cmd))).toEqual([]);
  });
});

describe("a task's End… (#5019, spec #4750 story 62)", () => {
  const tabOf = (name: string) =>
    within(stripNamed("Tabs"))
      .queryAllByRole("tab")
      .find((one) => one.querySelector(".tab-name")?.textContent === name);

  it("leaves the task's own tab on the ended band, and Clear pane takes the tab away", async () => {
    const { tree, asked, ended } = await drawn({}, true);
    const own = tabOf("sweep");
    if (own === undefined) throw new Error("sweep has no tab of its own");
    await userEvent.click(own);
    await waitFor(() => expect(onScreen()).toEqual([5]));

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    await userEvent.click(
      within(await second("Close sweep now, with no report?")).getByRole("button", {
        name: "Close it",
      }),
    );
    await waitFor(() => expect(ends(asked)).toHaveLength(1));
    // The core closes it, as it does once a task's End… is carried out.
    await ended(5);

    const band = await screen.findByRole("status", { name: /^Ended/ });
    expect(band.textContent).toContain("sweep ended");
    expect(within(band).getByRole("button", { name: "Clear pane" })).toBeInTheDocument();
    // Its last screen stays where it was, in its own tab.
    expect(onScreen()).toEqual([5]);
    expect(tabOf("sweep")).toBeDefined();

    await userEvent.click(within(band).getByRole("button", { name: "Clear pane" }));

    // Not the strip's last tab, so the tab goes with its one pane, and nothing more is ended.
    await waitFor(() => expect(tabOf("sweep")).toBeUndefined());
    expect(asked.filter((one) => one.cmd === "close_session")).toEqual([]);
  });
});

describe("where purlis may not type into the task", () => {
  const why =
    "'sweep' is showing a prompt that is yours to answer, and purlis types nothing into a chat that is.";

  it("says why in the modal question, offers Close now alone, and leaves the keyboard on Cancel", async () => {
    const { tree, asked } = await drawn({ 5: { working: true, no_report: why } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
    expect(question.textContent).toContain(why);
    expect(question.textContent).toContain("Close now ends its program without a report.");
    expect(
      within(question)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Cancel", "Close now"]);
    expect(within(question).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(ends(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Close now" }));

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
    );
  });

  it("says why in place for an idle task, and offers only to close it", async () => {
    const { tree, asked } = await drawn({ 5: { no_report: why } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const step = await second(`${why} Close it now, with no report?`);
    expect(
      within(step)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Keep", "Close it"]);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await userEvent.click(within(step).getByRole("button", { name: "Close it" }));

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
    );
  });

  it("offers no Stop in the question for a task already being stopped", async () => {
    const { tree } = await drawn({ 5: { working: true, stopping: true } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
    expect(question.textContent).toContain("It is being stopped already");
    expect(
      within(question)
        .getAllByRole("button")
        .map((button) => button.textContent),
    ).toEqual(["Cancel", "Close now"]);
  });

  it("asks whether to close now a task whose stop nobody answered for, whichever way was pressed (#2226)", async () => {
    const { tree, asked } = await drawn({ 5: { stopping: true, unanswered: true } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const said =
      "sweep was asked to stop, and purlis's session host has not answered. Close it now?";
    const step = await screen.findByRole("group", { name: said });
    await userEvent.click(within(step).getByRole("button", { name: "Close it" }));
    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
    );
  });

  it("says in the question that nobody answered for the stop of a task mid-turn (#2226)", async () => {
    const { tree } = await drawn({ 5: { working: true, stopping: true, unanswered: true } });

    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
    expect(question.textContent).toContain(
      "sweep was asked to stop, and purlis's session host has not answered.",
    );
    expect(question.textContent).not.toContain("one short turn");
    expect(within(question).queryByRole("button", { name: "Stop and get its report" })).toBeNull();
  });
});

describe("a task with tasks of its own still working", () => {
  it("asks once what becomes of them, and ends them with it unless the person keeps them", async () => {
    const { tree, asked } = await drawn({ 4: { below: ["deep"] } });

    await menuOf(tree, "talk");
    await userEvent.click(screen.getByRole("menuitem", { name: STOP_IT }));

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'talk'?" });
    expect(question.textContent).toContain("1 task it asked for is still working: deep.");
    // It is idle itself: the question is about what is below it.
    expect(question.textContent).not.toContain("It is working.");
    // The settings set's radio group (#630, DS-8), named by the sentence that asks it: the
    // choice family's, on React Aria's `RadioGroup`, which writes a `tabindex` on its picked
    // radio, so it is in WebKit's tab sequence and moves on the arrows, as every choice does.
    expect(
      within(question).getByRole("radiogroup", {
        name: "1 task it asked for is still working: deep.",
      }),
    ).toBeInTheDocument();
    const too = within(question).getByRole("radio", { name: /^End them too/ });
    const keep = within(question).getByRole("radio", { name: /^Keep them working/ });
    expect(too).toBeChecked();
    await userEvent.click(
      within(question).getByRole("button", { name: "Stop and get its report" }),
    );
    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 4, way: "report", below: true }]),
    );
    expect(keep).not.toBeChecked();
  });

  it("keeps them where the person says so, and says what that means", async () => {
    const { tree, asked } = await drawn({ 4: { working: true, below: ["deep", "deeper"] } });
    await menuOf(tree, "talk");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    const question = await screen.findByRole("alertdialog", { name: "Stop task 'talk'?" });
    expect(question.textContent).toContain("2 tasks it asked for are still working: deep, deeper.");

    await userEvent.click(within(question).getByRole("radio", { name: /^Keep them working/ }));
    expect(question.textContent).toContain(
      "They finish with nobody to report to, and stay in the Chats list marked as from talk.",
    );
    await userEvent.click(within(question).getByRole("button", { name: "Close now" }));

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 4, way: "now", below: false }]),
    );
  });
});

describe("Delete on a task's row", () => {
  it("asks to stop a task mid-turn, in the task's own question", async () => {
    const { tree, asked } = await drawn({ 5: { working: true } });

    act(() => row(tree, "sweep").focus());
    await userEvent.keyboard("{Delete}");

    expect(await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" })).toBeTruthy();
    expect(screen.queryByRole("alertdialog", { name: /^Stop chat/ })).toBeNull();
    expect(ends(asked)).toEqual([]);
  });

  it("asks on the row for an idle task, and a second key that is not the answer ends nothing", async () => {
    const { tree, asked } = await drawn();

    act(() => row(tree, "sweep").focus());
    await userEvent.keyboard("{Delete}");

    const step = await second("Stop sweep and get its report?");
    expect(within(step).getByRole("button", { name: "Keep" })).toHaveFocus();
    expect(ends(asked)).toEqual([]);
    // Delete again, Return, Space: the keyboard is on Keep, and none of them stops the task.
    await userEvent.keyboard("{Delete}");
    expect(ends(asked)).toEqual([]);
    await userEvent.keyboard(" ");
    await waitFor(() => expect(screen.queryByRole("group", { name: /^Stop sweep/ })).toBeNull());
    expect(ends(asked)).toEqual([]);

    // Asked again and answered: it is stopped, and its report asked for.
    act(() => row(tree, "sweep").focus());
    await userEvent.keyboard("{Delete}");
    await userEvent.click(
      within(await second("Stop sweep and get its report?")).getByRole("button", {
        name: "Stop it",
      }),
    );
    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "report", below: false }]),
    );
  });
});

describe("a task's two ways to end, while a pane shows it (#4760)", () => {
  /** Opens the ⋯ of the pane that shows `talk`, its one list. */
  async function itsMore() {
    await userEvent.click(paneMore(/^More for talk/));
    return screen.findByRole("menu");
  }

  it("are rows of its ⋯, and no button on its head ends it; a press ends nothing", async () => {
    const { tree, asked } = await drawn();

    await userEvent.click(row(tree, "talk"));
    await waitFor(() => expect(onScreen()).toEqual([4]));

    // The head's Stop and Close now became rows of the list (`command-table.md`, rule 4).
    expect(screen.queryByRole("group", { name: "End this task" })).toBeNull();
    expect(screen.queryByRole("button", { name: STOP })).toBeNull();
    expect(screen.queryByRole("button", { name: CLOSE })).toBeNull();
    expect(screen.queryByRole("button", { name: "End this pane's chat" })).toBeNull();

    const list = await itsMore();
    expect(within(list).getByRole("menuitem", { name: new RegExp(`^${STOP_IT}`) })).toBeTruthy();
    await userEvent.click(within(list).getByRole("menuitem", { name: new RegExp(`^${CLOSE_IT}`) }));

    // Asked first, as from its row: nothing ended on the press.
    await second("Close talk now, with no report?");
    expect(ends(asked)).toEqual([]);
  });

  it("asks in the one question from there when the task is mid-turn", async () => {
    const { tree, asked } = await drawn({ 4: { working: true } });
    await userEvent.click(row(tree, "talk"));
    await waitFor(() => expect(onScreen()).toEqual([4]));

    await userEvent.click(
      within(await itsMore()).getByRole("menuitem", { name: new RegExp(`^${STOP_IT}`) }),
    );

    const question = await screen.findByRole("alertdialog", { name: "Stop task 'talk'?" });
    expect(ends(asked)).toEqual([]);
    await userEvent.click(
      within(question).getByRole("button", { name: "Stop and get its report" }),
    );
    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 4, way: "report", below: false }]),
    );
  });

  it("says a task is being stopped, and its list's Stop cannot be pressed again", async () => {
    const { tree, asked, stopping } = await drawn();
    await userEvent.click(row(tree, "talk"));
    await waitFor(() => expect(onScreen()).toEqual([4]));

    await stopping(4);

    await waitFor(() => expect(row(tree, "talk")).toHaveTextContent("Stopping…"));
    const list = await itsMore();
    const stop = within(list).getByRole("menuitem", { name: new RegExp(`^${STOP_IT}`) });
    expect(stop).toHaveAttribute("aria-disabled", "true");
    expect(ends(asked)).toEqual([]);
    await userEvent.keyboard("{Escape}");
  });

  it("marks the tab that shows a stopping chat, as its row says it, and takes the mark off when the stop ends (#1459)", async () => {
    const { tree, stopping, ended } = await drawn();
    await userEvent.click(row(tree, "talk"));
    await waitFor(() => expect(onScreen()).toEqual([4]));
    // The press showed talk in the focused pane, and the tab is named for it (#4757).
    const tab = () => {
      const found = within(stripNamed("Tabs"))
        .getAllByRole("tab")
        .find((one) => one.querySelector(".tab-name")?.textContent === "talk");
      if (found === undefined) throw new Error("no tab is called talk");
      return found;
    };
    expect(within(tab()).queryByRole("img", { name: "stopping" })).toBeNull();

    await stopping(4);

    await waitFor(() =>
      expect(within(tab()).getByRole("img", { name: "stopping" })).toBeInTheDocument(),
    );
    expect(tab().closest(".tab")).toHaveAttribute("data-stopping");

    await ended(4);

    await waitFor(() => expect(within(tab()).queryByRole("img", { name: "stopping" })).toBeNull());
  });

  it("takes the mark off a stopped task that still waits on its request, and keeps its pane (#10641)", async () => {
    const { tree, stopping, stillWaiting } = await drawn();
    await userEvent.click(row(tree, "talk"));
    await waitFor(() => expect(onScreen()).toEqual([4]));
    await stopping(4);
    await waitFor(() => expect(row(tree, "talk")).toHaveTextContent("Stopping…"));

    await stillWaiting(4);

    await waitFor(() => expect(row(tree, "talk")).not.toHaveTextContent("Stopping…"));
    expect(onScreen()).toEqual([4]);
  });

  it("does not put the mark back from a list of stopping chats read before that step (#10641)", async () => {
    const held = core();
    let answer: (stopping: number[]) => void = () => undefined;
    held.snapshot.taken = new Promise<number[]>((resolve) => {
      answer = resolve;
    });
    render(<App />);
    const tree = await section();
    await waitFor(() => expect(rowsOf(tree)).toHaveLength(4));
    await waitFor(() => expect(held.asked.some((one) => one.cmd === "stopping_chats")).toBe(true));

    await held.stillWaiting(4);
    // Sweep is still being stopped, so its mark says the list was taken in.
    await act(async () => answer([4, 5]));

    await waitFor(() => expect(row(tree, "sweep")).toHaveTextContent("Stopping…"));
    expect(row(tree, "talk")).not.toHaveTextContent("Stopping…");
  });
});

describe("a tab chip's menu (#1487)", () => {
  it("lists the two ways to end each open task of its tab, in the catalogue's own words, and a press ends nothing", async () => {
    const { asked } = await drawn();
    const menu = await openTasksMenu("steward 1", "talk");

    // One line of the menu opens to them: never one stray press from a way to go to a chat.
    fireEvent.click(within(menu).getByRole("menuitem", { name: "End a task" }));
    const ways = await screen.findByRole("menu", { name: "End a task" });

    // Every open task of the tab, in the menu's own order, and never the session's own chat.
    expect(
      within(ways)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual([
      STOP,
      CLOSE,
      "Stop and get its report: task deep",
      "Close now: task deep",
      STOP_SWEEP,
      CLOSE_SWEEP,
      // Its own row, last, under a line (#1498).
      "Stop all tasks",
    ]);

    await userEvent.click(within(ways).getByRole("menuitem", { name: CLOSE_SWEEP }));

    // No pane shows sweep, so it is asked in the one question: the same second step the
    // palette's row and a tab's own menu get. Nothing has ended.
    const question = await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" });
    expect(ends(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Close now" }));

    await waitFor(() =>
      expect(ends(asked)).toEqual([{ plane: PLANE, session: 5, way: "now", below: false }]),
    );
  });

  it("ends with Stop all tasks, which asks once naming how many and keeps the session (#1498)", async () => {
    const { asked } = await drawn();
    const menu = await openTasksMenu("steward 1", "talk");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "End a task" }));
    const ways = await screen.findByRole("menu", { name: "End a task" });

    await userEvent.click(within(ways).getByRole("menuitem", { name: "Stop all tasks" }));

    const question = await screen.findByRole("alertdialog", {
      name: "Stop all 3 tasks of steward 1?",
    });
    expect(question.textContent).toContain("steward 1 keeps running.");
    const stopsAll = () =>
      asked.filter((one) => one.cmd === "stop_all_tasks").map((one) => one.args);
    expect(stopsAll()).toEqual([]);
    expect(ends(asked)).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Stop 3 tasks" }));

    await waitFor(() =>
      expect(stopsAll()).toEqual([{ plane: PLANE, session: 1, tasks: [7, 4, 5] }]),
    );
    // Through the one stop, never a task's own end or a chat's stop.
    expect(ends(asked)).toEqual([]);
    expect(asked.some((one) => one.cmd === "stop_chat")).toBe(false);
  });

  it("asks in the one question for a task in a tab that is not in front", async () => {
    // A press shows sweep in steward 1's tab's pane (#4757), and then steward 2's tab is
    // brought forward. sweep's breadcrumb is not on screen: a second step set there would be
    // asked where nobody is looking, and the press would seem to do nothing. steward 1 is in
    // no pane now, so its chip went with it: the palette's row asks, from elsewhere, as the
    // chip's did.
    const { tree, asked } = await drawn({}, false, "claude", true);
    await userEvent.click(row(tree, "sweep"));
    await waitFor(() => expect(onScreen()).toEqual([5]));
    await userEvent.click(row(tree, "steward 2"));
    await waitFor(() => expect(onScreen()).toEqual([2]));

    await userEvent.keyboard("{F2}");
    await userEvent.type(screen.getByRole("combobox"), "stop and get");
    await userEvent.click(
      await screen.findByRole("option", { name: new RegExp(`^${STOP_SWEEP}`) }),
    );

    // Idle, and still the modal question: its pane is not the one in front.
    expect(await screen.findByRole("alertdialog", { name: "Stop task 'sweep'?" })).toBeTruthy();
    expect(screen.queryByRole("group", { name: /^Stop sweep/ })).toBeNull();
    expect(ends(asked)).toEqual([]);
  });

  it("says why a way cannot be taken, and takes no press on it", async () => {
    const { asked, stopping } = await drawn();
    await stopping(5);
    const menu = await openTasksMenu("steward 1", "talk");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "End a task" }));
    const ways = await screen.findByRole("menu", { name: "End a task" });

    const stop = within(ways).getByRole("menuitem", { name: new RegExp(`^${STOP_SWEEP}`) });
    expect(stop).toHaveAttribute("aria-disabled", "true");
    expect(stop).toHaveTextContent(/is being stopped already/);
    await userEvent.click(stop);

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(ends(asked)).toEqual([]);
  });
});

describe("what its row says afterwards", () => {
  const ended = (how: FinishedTask["how"], outcome: string): FinishedTask => ({
    id: "01K6A",
    asker: 1,
    name: "talk",
    persona: "devops",
    how,
    outcome,
    folds: false,
    report: how === "stopped_by_person" ? "Moved two of five." : "",
    changed: null,
    ended: "2026-10-08T12:00:00Z",
    place: "alpha",
    branch: null,
    reopens: true,
    not_reopened: null,
    chat: null,
    chat_id: null,
    did_not_start: false,
    attempts: 0,
    waits: null,
  });

  it.each([
    ["closed_by_person", "closed by you", "octagon"],
    ["stopped_by_person", "stopped by you", "square"],
  ] as const)(
    "says %s in its own word and shape, on its finished row and on the pane left showing it",
    async (how, word, shape) => {
      const { tree, finished, ended: coreEnds } = await drawn();
      await userEvent.click(row(tree, "talk"));
      await waitFor(() => expect(onScreen()).toEqual([4]));

      // Its finished row carries the number its chat had: what the pane finds it by.
      finished.push({ ...ended(how, word), chat: 4 });
      await coreEnds(4);

      // The pane stays on the task, as ended, and its band says how in the row's word (#4756).
      const away = await screen.findByRole("status", { name: /^Ended/ });
      await waitFor(() => expect(away.querySelector(".shown-state .word")?.textContent).toBe(word));
      expect(away.querySelector(".shown-state .shape")?.getAttribute("data-shape")).toBe(shape);
      // Said once: no second word beside it, and never "cancelled".
      expect(away.querySelector(".outcome")).toBeNull();
      expect(away.textContent).not.toContain("cancelled");
      // No ending control is left: there is nothing to end.
      expect(screen.queryByRole("group", { name: "End this task" })).toBeNull();
      // Its finished row, under the session that asked: a row of its own, not in a fold.
      const done = await waitFor(() => {
        const one = rowsOf(tree).find((each) => each.classList.contains("finished-task"));
        if (one === undefined) throw new Error("no finished row is drawn");
        return one;
      });
      expect(done.querySelector(".shown-state .word")?.textContent).toBe(word);
      expect(rowsOf(tree).some((each) => each.classList.contains("finished-count"))).toBe(false);
    },
  );
});

describe("an ended task's foot (#5366)", () => {
  it("goes to the chat that asked it, on ↳ from, though the core lists the task no more", async () => {
    const { tree, asked, ended } = await drawn({}, true);
    const own = within(stripNamed("Tabs"))
      .queryAllByRole("tab")
      .find((one) => one.querySelector(".tab-name")?.textContent === "sweep");
    if (own === undefined) throw new Error("sweep has no tab of its own");
    await userEvent.click(own);
    await waitFor(() => expect(onScreen()).toEqual([5]));
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    await userEvent.click(
      within(await second("Close sweep now, with no report?")).getByRole("button", {
        name: "Close it",
      }),
    );
    await waitFor(() => expect(ends(asked)).toHaveLength(1));
    await ended(5);
    await screen.findByRole("status", { name: /^Ended/ });

    const foot = await waitFor(() => {
      const found = document.querySelector<HTMLElement>(
        '[data-scope="pane-foot"][data-part="root"]',
      );
      if (found === null) throw new Error("the ended task keeps its foot");
      return found;
    });
    await userEvent.click(
      await waitFor(() => within(foot).getByRole("button", { name: /↳ from steward 1/ })),
    );
    await waitFor(() => expect(onScreen()).toEqual([1]));
  });

  it("is offered in the palette from a tab behind, while the chat that asked it is listed (#5543)", async () => {
    const { tree, asked, ended } = await drawn({}, true);
    const tabOf = (name: string) => {
      const found = within(stripNamed("Tabs"))
        .queryAllByRole("tab")
        .find((one) => one.querySelector(".tab-name")?.textContent === name);
      if (found === undefined) throw new Error(`${name} has no tab of its own`);
      return found;
    };
    await userEvent.click(tabOf("sweep"));
    await waitFor(() => expect(onScreen()).toEqual([5]));
    await menuOf(tree, "sweep");
    await userEvent.click(screen.getByRole("menuitem", { name: CLOSE_IT }));
    await userEvent.click(
      within(await second("Close sweep now, with no report?")).getByRole("button", {
        name: "Close it",
      }),
    );
    await waitFor(() => expect(ends(asked)).toHaveLength(1));
    await ended(5);
    await screen.findByRole("status", { name: /^Ended/ });

    // Its tab goes behind: the one in front is the chat that asked it.
    await userEvent.click(tabOf("steward 1"));
    await waitFor(() => expect(onScreen()).toEqual([1]));

    await userEvent.keyboard("{F2}");
    const palette = await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.type(within(palette).getByRole("combobox"), "sweep came from");
    expect(
      await within(palette).findByRole("option", {
        name: /Go to steward 1 \(sweep came from it\)/,
      }),
    ).toBeInTheDocument();
  });
});
