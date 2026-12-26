// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** How the Chats tab orders what the home sends (#9916): groups, tasks, done chats, search, and
 *  nothing made up for what the home leaves out. */
import { describe, expect, it } from "vitest";
import {
  grouped,
  isDone,
  isFound,
  isGrouped,
  standingsOf,
  standingsSaid,
  stateSaid,
  treeRows,
  treesOf,
  wayTo,
  whereSaid,
  type Branch,
} from "./grouped";
import type { Chat, Snapshot } from "./home";
import {
  CARD_DECLINES,
  GROUPED,
  GROUPED_TODAY,
  INSTALL,
  NESTED,
  ORDER_PAGE,
  PAYMENT_TESTS,
  RETRY_TIMING,
  SHOWN,
} from "./sample";

/** The chats of `trees` by name, each two spaces in for each level, with every fold open. */
const names = (trees: readonly Branch[]) =>
  treeRows(trees, () => true)
    .filter((row) => row.is === "chat")
    .map((row) => "  ".repeat(row.level - 1) + (row.of.chat.name ?? ""));

const chat = (over: Partial<Chat> & { chat: string }): Chat => ({
  project: "p",
  state: "running",
  ...over,
});

const at = (chats: Chat[], over: Partial<Snapshot> = {}): Snapshot => ({
  ...GROUPED.snapshot,
  asks: [],
  projects: [{ project: "p", name: "shop" }],
  chats,
  ...over,
});

describe("the chats by project and workspace", () => {
  const projects = grouped(GROUPED.snapshot.chats, GROUPED.snapshot);

  it("lists each project, and in it each workspace, waiting first, with the root's chats as a group of their own", () => {
    expect(projects.map((one) => one.name)).toEqual(["shop", "website"]);
    expect(projects[0]?.groups.map((group) => group.title)).toEqual(["checkout", "receipts"]);
    expect(projects[1]?.groups.map((group) => group.title)).toEqual([
      "opening-hours",
      "Not in a workspace",
    ]);
  });

  it("puts what waits for you first, each task under the chat that started it, and says what holds one that waits", () => {
    const checkout = projects[0]?.groups[0];
    expect(names(checkout?.live ?? [])).toEqual([
      "Order page",
      "  Payment tests",
      "Cart totals",
      "  Tax rounding",
    ]);
    expect(checkout?.live.map((tree) => tree.holdsAsk)).toEqual([true, true]);
    expect(checkout?.waits).toBe(true);
  });

  it("folds done chats apart, and counts the chats at a group's top", () => {
    const checkout = projects[0]?.groups[0];
    expect(names(checkout?.done ?? [])).toEqual(["Old checkout"]);
    expect(checkout?.count).toBe(3);
    const root = projects[1]?.groups[1];
    expect(root?.live).toEqual([]);
    expect(names(root?.done ?? [])).toEqual(["Footer links"]);
  });

  describe("never folds away a chat that is not done or that waits for you", () => {
    const groupOf = (chats: Chat[], over: Partial<Snapshot> = {}) =>
      grouped(chats, at(chats, over))[0]?.groups[0];
    const done = { state: "ended", chat_state: "ended" } as const;

    it("keeps a done chat out of the fold while a task under it waits for you", () => {
      const group = groupOf([
        chat({ chat: "top", name: "Top", ...done }),
        chat({ chat: "task", name: "Task", parent: "top", kind: "task", chat_state: "needs" }),
      ]);
      expect(names(group?.done ?? [])).toEqual([]);
      expect(names(group?.live ?? [])).toEqual(["Top", "  Task"]);
      expect(group?.live[0]?.holdsAsk).toBe(true);
    });

    it("keeps a done chat out of the fold while a task under it still runs", () => {
      const group = groupOf([
        chat({ chat: "top", name: "Top", ...done }),
        chat({ chat: "task", name: "Task", parent: "top", kind: "task", chat_state: "working" }),
      ]);
      expect(names(group?.done ?? [])).toEqual([]);
      expect(names(group?.live ?? [])).toEqual(["Top", "  Task"]);
    });

    it("keeps a done chat out of the fold while an ask from it waits for you", () => {
      const group = groupOf([chat({ chat: "top", name: "Top", ...done })], {
        asks: [{ ...INSTALL, ask_chat: "top" }],
      });
      expect(names(group?.done ?? [])).toEqual([]);
      expect(names(group?.live ?? [])).toEqual(["Top"]);
    });

    it("folds a done chat whose tasks are all done", () => {
      const group = groupOf([
        chat({ chat: "top", name: "Top", ...done }),
        chat({ chat: "task", name: "Task", parent: "top", kind: "task", ...done }),
      ]);
      expect(names(group?.done ?? [])).toEqual(["Top", "  Task"]);
      expect(group?.live).toEqual([]);
    });
  });

  it("brings a group whose chat waits before one more recent that does not", () => {
    const groups = grouped(
      [
        chat({ chat: "a", workspace: "new", workspace_name: "new", last: 900 }),
        chat({
          chat: "b",
          workspace: "old",
          workspace_name: "old",
          last: 100,
          chat_state: "needs",
        }),
      ],
      at([]),
    )[0]?.groups;
    expect(groups?.map((group) => group.title)).toEqual(["old", "new"]);
  });

  it("orders chats by Chat state, then by what last did something", () => {
    const rows = grouped(
      [
        chat({ chat: "idle", name: "idle", chat_state: "idle", last: 900 }),
        chat({ chat: "late", name: "late", chat_state: "working", last: 100 }),
        chat({ chat: "soon", name: "soon", chat_state: "working", last: 500 }),
        chat({ chat: "stuck", name: "stuck", chat_state: "stuck" }),
      ],
      at([]),
    )[0]?.groups[0]?.live;
    expect(names(rows ?? [])).toEqual(["stuck", "soon", "late", "idle"]);
  });

  it("puts a chat an ask is from before the others where the home sent no Chat state", () => {
    const asks = [{ ...INSTALL, project: "p", chat: 3 }];
    const rows = grouped(
      [chat({ chat: "1", name: "quiet", number: 1 }), chat({ chat: "3", name: "asks", number: 3 })],
      at([], { asks }),
    )[0]?.groups[0]?.live;
    expect(names(rows ?? [])).toEqual(["asks", "quiet"]);
  });

  it("keeps the home's order where it sends no Chat state and no time", () => {
    const rows = grouped(
      [chat({ chat: "1", name: "first" }), chat({ chat: "2", name: "second" })],
      at([]),
    )[0]?.groups[0]?.live;
    expect(names(rows ?? [])).toEqual(["first", "second"]);
  });

  it("lists a task under its chat though it works in another workspace, once, and counts it there", () => {
    const groups = grouped(
      [
        chat({ chat: "lead", name: "lead", workspace: "a", workspace_name: "a", last: 10 }),
        chat({ chat: "other", name: "other", workspace: "c", workspace_name: "c", last: 20 }),
        chat({
          chat: "t",
          name: "task",
          kind: "task",
          parent: "lead",
          workspace: "b",
          workspace_name: "b",
          chat_state: "needs",
        }),
      ],
      at([]),
    )[0]?.groups;
    expect(groups?.map((group) => names(group.live))).toEqual([["lead", "  task"], ["other"]]);
    expect(groups?.[0]).toMatchObject({ title: "a", waits: true, count: 1 });
  });

  it("stands a chat that was handed the work at the top, not under the chat that handed it on", () => {
    const groups = grouped(
      [
        chat({ chat: "a", name: "a", kind: "chat" }),
        chat({ chat: "b", name: "b", kind: "chat", parent: "a" }),
      ],
      at([]),
    )[0]?.groups;
    expect(names(groups?.[0]?.live ?? [])).toEqual(["a", "b"]);
  });

  it("puts a task's own tasks under it, and lists every chat of a loop of starters", () => {
    const rows = grouped(
      [
        chat({ chat: "a", name: "a" }),
        chat({ chat: "b", name: "b", parent: "a" }),
        chat({ chat: "c", name: "c", parent: "b" }),
        chat({ chat: "x", name: "x", parent: "y" }),
        chat({ chat: "y", name: "y", parent: "x" }),
      ],
      at([]),
    )[0]?.groups[0]?.live;
    expect(names(rows ?? [])).toEqual(["a", "  b", "    c", "x", "  y"]);
  });

  it("names a workspace the home could not send whole by no name of its own", () => {
    const groups = grouped([chat({ chat: "a", workspace: "secret-name" })], at([]))[0]?.groups;
    expect(groups?.[0]).toMatchObject({ title: "A workspace", named: false });
  });
});

describe("a chat's whole tree", () => {
  const { snapshot } = NESTED;
  const trees = treesOf(snapshot.chats, snapshot);

  it("puts what holds something that waits for you first, at every level", () => {
    expect(names(trees)).toEqual([
      "Order page",
      "  Tax rounding",
      "  Payment tests",
      "    Card declines",
      "      Retry timing",
      "        Clock in tests",
      "    Refund totals",
      "    Receipts in euro",
      "  Address form",
      "    Postcode lookup",
      "Cart totals",
    ]);
  });

  it("draws two levels, and a line one level in for what is deeper, unfolded one level at a time", () => {
    const drawn = (...open: string[]) =>
      treeRows(trees.slice(0, 1), (id) => open.includes(id)).map(
        (row) => `${row.level} ${row.is === "fold" ? row.of.inside.length : row.of.chat.name}`,
      );
    expect(drawn()).toEqual([
      "1 Order page",
      "2 Tax rounding",
      "2 Payment tests",
      "3 5",
      "2 Address form",
      "3 1",
    ]);
    expect(drawn(PAYMENT_TESTS).slice(3, 8)).toEqual([
      "3 5",
      "3 Card declines",
      "4 2",
      "3 Refund totals",
      "3 Receipts in euro",
    ]);
  });

  it("counts what is inside at every depth by what needs a look and what is at work", () => {
    const [order] = trees;
    expect(order?.inside).toHaveLength(9);
    expect(standingsSaid(standingsOf(order?.inside ?? [], snapshot))).toBe(
      "2 waiting on you, 1 failed, 4 working",
    );
    expect(standingsSaid(standingsOf([], snapshot))).toBe("");
  });

  it("counts a chat that asks as waiting for you alone, whatever its Chat state", () => {
    const asks = [{ ...INSTALL, ask_chat: "a" }];
    const one = chat({ chat: "a", chat_state: "working" });
    expect(standingsOf([one], at([one], { asks }))).toMatchObject({ needs: 1, working: 0 });
  });

  it("finds the way to a chat from the one at its top, and none to one not listed", () => {
    expect(wayTo(RETRY_TIMING, trees).map((one) => one.chat.chat)).toEqual([
      ORDER_PAGE,
      PAYMENT_TESTS,
      CARD_DECLINES,
      RETRY_TIMING,
    ]);
    expect(wayTo("gone", trees)).toEqual([]);
  });
});

describe("what the home did not send", () => {
  it("lists a home before protocol 1.4 flat, and one of 1.4 grouped", () => {
    expect(isGrouped(SHOWN.snapshot)).toBe(false);
    expect(isGrouped(GROUPED.snapshot)).toBe(true);
    expect(isGrouped(GROUPED_TODAY.snapshot)).toBe(true);
  });

  it("says whether a chat runs where the home sent no Chat state, or one this phone does not know", () => {
    expect(stateSaid(chat({ chat: "a" }))).toBe("Running");
    expect(stateSaid(chat({ chat: "a", state: "ended", chat_state: "later-word" }))).toBe("Ended");
    expect(stateSaid(chat({ chat: "a", chat_state: "waiting" }))).toBe("Waiting on a chat");
  });

  it("takes a chat as done by its Chat state where the home sent one, else by its program", () => {
    expect(isDone(chat({ chat: "a", state: "ended" }))).toBe(true);
    expect(isDone(chat({ chat: "a", state: "running", chat_state: "ended" }))).toBe(true);
    expect(isDone(chat({ chat: "a", state: "ended", chat_state: "idle" }))).toBe(false);
  });

  it("takes a chat as waiting for you by an ask from it where the home sent no Chat state", () => {
    const today = grouped(GROUPED_TODAY.snapshot.chats, GROUPED_TODAY.snapshot);
    expect(names(today[0]?.groups[0]?.live ?? [])[0]).toBe("Order page");
    expect(today[0]?.groups[0]?.live.map((tree) => tree.holdsAsk)).toEqual([true, false]);
  });

  it("says where a chat is by what the home named, and nothing where it named nothing", () => {
    const snapshot = GROUPED.snapshot;
    const [order, , , , , , , footer] = snapshot.chats;
    expect(order && whereSaid(order, snapshot)).toBe("shop › checkout");
    expect(footer && whereSaid(footer, snapshot)).toBe("website");
    expect(whereSaid(chat({ chat: "a", project: "unnamed" }), at([], { projects: [] }))).toBe(
      undefined,
    );
  });
});

describe("search", () => {
  const snapshot = GROUPED.snapshot;
  const found = (typed: string) =>
    snapshot.chats.filter((one) => isFound(one, typed, snapshot)).map((one) => one.name);

  it("finds a chat by its name, its last line, its workspace or its project, whatever the case", () => {
    expect(found("ORDER PAGE")).toEqual(["Order page"]);
    expect(found("rounding")).toEqual(["Cart totals", "Tax rounding"]);
    expect(found("opening-hours")).toEqual(["Opening hours"]);
    expect(found("website")).toEqual(["Opening hours", "Footer links"]);
  });

  it("finds a chat the home sent no name for by the name its row shows", () => {
    const unnamed = chat({ chat: "a", number: 7 });
    expect(isFound(unnamed, "chat 7", at([unnamed]))).toBe(true);
    expect(isFound(unnamed, "chat 8", at([unnamed]))).toBe(false);
  });

  it("never finds a chat by the workspace's name as it is filed, which is not masked", () => {
    expect(found("hours")).toEqual(["Opening hours"]);
    const filed = chat({ chat: "a", workspace: "filed-only" });
    expect(isFound(filed, "filed-only", at([filed]))).toBe(false);
  });
});
