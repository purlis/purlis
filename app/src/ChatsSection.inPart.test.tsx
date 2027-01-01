// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A long Chats list draws only the rows in sight** (#11109), and is otherwise the list it was:
 * what a person does in it with the keyboard, the filter, a fold and a reveal, where the row it is
 * about is out of sight. The rows are laid out by `rowsLaidOut.testkit`; what a browser alone can say
 * (the group's name held under the head, no jump) is in `ChatsSection.stories.tsx`.
 */
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { renameId, type Offer } from "./actions";
import type { FinishedTask } from "./bindings";
import { ChatsSection } from "./ChatsSection";
import { ChatsHere, fixedChats, nothingKnown } from "./chatState";
import { DEFAULT_CHATS_LIST, setChatsListPrefs } from "./chatsListPrefs";
import { chatsTree, type ListedChat } from "./chatsTree";
import type { Reveal } from "./revealTask";
import {
  layRowsOut,
  NAME_HEIGHT,
  ROW_HEIGHT,
  scrollTheView,
  VIEW_HEIGHT,
} from "./rowsLaidOut.testkit";

let unlay: () => void;
beforeEach(() => {
  unlay = layRowsOut();
});
afterEach(() => {
  cleanup();
  unlay();
  setChatsListPrefs(DEFAULT_CHATS_LIST);
});

const chat = (session: number, more: Partial<ListedChat> = {}): ListedChat => ({
  session,
  name: `steward-${session}`,
  persona: "steward",
  workspace: "alpha",
  shell: false,
  parent: null,
  mode: null,
  from: null,
  tab: true,
  branch: null,
  report: null,
  outcome: null,
  asking: null,
  harness: "Claude Code",
  ...more,
});

const chats = (count: number) => Array.from({ length: count }, (_, at) => chat(at + 1));

/** `count` chats, the last one with `under` tasks of its own. */
const withTasks = (count: number, under: number) => [
  ...chats(count),
  ...Array.from({ length: under }, (_, at) =>
    chat(count + 1 + at, { name: `task-${at + 1}`, parent: count, mode: "task", tab: false }),
  ),
];

type Drawn = {
  rows: ListedChat[];
  front?: number;
  reveal?: Reveal;
  offers?: Offer[];
  finished?: ReadonlyMap<number, FinishedTask[]>;
};

const pressed: string[] = [];
const revealed: boolean[] = [];

const KNOWN = fixedChats(nothingKnown);

function List({ rows, front = 1, reveal, offers = [], finished }: Drawn) {
  return (
    <ChatsHere.Provider value={KNOWN}>
      <button>elsewhere</button>
      <ChatsSection
        rows={chatsTree(rows)}
        front={front}
        onOpen={() => {}}
        offers={new Map(offers.map((one) => [one.id, one]))}
        onPress={(one) => pressed.push(one.id)}
        reveal={reveal}
        onRevealed={(_, shown) => revealed.push(shown)}
        finished={finished}
      />
    </ChatsHere.Provider>
  );
}

function draw(how: Drawn) {
  pressed.length = 0;
  revealed.length = 0;
  const { rerender } = render(<List {...how} />);
  return (next: Drawn) => rerender(<List {...next} />);
}

/** The chats whose rows are in the page, in number order. */
const drawnChats = () =>
  [...document.querySelectorAll<HTMLElement>('[role="row"][data-session]')]
    .map((row) => Number(row.dataset.session))
    .sort((one, other) => one - other);

const rowOf = (session: number) => {
  const row = document.querySelector<HTMLElement>(`[role="row"][data-session="${session}"]`);
  if (row === null) throw new Error(`no row for chat ${session}`);
  return row;
};

/** The chat whose row has the keyboard. */
const focusedChat = () =>
  Number((document.activeElement as HTMLElement | null)?.getAttribute("data-session") ?? NaN);

const theFilter = () => screen.getByLabelText("Filter chats by name, persona, workspace or state");

/** The rows a view can show at once, and as many again. */
const A_FEW = (VIEW_HEIGHT / ROW_HEIGHT) * 2;

describe("a list of 500 chats", () => {
  it("draws the rows in sight and a few beside them, at its top and scrolled", () => {
    draw({ rows: chats(500) });
    expect(drawnChats()).toContain(1);
    expect(drawnChats().length).toBeLessThan(A_FEW);

    scrollTheView(250 * ROW_HEIGHT);
    expect(drawnChats()).toContain(255);
    expect(drawnChats().length).toBeLessThan(A_FEW);
  });

  it("says how many rows it has, and each row its place among them", () => {
    draw({ rows: chats(500) });
    scrollTheView(250 * ROW_HEIGHT);
    expect(screen.getByRole("treegrid")).toHaveAttribute("aria-rowcount", "500");
    expect(rowOf(255)).toHaveAttribute("aria-posinset", "255");
    expect(rowOf(255)).toHaveAttribute("aria-setsize", "500");
    expect(rowOf(255)).toHaveAttribute("aria-level", "1");
  });

  it("keeps the height all its rows come to, each group's name counted", () => {
    setChatsListPrefs({ grouped: true });
    draw({
      rows: chats(500).map((row) => ({
        ...row,
        workspace: ["alpha", "beta"][row.session > 250 ? 1 : 0],
      })),
    });
    const whole = document.querySelector<HTMLElement>('[data-part="body"] > [role="presentation"]');
    expect(whole?.style.height).toBe(`${500 * ROW_HEIGHT + 2 * NAME_HEIGHT}px`);
  });

  it("is walked whole by the keyboard: End, Home, the arrows, Page Down and typing ahead", async () => {
    draw({ rows: chats(500) });
    act(() => rowOf(1).focus());
    await userEvent.keyboard("{End}");
    expect(focusedChat()).toBe(500);
    await userEvent.keyboard("{ArrowUp}");
    expect(focusedChat()).toBe(499);
    await userEvent.keyboard("{Home}");
    expect(focusedChat()).toBe(1);
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(focusedChat()).toBe(3);
    await userEvent.keyboard("steward-432");
    expect(focusedChat()).toBe(432);
    expect(drawnChats().length).toBeLessThan(A_FEW + 1);
  });

  // Its view is what scrolls and not the tree, so React Aria's page is the whole list, as it is
  // in a list drawn whole.
  it.each([100, 500])(
    "goes to its last row on Page Down, and back on Page Up: %i chats",
    async (count) => {
      draw({ rows: chats(count) });
      act(() => rowOf(1).focus());
      await userEvent.keyboard("{PageDown}");
      expect(focusedChat()).toBe(count);
      await userEvent.keyboard("{PageUp}");
      expect(focusedChat()).toBe(1);
    },
  );

  it("keeps the row the keyboard is on while it is scrolled out of sight, and its keys", async () => {
    draw({
      rows: chats(500),
      offers: [
        { id: renameId(2), title: "Rename", available: true, reason: "", does: {} } as never,
      ],
    });
    act(() => rowOf(1).focus());
    await userEvent.keyboard("{ArrowDown}");
    const row = rowOf(2);
    scrollTheView(300 * ROW_HEIGHT);
    expect(document.activeElement).toBe(row);
    expect(row).toBeInTheDocument();
    await userEvent.keyboard("{F2}");
    expect(pressed).toEqual([renameId(2)]);
    scrollTheView(0);
    expect(document.activeElement).toBe(row);
    await userEvent.keyboard("{ArrowDown}");
    expect(focusedChat()).toBe(3);
  });

  it("has its Tab stop on the chat in front, wherever that is", async () => {
    draw({ rows: chats(500), front: 400 });
    theFilter().focus();
    await userEvent.tab();
    await userEvent.tab();
    await waitFor(() => expect(focusedChat()).toBe(400));
  });

  it("finds a chat by its name from the filter, and puts every row back when it is cleared", async () => {
    draw({ rows: chats(500) });
    scrollTheView(250 * ROW_HEIGHT);
    await userEvent.type(theFilter(), "steward-499");
    await waitFor(() => expect(drawnChats()).toEqual([499]));
    await userEvent.clear(theFilter());
    await waitFor(() =>
      expect(screen.getByRole("treegrid")).toHaveAttribute("aria-rowcount", "500"),
    );
  });
});

describe("a family of a long list, its first row out of sight", () => {
  const ROWS = withTasks(300, 60);

  it("is left by ← for the row it is under, which folds and opens it", async () => {
    draw({ rows: ROWS });
    act(() => rowOf(1).focus());
    await userEvent.keyboard("{End}");
    expect(focusedChat()).toBe(360);
    expect(rowOf(360)).toHaveAttribute("aria-level", "2");
    expect(rowOf(360)).toHaveAttribute("aria-rowindex", "360");
    scrollTheView(345 * ROW_HEIGHT);
    expect(drawnChats()).not.toContain(300);
    await userEvent.keyboard("{ArrowLeft}");
    expect(focusedChat()).toBe(300);
    const open = rowOf(300).getAttribute("aria-expanded");
    expect(open).toBe("true");
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(rowOf(300)).toHaveAttribute("aria-expanded", "false"));
    expect(screen.getByRole("treegrid")).toHaveAttribute("aria-rowcount", "300");
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(rowOf(300)).toHaveAttribute("aria-expanded", "true"));
    expect(focusedChat()).toBe(300);
  });

  it("is entered by → from its first row, scrolled out of sight", async () => {
    draw({ rows: ROWS });
    await userEvent.keyboard("{Tab}");
    act(() => rowOf(1).focus());
    await userEvent.keyboard("steward-300");
    expect(focusedChat()).toBe(300);
    scrollTheView(0);
    await userEvent.keyboard("{ArrowRight}");
    expect(focusedChat()).toBe(301);
  });
});

describe("a chat asked for, far out of sight", () => {
  it("is drawn and has the keyboard", async () => {
    const again = draw({ rows: chats(500) });
    expect(drawnChats()).not.toContain(420);
    again({ rows: chats(500), reveal: { asker: 420, at: 1 } });
    await waitFor(() => expect(focusedChat()).toBe(420));
    expect(rowOf(420)).toHaveAttribute("data-revealed");
    expect(revealed).toEqual([true]);
  });

  it("is, under a filter that hides it and a row that is folded", async () => {
    const rows = withTasks(300, 3);
    const again = draw({ rows });
    act(() => rowOf(1).focus());
    await userEvent.keyboard("steward-300{ArrowLeft}");
    await waitFor(() => expect(rowOf(300)).toHaveAttribute("aria-expanded", "false"));
    await userEvent.type(theFilter(), "steward-1");
    await waitFor(() => expect(drawnChats()).not.toContain(300));
    again({ rows, reveal: { asker: 302, at: 1 } });
    await waitFor(() => expect(focusedChat()).toBe(302));
    expect(revealed).toEqual([true]);
  });

  it("is said to have no row where it has none", async () => {
    const again = draw({ rows: chats(500) });
    again({ rows: chats(500), reveal: { asker: 420, task: "never there", at: 1 } });
    await waitFor(() => expect(revealed).toEqual([false]));
  });
});

/** A failed task, whose row opens its report. */
const TASK = {
  id: "01K6B",
  name: "check the queue",
  how: "failed",
  report: "The queue is empty.",
  folds: false,
  waits: null,
  attempts: 1,
  reopens: false,
  not_reopened: null,
  did_not_start: false,
  chat_id: null,
  persona: "devops",
} as unknown as FinishedTask;

const theTree = () => screen.getByRole("treegrid");
const theView = () => screen.getByTestId("chats-section");

describe("a list of up to 100 rows", () => {
  it("has every row in the page, scrolled or not", () => {
    draw({ rows: chats(100) });
    expect(drawnChats()).toHaveLength(100);
    scrollTheView(40 * ROW_HEIGHT);
    expect(drawnChats()).toHaveLength(100);
  });
});

describe.each([
  ["more", 90, 140],
  ["fewer", 140, 90],
])("a list that comes to have %s than 100 rows while it is used", (_, from, to) => {
  const finished = new Map([[45, [TASK]]]);

  it("is the same tree, scrolled where it was, its rows in sight", () => {
    const again = draw({ rows: chats(from) });
    const tree = theTree();
    const row = scrolledTo(45);
    again({ rows: chats(to) });
    expect(theTree()).toBe(tree);
    expect(theView().scrollTop).toBe(40 * ROW_HEIGHT);
    expect(rowOf(45)).toBe(row);
    expect(drawnChats()).toEqual(expect.arrayContaining([42, 45, 50, 55]));
    if (to > 100) expect(drawnChats().length).toBeLessThan(A_FEW);
    else expect(drawnChats()).toHaveLength(to);
  });

  it("keeps an open report open", async () => {
    const again = draw({ rows: chats(from), finished });
    scrolledTo(45);
    // The stylesheet lets a press through while the view scrolls, and jsdom reads none: the story
    // presses a row straight after the wheel.
    const user = userEvent.setup({ pointerEventsCheck: 0 });
    await user.click(screen.getByText("check the queue"));
    expect(await screen.findByText("The queue is empty.")).toBeInTheDocument();
    act(() => screen.getByText("elsewhere").focus());
    await user.hover(screen.getByText("elsewhere"));
    again({ rows: chats(to), finished });
    await waitFor(() => expect(theTree()).toHaveAttribute("aria-rowcount", String(to + 1)));
    expect(screen.getByText("The queue is empty.")).toBeInTheDocument();
  });

  it("keeps the focus where a press put it", () => {
    const again = draw({ rows: chats(from) });
    const row = scrolledTo(45);
    fireEvent.pointerDown(row);
    act(() => row.focus());
    again({ rows: chats(to) });
    expect(document.activeElement).toBe(row);
  });
});

/** The view scrolled to have chat `session` in sight, and its row. */
function scrolledTo(session: number) {
  scrollTheView((session - 5) * ROW_HEIGHT);
  return rowOf(session);
}

describe("a long list under a hand", () => {
  /** The chats in the page from the top down, as they stand in it. */
  const inOrder = () =>
    [...document.querySelectorAll<HTMLElement>('[role="row"][data-session]')]
      .sort((one, other) => one.getBoundingClientRect().top - other.getBoundingClientRect().top)
      .map((row) => Number(row.dataset.session));

  it("is not put in another order until the pointer has left", async () => {
    const again = draw({ rows: chats(500) });
    const held = document.querySelector<HTMLElement>(".chats-list") as HTMLElement;
    fireEvent.pointerEnter(rowOf(1));
    fireEvent.pointerMove(rowOf(1));
    expect(inOrder().slice(0, 4)).toEqual([1, 2, 3, 4]);
    const [first, second, ...rest] = chats(500);
    again({ rows: [second, first, ...rest] });
    expect(inOrder().slice(0, 4)).toEqual([1, 2, 3, 4]);
    fireEvent.pointerLeave(held);
    await waitFor(() => expect(inOrder().slice(0, 4)).toEqual([2, 1, 3, 4]));
  });

  it("keeps a chat that comes out of it until the pointer has left", async () => {
    const again = draw({ rows: chats(500) });
    const held = document.querySelector<HTMLElement>(".chats-list") as HTMLElement;
    fireEvent.pointerEnter(rowOf(1));
    fireEvent.pointerMove(rowOf(1));
    again({ rows: chats(501) });
    expect(theTree()).toHaveAttribute("aria-rowcount", "500");
    fireEvent.pointerLeave(held);
    await waitFor(() => expect(theTree()).toHaveAttribute("aria-rowcount", "501"));
  });
});

describe("a finished task's report in a long list", () => {
  it("stays open while its row is scrolled out of sight and back", async () => {
    draw({ rows: chats(500), finished: new Map([[2, [TASK]]]) });
    await userEvent.click(
      within(rowOf(2).closest("[data-part=body]") as HTMLElement).getByText("check the queue"),
    );
    expect(await screen.findByText("The queue is empty.")).toBeInTheDocument();
    act(() => screen.getByText("elsewhere").focus());
    act(() => rowOf(1).focus());
    scrollTheView(300 * ROW_HEIGHT);
    expect(screen.queryByText("The queue is empty.")).toBeNull();
    scrollTheView(0);
    expect(screen.getByText("The queue is empty.")).toBeInTheDocument();
  });
});
