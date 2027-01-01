// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The Chats view in its side panel, its list scrolled under its head** (#3331): the title and
 * the filter stay at the top while the rows scroll under them (#1499), and the head is filled
 * with the panel's own fill (`--panel-fill`), so in Purlis, whose panels are a step up from the
 * window, it is one piece with the rows and not a band of the window's colour.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useEffect, useState } from "react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, screen, userEvent, waitFor, within } from "storybook/test";
import { aCardIsUp } from "./chatCard";
import { CARD_LEAVE_MS, ChatsSection, ON_MEMORY_SAID } from "./ChatsSection";
import { ChatsHere, fixedChats, moved, nothingKnown, type ChatStates } from "./chatState";
import { DEFAULT_CHATS_LIST, setChatsListPrefs } from "./chatsListPrefs";
import { chatsTree, type ListedChat } from "./chatsTree";
import type { ChatBrowser, ChatCard, ClosedChat, FinishedTask, PlaneId } from "./bindings";
import {
  expectDrawnWhole,
  expectFocusInSight,
  tabInto,
  untilFocused,
  untilFocusWithin,
  untilSettled,
} from "./stories.testkit";
import { Button } from "./ui/button/Button";
import { Tree, TreeRow } from "./ui/tree/Tree";
import { panelRoot } from "./ui/panel/Panel";

/** A chat as the core lists it, open in a tab. */
function listed(session: number, more: Partial<ListedChat> = {}): ListedChat {
  return {
    session,
    name: `steward ${session}`,
    persona: "steward",
    workspace: "smart-ide",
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
  };
}

/** More chats than the panel holds, so the list scrolls. */
const ROWS = chatsTree(Array.from({ length: 30 }, (_, at) => listed(at + 1)));

/** The side panel the window draws the Chats view in: a panel of the family, as tall as a short
 *  window's, the view its one scroller. */
function ChatsInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      {/* A panel root as the window's slot carries it (`RegionFrame`), sized as a short
          window's side panel is. */}
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 320 }}
      >
        <ChatsSection rows={ROWS} front={1} onOpen={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

const meta = {
  component: ChatsInItsPanel,
} satisfies Meta<typeof ChatsInItsPanel>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Scrolled, the head over the rows**: the list is scrolled a way down, the head still stands at
 * the top of the view, and the fill drawn under its words is the panel's, whichever the theme
 * gives its panels. The picture is the scrolled list.
 */
export const ScrolledUnderItsHead: Story = {
  play: async ({ canvasElement }) => {
    const section = canvasElement.querySelector<HTMLElement>(".chats-section");
    const head = canvasElement.querySelector<HTMLElement>('.chats-section > [data-part="top"]');
    const panel = canvasElement.querySelector<HTMLElement>(
      '[data-scope="panel"][data-part="root"]',
    );
    await expect(section).not.toBeNull();
    await expect(head).not.toBeNull();
    await expect(panel).not.toBeNull();
    const view = section as HTMLElement;

    view.scrollTop = 200;
    await waitFor(() => expect(view.scrollTop).toBeGreaterThan(0));

    // Sticky: the head stands at the top of the scrolled view.
    const top = (head as HTMLElement).getBoundingClientRect().top;
    await expect(Math.abs(top - view.getBoundingClientRect().top)).toBeLessThanOrEqual(1);
    // Filled with the panel's own colour, which is opaque, so no row shows through it.
    const fill = getComputedStyle(head as HTMLElement).backgroundColor;
    await expect(fill).toBe(getComputedStyle(panel as HTMLElement).backgroundColor);
  },
};

/** A chat at work with a task of it below that needs the person: the row wears the rolled-up
 *  hand. */
const ASKED = [
  listed(1, { name: "cancel mid-turn" }),
  listed(2, {
    name: "live check of staging",
    persona: "devops",
    parent: 1,
    mode: "task",
    from: "chat 1",
    tab: false,
    report: "owed",
  }),
];

/** Chat 1 at work, and its task waiting for the person. */
const WAITING = [
  [1, "running"],
  [2, "waiting"],
].reduce(
  (known, [session, state], at) =>
    moved(known, {
      plane: "/plane",
      session: session as number,
      state: state as "running" | "waiting",
      needs_you: session === 2,
      queue: [2],
      moved_at: at + 1,
      sequence: at + 1,
      reports: [],
      refusals: [],
      children: [],
      needs: null,
      stopped: null,
    }),
  nothingKnown,
);

/** The two rows in the side panel. */
function HandInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(WAITING)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 160 }}
      >
        <ChatsSection rows={chatsTree(ASKED)} front={1} onOpen={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **The rolled-up hand** (#3523): at the end of the row of a chat whose task below needs the
 * person, the button family's quiet icon button, its hand in the needs-you colour, named by where
 * it goes, as its tooltip says. A control of the row (#3198): out of the Tab order, reached by →
 * from the row, as the tree family's grid reaches a row's controls. The picture is the two rows
 * at rest.
 */
export const RolledUpHand: Story = {
  render: () => <HandInItsPanel />,
  play: async ({ canvasElement }) => {
    const hand = canvasElement.querySelector<HTMLElement>("button.rolled-up");
    await expect(hand).not.toBeNull();
    const button = hand as HTMLElement;
    await expect(button).toHaveAttribute("data-scope", "button");
    await expect(button).toHaveAttribute("data-variant", "quiet");
    await expect(button).toHaveAttribute("tabindex", "-1");
    await expect(button.closest('[aria-hidden="true"]')).toBeNull();
    await expect(button.getAttribute("aria-label")).toMatch(/^Go to live check of staging/);
    // A target of at least 24px, as the family's sm is (WCAG 2.5.8).
    await expect(button.getBoundingClientRect().height).toBeGreaterThanOrEqual(24);
    // The keyboard's way: Tab to the list's one stop, the row, and → onto its hand.
    const row = button.closest<HTMLElement>('[role="row"]');
    await expect(row).not.toBeNull();
    await tabInto(() => row);
    await untilFocused(() => row, "the row with the hand");
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(() => button, "the hand");
    expectFocusInSight();
    // ← goes back to the row, and Tab leaves the list.
    await userEvent.keyboard("{ArrowLeft}");
    await untilFocused(() => row, "the row again");
    expectFocusInSight();
    // At rest for the picture: the keyboard off the rows, so no ring is mid-draw, and no card.
    // The keyboard rested on the row, so its card may have come up on a slow runner just
    // before the keyboard left; leaving takes it down, and the picture waits until it has gone
    // (#6073).
    (document.activeElement as HTMLElement | null)?.blur();
    await waitFor(() =>
      expect(
        canvasElement.ownerDocument.querySelector('[data-testid^="chat-card-"]'),
        "no card is up once the keyboard has left",
      ).toBeNull(),
    );
  },
};

/** The two rows in a side panel as narrow as a busy window's, with the switch to every project's
 *  chats and the view's More on its title's line, which leave its notes no room. */
function GoInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(WAITING)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 200, blockSize: 220 }}
      >
        <ChatsSection
          rows={chatsTree(ASKED)}
          front={1}
          heading="checkout-flow"
          onAllChats={() => {}}
          onOpen={() => {}}
        />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **Go, to a chat the filter hides that needs you** (#10926): beside the filter, whole however
 * narrow the panel is, with its ring clear of every box that would cut it (WCAG 2.4.7). It is the
 * next stop after the filter's box, and as it comes and goes neither the title's line nor the
 * filter's changes height. The picture is the head at rest.
 */
export const GoToAChatTheFilterHides: Story = {
  render: () => <GoInItsPanel />,
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const box = canvas.getByRole("searchbox", { name: /^Filter chats/ });
    // By its whole name: the hand on a row also goes to the chat that needs you.
    const go = () =>
      canvas.queryByRole("button", {
        name: "Go to live check of staging, which needs you and the filter hides",
      });
    const heights = () =>
      [".chats-top", ".chats-filter"].map(
        (line) => canvasElement.querySelector(line)?.getBoundingClientRect().height,
      );
    await expect(go()).toBeNull();
    const before = heights();

    await userEvent.type(box, "nothing");
    await waitFor(() => expect(go()).not.toBeNull());
    await expect(heights()).toEqual(before);
    const button = go() as HTMLElement;
    const at = button.getBoundingClientRect();
    await expect(at.height).toBeGreaterThanOrEqual(24);
    await expect(at.width).toBeGreaterThanOrEqual(24);

    await userEvent.tab();
    await untilFocused(go, "Tab goes from the filter to Go");
    expectFocusInSight();
    const ring = getComputedStyle(button);
    await expect(ring.outlineStyle).toBe("solid");
    const out = parseFloat(ring.outlineWidth) + parseFloat(ring.outlineOffset);
    await expect(out).toBeGreaterThan(0);
    for (let one = button.parentElement; one !== null; one = one.parentElement) {
      if (getComputedStyle(one).overflow === "visible") continue;
      const edge = one.getBoundingClientRect();
      await expect(at.left - out, one.className).toBeGreaterThanOrEqual(edge.left);
      await expect(at.top - out, one.className).toBeGreaterThanOrEqual(edge.top);
      await expect(at.right + out, one.className).toBeLessThanOrEqual(edge.right);
      await expect(at.bottom + out, one.className).toBeLessThanOrEqual(edge.bottom);
      if (one === canvasElement) break;
    }
    (document.activeElement as HTMLElement | null)?.blur();
    await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
  },
};

/** Two chats, and the one that arrives while the person is reading the first's card. */
const BEFORE = chatsTree([listed(1), listed(2)]);
const AFTER = chatsTree([listed(1), listed(2), listed(3)]);

/** What brings the third chat in: the story's own, as the core's answer would. */
let arrive = () => {};

/** The two rows in the side panel, as tall as a short window's, and a chat on its way. */
function ArrivingInItsPanel() {
  const [rows, setRows] = useState(BEFORE);
  useEffect(() => {
    arrive = () => setRows(AFTER);
  }, []);
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 160 }}
      >
        <ChatsSection rows={rows} front={1} onOpen={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

/** The rows the list draws. */
const rowsIn = (canvas: HTMLElement) => canvas.querySelectorAll('[role="row"]').length;

/** One pointer for a whole walk, which says what it leaves as it moves, as a real one does:
 *  each call of the bare `userEvent` starts a pointer of its own, from nowhere. */
type Pointer = ReturnType<typeof userEvent.setup>;

/** Moves the pointer to a point of the page, onto whatever the page draws there. */
async function pointAt(user: Pointer, x: number, y: number) {
  const there = document.elementFromPoint(x, y);
  await expect(there).not.toBeNull();
  await user.pointer({ target: there as Element, coords: { clientX: x, clientY: y } });
}

/**
 * **The hold's wait, in the story's hands** (#3951): every timer set for the card's wait
 * (`CARD_LEAVE_MS`) while it is in place is parked, not run, until {@link release}. So the hold
 * waits as long as the story takes, however slow the runner, and lets go only when the story
 * says the wait is over. Any other timer runs as it would.
 */
function parkTheCardsWait() {
  const set = window.setTimeout;
  const clear = window.clearTimeout;
  const parked = new Map<number, () => void>();
  window.setTimeout = ((run: TimerHandler, ms?: number, ...args: unknown[]) => {
    if (ms !== CARD_LEAVE_MS || typeof run !== "function") return set(run, ms, ...args);
    // An id of the window's own, never run, so a clear of it is a clear.
    const id = set(() => {}, 2 ** 31 - 1);
    parked.set(id, () => (run as (...given: unknown[]) => void)(...args));
    return id;
  }) as typeof window.setTimeout;
  window.clearTimeout = ((id?: number) => {
    if (id !== undefined) parked.delete(id);
    clear(id);
  }) as typeof window.clearTimeout;
  return {
    /** How many of the card's waits are running. */
    waiting: () => parked.size,
    /** Each wait running is over: what it was waiting to do is done. */
    release: () => {
      const due = [...parked.entries()];
      parked.clear();
      for (const [id, run] of due) {
        clear(id);
        run();
      }
    },
    restore: () => {
      window.setTimeout = set;
      window.clearTimeout = clear;
    },
  };
}

/**
 * **The window stays the one in use** (#3951): the story's frame shares the runner's page with
 * other stories' frames, and one of them taking the focus blurs this window, which lets every
 * hold go at once, as it should for the person. That is not what this story holds to, so the
 * window's blur is kept from the hold while the story walks; its own effect is held by
 * `heldStill.test.tsx`.
 */
function keepTheWindowInUse() {
  const keep = (event: Event) => event.stopImmediatePropagation();
  // A listener on the window's capture runs before the hold's own, at the window itself.
  window.addEventListener("blur", keep, true);
  return () => window.removeEventListener("blur", keep, true);
}

/** Two frames: whatever a change asked to draw has been drawn. */
const drawn = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

/**
 * **The pointer crosses from a row to its card, and the list holds still** (#3773, V100-47):
 * the card stands a step to the side of its row, over the view's own inset, which is not the
 * list. A pointer that crosses there on its way to the card keeps the rows where they were, so
 * a chat arriving meanwhile is drawn only once the pointer has left for anywhere else. Laid out
 * by the browser: where the gap is, and what is under it, is the page's layout, which a window
 * test cannot see. It waits on what it checks, never on the clock (#3951): the card is up
 * before the chat arrives, the list says it is held (`data-holding`, #4020) before the chat
 * arrives, and the hold's wait is over only when the story says so. The engine's own cursor is
 * out of the way (`.storybook/at-rest.setup.ts`), so the story's pointer is the only one the list
 * hears (#4098).
 */
export const HeldAcrossTheGapToTheCard: Story = {
  render: () => <ArrivingInItsPanel />,
  // What it holds to is what the pointer does, and its rows at rest are `ScrolledUnderItsHead`'s.
  parameters: { screenshot: false },
  play: async ({ canvasElement }) => {
    const user = userEvent.setup();
    const row = canvasElement.querySelector<HTMLElement>('[role="row"][data-session="1"]');
    await expect(row).not.toBeNull();
    const inUse = keepTheWindowInUse();
    const clock = parkTheCardsWait();
    try {
      await user.hover(row as HTMLElement);
      // The card is up, as the list's hold reads it, before anything arrives.
      const card = await waitFor(
        () => {
          const up = document.querySelector<HTMLElement>('[data-testid="chat-card-1"]');
          expect(up).not.toBeNull();
          expect(aCardIsUp()).toBe(true);
          return up as HTMLElement;
        },
        { timeout: 3000 },
      );
      // The list is held before anything arrives, as it says on itself (`data-holding`, #4020).
      const list = canvasElement.querySelector<HTMLElement>(".chats-list");
      await expect(list).not.toBeNull();
      await waitFor(
        () =>
          expect(list, "the list is held while the pointer rests on its row").toHaveAttribute(
            "data-holding",
          ),
        { timeout: 3000 },
      );
      // A chat arrives while the pointer is on the list: held. A red run says which side broke.
      arrive();
      await drawn();
      await expect(
        list,
        "the hold let go between the card coming up and the chat's arrival",
      ).toHaveAttribute("data-holding");
      await expect(rowsIn(canvasElement), "the rows changed while the list was held").toBe(2);

      // The gap between the row and its card. On the tree family (#3198) part of it is the
      // tree's own inset, which is the list's, and past it the view's inset, which is not; where
      // the middle of the gap falls is the theme's spacing. Read once the card is in its place:
      // it arrives from a quarter of a rem nearer the row, so read while it moves, the middle of
      // the gap fell anywhere within two pixels, on the list or off it from run to run (#8557).
      await untilSettled(card);
      const from = (row as HTMLElement).getBoundingClientRect();
      const to = card.getBoundingClientRect();
      await expect(to.left - from.right).toBeGreaterThan(1);
      const y = from.top + from.height / 2;
      const gap = (from.right + to.left) / 2;
      const overTheList =
        canvasElement.querySelector(".chats-list")?.contains(document.elementFromPoint(gap, y)) ===
        true;

      // Onto the gap: still held. Where the pointer has left the list, the hold waits for it.
      await pointAt(user, gap, y);
      await drawn();
      if (!overTheList) await expect(clock.waiting()).toBeGreaterThan(0);
      await expect(rowsIn(canvasElement)).toBe(2);
      // Then onto the card, which is the list's: still held, however long that took.
      await pointAt(user, to.left + 8, to.top + 8);
      await expect(card).toBeVisible();
      await drawn();
      await expect(rowsIn(canvasElement)).toBe(2);

      // Off the card for anywhere else: once the wait is over, the list lets go, and the chat
      // that arrived is drawn.
      await pointAt(user, to.left + 8, to.bottom + 40);
      await drawn();
      clock.release();
      await waitFor(() => expect(rowsIn(canvasElement)).toBe(3), { timeout: 2000 });
    } finally {
      clock.restore();
      inUse();
    }
  },
};

/** The two rows drawn with what is said under each: chat 1 at its task limit, with a dispatch
 *  waiting on memory, and chat 2, which has no tab, with a restart it asked for refused. */
const UNDER = chatsTree([
  listed(1, {
    atLimit: {
      limit: 6,
      row: "at its task limit (6)",
      said: "steward 1 is at its task limit: 6 tasks run at once. Change it in Settings › Project › Dispatch.",
      own: true,
    },
    waitingOnMemory: 1,
  }),
  listed(2, { tab: false }),
]);

/** What chat 2's restart says. */
const RESTART = "Not restarted: steward 2 ended while the restart was asked.";

/** The rows in the side panel, with what is said under them. */
function SaidUnderInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 260 }}
      >
        <ChatsSection rows={UNDER} front={1} onOpen={() => {}} restarts={{ 2: RESTART }} />
      </div>
    </ChatsHere.Provider>
  );
}

/** The tree's row of `session`. */
const rowOf = (canvas: HTMLElement, session: number) =>
  canvas.querySelector<HTMLElement>(`[role="row"][data-session="${session}"]`);

/**
 * **A row at its task limit, and its dispatch waiting on memory** (#1498, #1617, #3759): the
 * line under the row says which limit binds, with the link to Dispatch settings, and the next
 * says what waits on memory. Both are in the row (#3198): the row says the limit's whole
 * sentence, and what waits, after its persona and state; the link is a control of the row,
 * reached by → from it, and Tab goes from the row out of the list. The picture is the two lines
 * under the first row.
 */
export const AtItsTaskLimit: Story = {
  render: () => <SaidUnderInItsPanel />,
  play: async ({ canvasElement }) => {
    const row = rowOf(canvasElement, 1);
    await expect(row).not.toBeNull();
    await expect(row?.getAttribute("aria-description")).toContain(
      `${UNDER[0].atLimit?.said} 1 dispatch waits on memory. ${ON_MEMORY_SAID}`,
    );
    const link = canvasElement.querySelector<HTMLElement>(".at-limit-settings");
    await expect(link).not.toBeNull();
    await expect(link).toHaveTextContent("Dispatch settings");
    await expect(link).toHaveAttribute("tabindex", "-1");
    await expect((link as HTMLElement).closest('[aria-hidden="true"]')).toBeNull();
    await expect((link as HTMLElement).closest('[role="row"]')).toBe(row);

    // The keyboard's way: past the view's head, the row is the list's one stop; → reaches the
    // link in it (#3198), ← comes back, and Tab goes on out of the list.
    await tabInto(() => row);
    await untilFocused(() => rowOf(canvasElement, 1), "the first row");
    expectFocusInSight();
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(() => link, "Dispatch settings");
    expectFocusInSight();
    await userEvent.keyboard("{ArrowLeft}");
    await untilFocused(() => rowOf(canvasElement, 1), "the first row again");
    await userEvent.tab();
    await waitFor(() =>
      expect(canvasElement.querySelector(".chats-list")?.contains(document.activeElement)).toBe(
        false,
      ),
    );
  },
};

/**
 * **A row with a restart said** (#1462, #3759): a chat with no pane, whose restart was refused,
 * says why on a line under its row. The tree may own no status, so the words are announced from
 * beside it, named for the chat, and the row says them too. The picture is the line under the
 * second row.
 */
export const RestartSaid: Story = {
  render: () => <SaidUnderInItsPanel />,
  play: async ({ canvasElement }) => {
    const said = within(canvasElement).getByRole("status", { name: "Restarts" });
    await expect(said).toHaveTextContent(RESTART);
    await expect(said.closest('[role="treegrid"]')).toBeNull();
    await expect(rowOf(canvasElement, 2)?.getAttribute("aria-description")).toContain(RESTART);
    const line = canvasElement.querySelector<HTMLElement>(".restart-said");
    await expect(line).toHaveTextContent(RESTART);
    await expect(line).toHaveAttribute("aria-hidden", "true");
  },
};

/**
 * **What a row says, in its card** (#3886): the keyboard rests on the row at its task limit,
 * and its card comes up with the limit's whole sentence and what waits on memory, with where
 * they are named. The card describes the row while it is up, so a screen reader is told them
 * there, and a sighted keyboard user reads them with no hover. Held to axe with the card up.
 */
export const SaidInItsCard: Story = {
  // The card stands over the canvas's edge, where a picture would be of the popover's place.
  parameters: { screenshot: false },
  render: () => <SaidUnderInItsPanel />,
  play: async ({ canvasElement }) => {
    const row = rowOf(canvasElement, 1);
    await expect(row).not.toBeNull();
    await tabInto(() => row);
    await untilFocused(() => rowOf(canvasElement, 1), "the first row");
    const card = await waitFor(
      () => {
        const up = document.querySelector<HTMLElement>('.chat-card [role="tooltip"]');
        if (up === null) throw new Error("no card is up");
        return up;
      },
      { timeout: 3000 },
    );
    // Once it has arrived: the popover family fades it in from nothing (`data-entering`), and
    // axe, after the play, reads its words' contrast as they are drawn.
    await waitFor(
      () => {
        expect(card.closest("[data-entering]")).toBeNull();
        expect(card).toBeVisible();
      },
      { timeout: 3000 },
    );
    await expect(card).toHaveTextContent(UNDER[0].atLimit?.said ?? "");
    await expect(card).toHaveTextContent("1 dispatch waits on memory");
    await expect(card).toHaveTextContent(ON_MEMORY_SAID);
    await expect(row).toHaveAttribute("aria-describedby", card.id);
    expectDrawnWhole(card, "The chat's card");
  },
};

/** A handoff and a task the chat in front started, each in no pane (#4759): the handoff not
 *  looked at yet, the task on a harness that can't report asks, and a third with a note in the
 *  Notices centre. */
const ARRIVED = chatsTree([
  listed(1),
  listed(2, {
    name: "fix the login",
    parent: 1,
    mode: "handoff",
    from: "steward 1",
    tab: false,
    unseen: true,
  }),
  listed(3, {
    name: "check the queue",
    parent: 1,
    mode: "task",
    from: "steward 1",
    tab: false,
    harness: "Codex",
    cantReport: true,
  }),
  listed(4, { name: "tidy the docs", tab: false }),
]);

function ArrivedInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 320 }}
      >
        <ChatsSection rows={ARRIVED} front={1} noted={new Set([4])} onOpen={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **Rows of chats that took no pane** (#4759, spec #4750 stories 26 to 28): the handoff's row
 * says "new" in words until it has been on screen; the task that can't report asks keeps the
 * faint hand, quiet and never the needs-you colour; the chat with a note in the Notices centre
 * has a bell. Each mark is named for a screen reader. The picture is the four rows.
 */
export const ArrivedNewAndNoted: Story = {
  render: () => <ArrivedInItsPanel />,
  play: async ({ canvasElement }) => {
    await expect(rowOf(canvasElement, 2)?.querySelector('[data-mark="new"]')).toHaveTextContent(
      "new",
    );
    await expect(
      rowOf(canvasElement, 3)?.querySelector('[data-mark="cant-report"]'),
    ).toHaveAccessibleName("Can't report asks: look at it from time to time");
    await expect(
      rowOf(canvasElement, 4)?.querySelector('[data-mark="noted"]'),
    ).toHaveAccessibleName("A notice about it is in the Notices centre");
    // The keyboard's way: the list is one stop, and the marks take none of their own.
    await tabInto(() => rowOf(canvasElement, 1));
    await untilFocused(() => rowOf(canvasElement, 1), "the first row");
    expectFocusInSight();
    // A focused row opens its tip after a delay, so a picture taken now catches it open or not.
    // The picture is the four rows: let the keyboard go before it is taken.
    (document.activeElement as HTMLElement | null)?.blur();
    // The keyboard rested on a row, so its card may be up on a slow runner (#6073).
    await waitFor(() =>
      expect(
        canvasElement.ownerDocument.querySelector('[data-testid^="chat-card-"]'),
        "no card is up once the keyboard has left",
      ).toBeNull(),
    );
  },
};

/** A session, the task it asked for, its browser, and what its earlier tasks came to: one
 *  failed, which stands alone, and two done, folded into one row (#3198). */
const WHOLE = chatsTree([
  listed(1, { name: "steward 1" }),
  listed(2, { name: "check staging", persona: "devops", parent: 1, mode: "task", tab: false }),
]);

const BROWSER: ChatBrowser = {
  session: 1,
  name: "b1",
  program: "B1",
  unended: false,
  pinned: false,
  was: null,
  login: null,
  driver: null,
  pool: null,
  secrets: [],
};

const ENDED = (id: string, name: string, more: Partial<FinishedTask> = {}): FinishedTask => ({
  id,
  asker: 1,
  name,
  chat: null,
  chat_id: null,
  did_not_start: false,
  attempts: 0,
  waits: null,
  persona: "devops",
  how: "done",
  outcome: "done",
  folds: true,
  report: `${name}: all good.`,
  changed: null,
  ended: null,
  place: "smart-ide",
  branch: null,
  reopens: true,
  not_reopened: null,
  ...more,
});

const FINISHED = new Map([
  [
    1,
    [
      ENDED("t1", "count rows", { how: "failed", outcome: "failed", folds: false }),
      ENDED("t2", "tidy up"),
      ENDED("t3", "read the logs"),
    ],
  ],
]);

/** The session with everything a row can hold under it, in the side panel. */
function WholeInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats({ ...nothingKnown, bySession: { 2: "running" } })}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 300, blockSize: 360 }}
      >
        <ChatsSection
          rows={WHOLE}
          front={1}
          onOpen={() => {}}
          finished={FINISHED}
          browsers={new Map([[1, [{ browser: BROWSER, chat: "steward 1" }]]])}
          onBrowser={() => {}}
        />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **A session with a task, a browser and finished tasks, as rows of the tree** (#3198): its
 * browser, then its task, then the failed task that stands alone, then the "Finished (2)" row the
 * done ones fold into. The arrows walk them all; Enter on the failed one shows its report under
 * its line; → goes on into its buttons and ← comes back; → opens "Finished (2)" and ↓ moves into
 * it. The picture is the rows at rest.
 */
export const WithATaskABrowserAndFinished: Story = {
  render: () => <WholeInItsPanel />,
  play: async ({ canvasElement }) => {
    const rows = () => within(canvasElement).getAllByRole("row");
    const named = (name: string) => () =>
      rows().find((one) => one.getAttribute("aria-label") === name) ?? null;
    await expect(rows().map((one) => one.getAttribute("aria-label"))).toEqual([
      "steward 1",
      "Browser b1",
      "check staging",
      "count rows",
      "Finished (2)",
    ]);
    // The list's one stop is the chat in front.
    await tabInto(named("steward 1"));
    await untilFocused(named("steward 1"), "steward 1");
    for (const name of ["Browser b1", "check staging", "count rows"]) {
      await userEvent.keyboard("{ArrowDown}");
      await untilFocused(named(name), name);
      expectFocusInSight();
    }
    // The failed task's report, under its line, on Enter.
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(
        within(canvasElement).getByRole("region", { name: "Report of count rows" }),
      ).toHaveTextContent("count rows: all good."),
    );
    // Its buttons, by →, and back to the row by ←.
    await userEvent.keyboard("{ArrowRight}");
    await untilFocusWithin(named("count rows"), "a button of count rows");
    await expect(document.activeElement).not.toBe(named("count rows")());
    expectFocusInSight();
    await userEvent.keyboard("{ArrowLeft}");
    await untilFocused(named("count rows"), "count rows again");
    // Shut again, so the picture is the rows at rest.
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(named("Finished (2)"), "Finished (2)");
    // → opens it; ↓ goes on to its first row (→ on the open row would go into its own Clear
    // finished, as the APG treegrid's → does).
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(named("tidy up")()).not.toBeNull());
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(named("tidy up"), "tidy up");
    expectFocusInSight();
    // ← goes back to "Finished (2)", and ← again shuts it.
    await userEvent.keyboard("{ArrowLeft}");
    await untilFocused(named("Finished (2)"), "Finished (2) again");
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(named("tidy up")()).toBeNull());
    (document.activeElement as HTMLElement | null)?.blur();
  },
};

/** A session and two of its tasks: one waits on its request, and one is at work (#10654). */
const WAITS = chatsTree([
  listed(1, { name: "steward 1" }),
  listed(2, {
    name: "build the form",
    persona: "builder",
    parent: 1,
    mode: "task",
    tab: false,
    report: "sent",
    request: 4123,
    requestRepo: "app",
  }),
  listed(3, { name: "check staging", persona: "devops", parent: 1, mode: "task", tab: false }),
]);

/** Asleep, as a task that waits on its request is, and still said by what it waits on. */
const WAITS_STATES: ChatStates = {
  ...nothingKnown,
  bySession: { 2: "waiting", 3: "running" },
  hibernated: { 2: true },
};

/** The three rows, in the side panel. */
function WaitingInItsPanel() {
  return (
    <ChatsHere.Provider value={fixedChats(WAITS_STATES)}>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 300, blockSize: 240 }}
      >
        <ChatsSection rows={WAITS} front={1} onOpen={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **A task that waits on its request** (#10654): it keeps its row under the session that asked for
 * it, in no "Finished" fold, with Waiting's hourglass on its mark. Its description says which
 * request and what the wait means. The picture is the rows at rest.
 */
export const ATaskWaitingOnItsRequest: Story = {
  render: () => <WaitingInItsPanel />,
  play: async ({ canvasElement }) => {
    const names = within(canvasElement)
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label"));
    await expect(names).toEqual(["steward 1", "build the form", "check staging"]);
    await tabInto(() => rowOf(canvasElement, 1));
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => rowOf(canvasElement, 2), "the waiting task");
    expectFocusInSight();
    const task = rowOf(canvasElement, 2);
    await expect(task?.querySelector('[data-scope="chat-mark"][data-part="root"]')).toHaveAttribute(
      "data-variant",
      "waiting",
    );
    await expect(task?.getAttribute("aria-description")).toContain(
      "Waiting on request 4123 of `app`.",
    );
    (document.activeElement as HTMLElement | null)?.blur();
    // The keyboard rested on a row, so its card may be up on a slow runner (#6073).
    await waitFor(() =>
      expect(
        canvasElement.ownerDocument.querySelector('[data-testid^="chat-card-"]'),
        "no card is up once the keyboard has left",
      ).toBeNull(),
    );
  },
};

/** "#731 · Tidy the changelog", closed at 11:00 local time, once #702 before a restart. */
const CLOSED: ClosedChat = {
  number: 731,
  id: "01K6CHATS0000000000000000C",
  earlier: [702],
  found_by: null,
  title: "Tidy the changelog",
  place: "smart-ide",
  // Local time, so every cell says 11:00 whatever its clock's zone.
  ended: "2026-11-12T11:00:00",
};

/** Its card, as `chat_by_id` answers for it. */
const CLOSED_CARD: ChatCard = {
  number: 731,
  chat: "01K6CHATS0000000000000000C",
  title: "Tidy the changelog",
  ended: "2026-11-12T11:00:00",
  place: "smart-ide",
  started_by: "you",
  screen_kept: false,
  chat_reopen: "reopens",
  task: null,
  found_by: null,
};

/** The open chats beside it: none of them about the changelog. */
const BESIDE = chatsTree([listed(1), listed(2, { name: "count rows" })]);

/** The Chats view of a project that has a closed chat, in the side panel. */
function WithAClosedChatInItsPanel() {
  return (
    <ChatsHere.Provider
      value={{ ...fixedChats(nothingKnown), plane: "/projects/alpha" as unknown as PlaneId }}
    >
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 300, blockSize: 320 }}
      >
        <ChatsSection rows={BESIDE} front={1} onOpen={() => {}} onPress={() => {}} />
      </div>
    </ChatsHere.Provider>
  );
}

/**
 * **A closed chat the filter finds, under *Closed chats*** (#6484): typed words find it by its
 * title, under one *Closed chats* row after the open chats, drawn as a session row's words in
 * the secondary tier with when it closed at its end. The arrows reach it from the list's one
 * stop; Enter opens its card beside it, and Escape hands the keyboard back to the row. The
 * picture is the rows at rest.
 */
export const AClosedChatTheFilterFinds: Story = {
  render: () => <WithAClosedChatInItsPanel />,
  beforeEach: () => {
    mockIPC((cmd, args) => {
      if (cmd === "closed_chats") return [CLOSED];
      if (cmd === "chat_by_id")
        return (args as { id: string }).id === CLOSED.id
          ? { is: "ended", card: CLOSED_CARD }
          : { is: "no_chat" };
      return null;
    });
    return () => clearMocks();
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await userEvent.type(canvas.getByRole("searchbox", { name: /^Filter chats/ }), "changelog");
    const tree = () => canvas.queryByRole("treegrid", { name: "Chats of this project" });
    const rows = () => (tree() === null ? [] : within(tree() as HTMLElement).getAllByRole("row"));
    const named = (name: RegExp) => () =>
      rows().find((one) => name.test(one.getAttribute("aria-label") ?? "")) ?? null;
    const closed = named(/^#731 · Tidy the changelog/);
    await waitFor(() => expect(closed()).not.toBeNull());
    await expect(named(/^Closed chats/)()).not.toBeNull();
    await expect(canvas.getByText("Only a closed chat matches the filter.")).toBeVisible();

    // The list's one stop, then the arrows down to the closed chat.
    await tabInto(tree);
    for (let step = 0; step < 4 && document.activeElement !== closed(); step++) {
      await userEvent.keyboard("{ArrowDown}");
    }
    await untilFocused(closed, "the closed chat's row");
    expectFocusInSight();

    // Enter opens its card beside it, which takes the keyboard.
    await userEvent.keyboard("{Enter}");
    const card = await screen.findByRole("dialog", { name: "#731 · Tidy the changelog" });
    await untilFocusWithin(() => card, "the card takes the keyboard");
    await expect(within(card).getByRole("button", { name: "Reopen" })).not.toHaveAttribute(
      "aria-disabled",
      "true",
    );
    // Escape takes it down and hands the keyboard back to the row.
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await untilFocused(closed, "Escape hands the keyboard back to the row");
    (document.activeElement as HTMLElement | null)?.blur();
  },
};

/** 500 chats in two workspaces, a failed task under every tenth: rows of two heights. */
const LONG = chatsTree(
  Array.from({ length: 500 }, (_, at) =>
    listed(at + 1, { workspace: at < 250 ? "smart-ide" : "website" }),
  ),
);
const LONG_FINISHED = new Map(
  Array.from({ length: 50 }, (_, at) => {
    const asker = (at + 1) * 10;
    const more = { asker, how: "failed", outcome: "failed", folds: false } as const;
    return [asker, [ENDED(`long-${asker}`, `check a long name to the end ${asker}`, more)]];
  }),
);

/** The long list by workspace, and buttons that go to a chat far down it, and that leave the first
 *  90 chats of it or bring all 500 back. */
function LongInItsPanel() {
  const [reveal, setReveal] = useState<{ asker: number; at: number }>();
  const [few, setFew] = useState(false);
  useEffect(() => {
    setChatsListPrefs({ grouped: true });
    return () => setChatsListPrefs(DEFAULT_CHATS_LIST);
  }, []);
  return (
    <ChatsHere.Provider value={fixedChats(nothingKnown)}>
      <Button onPress={() => setReveal({ asker: 333, at: 1 })}>Go to chat 333</Button>
      <Button onPress={() => setFew((was) => !was)}>{few ? "All 500" : "The first 90"}</Button>
      <div
        {...panelRoot("side")}
        aria-label="Navigation"
        role="region"
        style={{ display: "flex", flexDirection: "column", inlineSize: 260, blockSize: 400 }}
      >
        <ChatsSection
          rows={few ? LONG.slice(0, 90) : LONG}
          front={1}
          onOpen={() => {}}
          finished={LONG_FINISHED}
          reveal={reveal}
        />
      </div>
    </ChatsHere.Provider>
  );
}

/** The view of the long list, its rows in the page, and a check that those in sight touch. */
function theLongList(canvasElement: HTMLElement) {
  const view = canvasElement.querySelector<HTMLElement>(".chats-section") as HTMLElement;
  const rows = () => [
    ...view.querySelectorAll<HTMLElement>('[data-scope="tree"][data-part="root"]'),
  ];
  /** The rows in sight, in order, each where the one before it ends and a hairline on. */
  const touch = () => {
    const seen = view.getBoundingClientRect();
    const boxes = rows()
      .map((row) => row.getBoundingClientRect())
      .filter((box) => box.bottom > seen.top && box.top < seen.bottom)
      .sort((one, other) => one.top - other.top);
    expect(boxes.length).toBeGreaterThan(5);
    expect(boxes[boxes.length - 1].bottom).toBeGreaterThan(seen.bottom - 40);
    const gaps = boxes.slice(1).map((box, at) => box.top - boxes[at].bottom);
    expect(Math.min(...gaps)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...gaps)).toBeLessThan(4);
  };
  return { view, rows, touch };
}

/** What `read` answers in the next picture the browser draws: after its frame's layout and the
 *  sizes it tells of, before it paints. */
const inTheNextPicture = <T,>(read: () => T) =>
  new Promise<T>((done) =>
    requestAnimationFrame(() => {
      const last = new ResizeObserver(() => {
        last.disconnect();
        done(read());
      });
      last.observe(document.body);
    }),
  );

/**
 * **A list of 500 chats has only the rows in sight in the page** (#11109), and is laid out as one
 * that has them all: each row touches the next, a group's name stands under the head as its rows
 * scroll, and the row the keyboard or a reveal comes to is wholly in sight, though the rows over
 * it were never measured before. Laid out by the browser, which is what a window test cannot see.
 */
export const FiveHundredChats: Story = {
  render: () => <LongInItsPanel />,
  // What it holds to is where rows stand; its rows at rest are the other stories'.
  parameters: { screenshot: false },
  play: async ({ canvasElement }) => {
    const { view, rows, touch } = theLongList(canvasElement);
    const head = view.querySelector<HTMLElement>(':scope > [data-part="top"]') as HTMLElement;
    const chat = (session: number) => () => rowOf(canvasElement, session);
    await waitFor(() => expect(chat(1)()).not.toBeNull());
    await expect(rows().length).toBeLessThan(60);
    await waitFor(touch);

    // Scrolled a way down: rows there, few of them, and the group's name right under the head.
    view.scrollTop = 3000;
    await waitFor(() => {
      touch();
      const name = view.querySelector('[data-scope="tree"][data-part="header"]');
      const under =
        (name as HTMLElement).getBoundingClientRect().top - head.getBoundingClientRect().bottom;
      expect(Math.abs(under)).toBeLessThanOrEqual(1);
    });
    await expect(rows().length).toBeLessThan(60);

    // Straight after a scroll the rows take the pointer.
    view.scrollTop = 3200;
    const middle = view.getBoundingClientRect();
    const under = await inTheNextPicture(() =>
      document.elementFromPoint(middle.left + 120, middle.top + 250),
    );
    await expect(under?.closest('[data-scope="tree"][data-part="root"]') ?? null).not.toBeNull();

    // To the end and back by the keyboard.
    rows()[3].focus();
    await userEvent.keyboard("{End}");
    await untilFocused(
      () => rows().find((row) => row.dataset.taskId === "long-500") ?? null,
      "the last row",
    );
    await waitFor(() => {
      touch();
      expectFocusInSight();
    });
    await userEvent.keyboard("{Home}");
    await untilFocused(chat(1), "the first row");
    await waitFor(expectFocusInSight);

    // A chat asked for far down, which was not in the page.
    await expect(chat(333)()).toBeNull();
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Go to chat 333" }));
    await untilFocused(chat(333), "chat 333");
    await waitFor(() => {
      touch();
      expectFocusInSight();
    });

    // Its card, as any row's.
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(chat(334), "chat 334");
    await waitFor(() => expect(aCardIsUp()).toBe(true));
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(aCardIsUp()).toBe(false));
  },
};

/**
 * **Hidden and shown, the long list is where it was** (#11109), in the first picture of it, its
 * rows there: as the side panel is put away and brought back.
 */
export const FiveHundredChatsShownAgain: Story = {
  render: () => <LongInItsPanel />,
  parameters: { screenshot: false },
  play: async ({ canvasElement }) => {
    const { view, touch } = theLongList(canvasElement);
    await waitFor(touch);
    view.scrollTop = 6000;
    await waitFor(touch);
    await drawn();
    const at = view.scrollTop;
    await expect(at).toBeGreaterThan(5000);
    const panel = view.parentElement as HTMLElement;
    panel.style.display = "none";
    await drawn();
    panel.style.display = "flex";
    await expect(
      await inTheNextPicture(() => {
        touch();
        return view.scrollTop;
      }),
    ).toBe(at);
    await drawn();
    await expect(view.scrollTop).toBe(at);
    touch();
  },
};

/**
 * **A list that comes to have more than 100 rows, or fewer, while it is scrolled** (#11109) is the
 * same list: where it was, its rows in sight, and a report open in it still open.
 */
export const OverAHundredAndBack: Story = {
  render: () => <LongInItsPanel />,
  parameters: { screenshot: false },
  play: async ({ canvasElement }) => {
    const { view, rows, touch } = theLongList(canvasElement);
    const press = (name: string) =>
      userEvent.click(within(canvasElement).getByRole("button", { name }));
    await waitFor(touch);
    view.scrollTop = 1500;
    await waitFor(touch);
    const task = () => rows().find((row) => row.dataset.taskId === "long-50") ?? null;
    await waitFor(() => expect(task()).not.toBeNull());
    await userEvent.click(
      within(task() as HTMLElement).getByText("check a long name to the end 50"),
    );
    const report = () => within(view).queryByText("check a long name to the end 50: all good.");
    await waitFor(() => expect(report()).not.toBeNull());
    await drawn();
    const at = view.scrollTop;
    const top = () => (task() as HTMLElement).getBoundingClientRect().top;
    const stood = top();

    for (const [name, all] of [
      ["The first 90", true],
      ["All 500", false],
    ] as const) {
      await press(name);
      await waitFor(() => {
        if (all) expect(rows().length).toBeGreaterThan(90);
        else expect(rows().length).toBeLessThan(60);
      });
      touch();
      await expect(view.scrollTop).toBe(at);
      await expect(Math.abs(top() - stood)).toBeLessThanOrEqual(1);
      await expect(report()).not.toBeNull();
    }
  },
};

export const TemporaryWholeListShownAgain: Story = {
  render: () => (
    <div
      {...panelRoot("side")}
      style={{ display: "flex", flexDirection: "column", blockSize: 400 }}
    >
      <section data-testid="whole" style={{ overflow: "auto", flex: 1, minBlockSize: 0 }}>
        <Tree aria-label="Whole" size="sm">
          {Array.from({ length: 500 }, (_, at) => (
            <TreeRow key={at} id={at} textValue={`row ${at}`} content={`row ${at}`} />
          ))}
        </Tree>
      </section>
    </div>
  ),
  parameters: { screenshot: false },
  play: async ({ canvasElement }) => {
    const view = within(canvasElement).getByTestId("whole");
    view.scrollTop = 6000;
    await drawn();
    const was = view.scrollTop;
    const panel = view.parentElement as HTMLElement;
    panel.style.display = "none";
    await drawn();
    panel.style.display = "flex";
    const atOnce = view.scrollTop;
    const first = await inTheNextPicture(() => view.scrollTop);
    await drawn();
    throw new Error(`WHOLE was ${was}, at once ${atOnce}, first ${first}, later ${view.scrollTop}`);
  },
};
