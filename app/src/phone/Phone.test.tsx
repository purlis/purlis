// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** The phone layout (#9763, #10099): its tabs and where each screen goes back to, what an answer
 *  waits for, what it never sends, and what is never drawn. Its look, keyboard and axe are its
 *  stories' (`Phone.stories.tsx`). */
import type { ReactNode } from "react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { pinClock } from "../rowClock";
import { DRAWN_JUST_NOW } from "./AskPage";
import type {
  Acted,
  Ask,
  Chat,
  Home,
  KeptAnswer,
  ScreenSaid,
  Shown,
  Unlock,
  Unlocked,
} from "./home";
import { LISTED_WITHIN } from "./NewChat";
import { backSaid } from "./Page";
import { Phone } from "./Phone";
import { SEARCH_LOOKS_IN } from "./Chats";
import {
  FOOTER_COLOURS,
  GROUPED,
  GROUPED_TODAY,
  STARTS,
  INSTALL,
  NESTED,
  NOT_WHOLE,
  NOW,
  ORDER_PAGE,
  PUSH,
  ROUND_PRICES,
  sampleHome,
  sampleUnlock,
  SHOWN,
  TROUBLED,
  withAsks,
} from "./sample";
import { NOT_KNOWN } from "./said";

afterEach(cleanup);

// jsdom has no `matchMedia`, and xterm asks it for the display's pixel ratio as it opens.
vi.stubGlobal("matchMedia", (query: string) => ({
  matches: false,
  media: query,
  addEventListener: () => {},
  removeEventListener: () => {},
  addListener: () => {},
  removeListener: () => {},
}));

/** A promise and the way to settle it. */
function later<T>() {
  let settle!: (value: T) => void;
  const promise = new Promise<T>((resolve) => {
    settle = resolve;
  });
  return { promise, settle };
}

function phone({
  shown = withAsks([INSTALL]),
  home = {},
  unlock = sampleUnlock,
  settleMs = 0,
  settings,
}: {
  shown?: Shown;
  home?: Partial<Home>;
  unlock?: Unlock;
  settleMs?: number;
  settings?: ReactNode;
} = {}) {
  const act = vi.fn<Home["act"]>(() =>
    Promise.resolve<Acted>({ class: "done", outcome: { done: {} } }),
  );
  const held = sampleHome({ act, ...home });
  const draw = (now: Shown) => (
    <Phone shown={now} home={held} unlock={unlock} settleMs={settleMs} settings={settings} />
  );
  const { rerender } = render(draw(shown));
  return { act, user: userEvent.setup(), show: (now: Shown) => rerender(draw(now)) };
}

const row = (name: RegExp) => screen.getByRole("row", { name });
const button = (name: string) => screen.getByRole("button", { name });
const tab = (name: string) => screen.getByRole("link", { name });
/** Goes to the Chats tab, and opens the chat whose row starts with `name`. */
const openChat = async (user: ReturnType<typeof userEvent.setup>, name: RegExp) => {
  await user.click(tab("Chats"));
  const chats = screen.getByRole("grid", { name: "Chats" });
  await user.click(within(chats).getByRole("row", { name }));
};
/** Shows one of an open chat's tabs: Conversation, Changes or Screen. */
const showTab = (user: ReturnType<typeof userEvent.setup>, name: string) =>
  user.click(screen.getByRole("tab", { name }));
/** Opens a file that an open chat's branch changed. */
const openAFile = async (user: ReturnType<typeof userEvent.setup>) => {
  await showTab(user, "Changes");
  await user.click(await screen.findByRole("row", { name: /map\.png/ }));
  await screen.findByRole("heading", { level: 2, name: "site/images/map.png" });
};
const openTheAsk = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(row(/^Order page: Run this command/));
  await screen.findByRole("heading", { level: 2, name: "Order page" });
};

describe("the Inbox", () => {
  it("lists the answers sent later, with what each came to", () => {
    const answers: KeptAnswer[] = [
      {
        action: "01JONE",
        project: INSTALL.project,
        chat: 4,
        ask: INSTALL.ask,
        digest: "a1",
        label: "Deny",
        says: "Run this command in the shop folder",
      },
      {
        action: "01JTWO",
        project: INSTALL.project,
        chat: 5,
        ask: "01JGONE",
        digest: "b1",
        label: "Deny",
        says: "Delete the build folder",
        acted: { class: "nothing_done", outcome: { too_old: {} } },
      },
    ];
    phone({ shown: { ...withAsks([INSTALL]), reached: false, answers } });
    const kept = within(screen.getByRole("region", { name: "Answers sent later" }));
    expect(kept.getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(
      kept.getByText(
        "Your computer couldn't be reached within 24 hours, so your answer, Deny, did nothing.",
      ),
    ).toBeInTheDocument();
  });

  it("lists what runs out first before what has waited longest, and counts it", () => {
    phone({ shown: SHOWN });
    const waiting = screen.getByRole("grid", { name: "Waiting for you" });
    const names = within(waiting)
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label")?.split(":")[0]);
    expect(names).toEqual(["Order page", "Opening hours › Release", "Price import"]);
    const title = screen.getByRole("heading", { level: 2, name: /^Waiting for you/ });
    expect(title).toHaveAccessibleName(/3 asks wait for you$/);
  });

  it("offers no answer in the list", () => {
    phone({ shown: SHOWN });
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
  });

  it("says Quiet and away only where the home reports them", () => {
    const { show } = phone({ shown: SHOWN });
    expect(screen.queryByText(/Quiet|away/)).toBeNull();
    const { now } = SHOWN.snapshot;
    const marks = { quiet: { until: now + 5_400 }, away: { since: now - 3_600 } };
    show({ ...SHOWN, snapshot: { ...SHOWN.snapshot, marks } });
    // One status is in a reader's reach: the open tab's.
    const standing = within(screen.getByRole("status"));
    expect(standing.getByText("Quiet is on for another 2h.")).toBeInTheDocument();
    expect(standing.getByText("You've been away from your computer for 1h.")).toBeInTheDocument();
  });
});

describe("the Inbox's stuck and failed chats", () => {
  const TROUBLE = "Stuck or failed";
  /** `TROUBLED` with `chat` as `to` says. */
  const withChat = (chat: string, to: Partial<Chat>): Shown => ({
    ...TROUBLED,
    snapshot: {
      ...TROUBLED.snapshot,
      chats: TROUBLED.snapshot.chats.map((one) => (one.chat === chat ? { ...one, ...to } : one)),
    },
  });
  const listed = (name: string) =>
    within(screen.getByRole("grid", { name }))
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label"));

  it("lists them between the asks and the finished work, stuck first", () => {
    phone({ shown: TROUBLED });
    expect(listed(TROUBLE)).toEqual([
      "Round prices to 0.05, Chat, Stuck?. Running the price tests again.",
      "Footer colours, Chat, Failed. Changing the link colour in the footer.",
    ]);
    const lists = screen.getAllByRole("grid").map((one) => one.getAttribute("aria-labelledby"));
    const headings = lists.map((id) => document.getElementById(id ?? "")?.textContent);
    expect(headings).toEqual(["Waiting for you", TROUBLE, "Finished"]);
  });

  it("opens the chat from its row, and counts none of them as an ask", async () => {
    const { user } = phone({ shown: TROUBLED });
    expect(tab("Inbox")).toHaveAccessibleDescription("3 asks wait for you");
    const trouble = within(screen.getByRole("grid", { name: TROUBLE }));
    await user.click(trouble.getByRole("row", { name: /^Footer colours/ }));
    await screen.findByRole("heading", { level: 2, name: "Footer colours" });
  });

  it("lists a chat by the state the computer gives it, and by nothing else", () => {
    const { show } = phone({ shown: TROUBLED });
    expect(listed(TROUBLE)).toHaveLength(2);
    // Its run ended and it was last heard long ago, but the computer calls it neither.
    show(withChat(FOOTER_COLOURS, { chat_state: "ended", last: NOW - 90_000 }));
    expect(listed(TROUBLE)).toHaveLength(1);
    // The computer cleared Stuck? on the other: "It's fine" was pressed there.
    show(withChat(ROUND_PRICES, { chat_state: "working" }));
    expect(listed(TROUBLE)).toEqual([expect.stringMatching(/^Footer colours/)]);
    show(GROUPED);
    expect(screen.queryByRole("grid", { name: TROUBLE })).toBeNull();
  });

  it("lets a failure go after a day, as the computer's Inbox does, and never a stuck chat", () => {
    const { show } = phone({ shown: withChat(FOOTER_COLOURS, { last: NOW - 86_399 }) });
    expect(listed(TROUBLE)).toHaveLength(2);
    show(withChat(FOOTER_COLOURS, { last: NOW - 86_400 }));
    expect(listed(TROUBLE)).toEqual([expect.stringMatching(/^Round prices/)]);
    show(withChat(ROUND_PRICES, { last: NOW - 200_000 }));
    expect(listed(TROUBLE)).toHaveLength(2);
  });

  it("lists a chat once: under its ask, or as failed and not as finished", () => {
    const failedOne = { chat: FOOTER_COLOURS, at: NOW - 8_000 };
    const { show } = phone({
      shown: {
        ...TROUBLED,
        snapshot: {
          ...TROUBLED.snapshot,
          finished: [...(TROUBLED.snapshot.finished ?? []), failedOne],
        },
      },
    });
    expect(listed(TROUBLE)).toHaveLength(2);
    expect(listed("Finished")).toEqual([expect.stringMatching(/^Footer links/)]);
    show(withChat(ORDER_PAGE, { chat_state: "failed" }));
    expect(listed("Waiting for you")).toEqual(
      expect.arrayContaining([expect.stringMatching(/^Order page/)]),
    );
    expect(listed(TROUBLE)).toHaveLength(2);
  });

  it("says to open the chat where the computer sent no line of it", () => {
    phone({ shown: withChat(ROUND_PRICES, { line: undefined }) });
    expect(listed(TROUBLE)[0]).toBe(
      "Round prices to 0.05, Chat, Stuck?. Open the chat to see why.",
    );
  });

  it("does not say nothing waits while a chat is stuck", () => {
    const { snapshot } = TROUBLED;
    phone({ shown: { ...TROUBLED, snapshot: { ...snapshot, asks: [], finished: [] } } });
    expect(listed(TROUBLE)).toHaveLength(2);
    expect(screen.queryByText("Nothing waits for you")).toBeNull();
  });
});

describe("the tabs", () => {
  it("counts what waits on the Inbox tab, and draws no count when nothing does", () => {
    const { show } = phone({ shown: SHOWN });
    expect(tab("Inbox")).toHaveAccessibleDescription("3 asks wait for you");
    expect(tab("Inbox")).toHaveAttribute("aria-current", "page");
    show(withAsks([]));
    expect(tab("Inbox")).not.toHaveAttribute("aria-describedby");
  });

  it("lists the chats on the Chats tab, and none on the Inbox", async () => {
    const { user } = phone({ shown: SHOWN });
    expect(screen.queryByRole("grid", { name: "Chats" })).toBeNull();
    await user.click(tab("Chats"));
    expect(tab("Chats")).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("heading", { level: 1, name: "Chats" })).toBeInTheDocument();
    const names = within(screen.getByRole("grid", { name: "Chats" }))
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label")?.split(",")[0]);
    expect(names).toEqual(["Order page", "Opening hours", "Price import", "Footer links"]);
  });

  it("keeps each tab's screen while the other tab is open", async () => {
    const { user } = phone();
    await openTheAsk(user);
    await user.click(tab("Chats"));
    expect(screen.queryByRole("heading", { level: 2, name: "Order page" })).toBeNull();
    expect(screen.getByText("Nothing is open")).toBeInTheDocument();
    await user.click(tab("Inbox"));
    expect(screen.getByRole("heading", { level: 2, name: "Order page" })).toBeInTheDocument();
  });

  it("keeps a tab's status line while the other tab is open", async () => {
    const { user } = phone({ shown: { ...SHOWN, reached: false } });
    const standing = screen.getByRole("status");
    await user.click(tab("Chats"));
    expect(screen.getByRole("status")).not.toBe(standing);
    await user.click(tab("Inbox"));
    expect(screen.getByRole("status")).toBe(standing);
  });

  it("goes back to a tab's first screen when the tab it is on is pressed", async () => {
    const { user } = phone({ shown: SHOWN });
    await openChat(user, /^Footer links/);
    await openAFile(user);
    await user.click(tab("Chats"));
    expect(screen.queryByRole("heading", { level: 2 })).toBeNull();
    expect(screen.getByText("Nothing is open")).toBeInTheDocument();
  });

  it("opens Settings from the computer button, and goes back to the tab it was opened on", async () => {
    const { user } = phone({ settings: <p>This phone&apos;s pairing</p> });
    await user.click(tab("Chats"));
    await user.click(button("Your computer and settings"));
    await screen.findByRole("heading", { level: 2, name: "Settings" });
    expect(screen.getByText("This phone's pairing")).toBeInTheDocument();
    await user.click(button("Back to Chats"));
    await waitFor(() => expect(button("Your computer and settings")).toHaveFocus());
  });

  it("offers no computer button where Settings holds nothing", () => {
    phone();
    expect(screen.queryByRole("button", { name: "Your computer and settings" })).toBeNull();
  });

  it("says Back for a place whose name is longer than 12 characters, and names it whole to a reader", async () => {
    const { user } = phone({ shown: SHOWN });
    await openChat(user, /^Footer links/);
    await openAFile(user);
    // "Footer links" is 12 characters: it fits.
    expect(button("Back to Footer links")).toHaveTextContent(/^Footer links$/);
    await user.click(button("Back to Footer links"));
    expect(button("Back to Chats")).toHaveTextContent(/^Chats$/);
    expect(backSaid("Footer links and pages")).toBe("Back");
  });
});

describe("the Chats tab", () => {
  /** The names of a list's rows, a task's led by two spaces, a fold's line as it is heard. */
  const rowsOf = (list: string) =>
    within(screen.getByRole("grid", { name: list }))
      .getAllByRole("row")
      .map((one) => {
        const said = one.getAttribute("aria-label") ?? "";
        const name = said.split(/[,.]/)[0] ?? "";
        return one.getAttribute("data-level") === "2" ? `  ${name}` : name;
      });
  const toChats = async (shown: Shown) => {
    const drawn = phone({ shown });
    await drawn.user.click(tab("Chats"));
    return drawn;
  };

  it("groups chats by project, then workspace, waiting first, each task under the chat that started it and done chats folded", async () => {
    await toChats(GROUPED);
    expect(screen.getByRole("heading", { level: 2, name: "shop" })).toBeInTheDocument();
    expect(rowsOf("Chats in shop")).toEqual([
      "checkout",
      "Order page",
      "  Payment tests",
      "Cart totals",
      "  Tax rounding",
      "1 done",
      "receipts",
      "Price import",
    ]);
    expect(rowsOf("Chats in website")).toEqual([
      "opening-hours",
      "Opening hours",
      "Not in a workspace",
      "1 done",
    ]);
    expect(row(/^Cart totals, Chat, Waiting on a chat, a task waits for you\./)).toHaveTextContent(
      "Task waits",
    );
  });

  it("keeps what is folded and unfolded when the home sends again and when the other tab is open", async () => {
    const { user, show } = await toChats(GROUPED);
    await user.click(row(/^checkout, 3$/));
    await user.click(
      within(screen.getByRole("grid", { name: "Chats in website" })).getByRole("row", {
        name: "1 done",
      }),
    );
    expect(rowsOf("Chats in shop")).toEqual(["checkout", "receipts", "Price import"]);
    show({ ...GROUPED, snapshot: { ...GROUPED.snapshot, revision: 13 } });
    await user.click(tab("Inbox"));
    await user.click(tab("Chats"));
    expect(rowsOf("Chats in shop")).toEqual(["checkout", "receipts", "Price import"]);
    expect(rowsOf("Chats in website")).toEqual([
      "opening-hours",
      "Opening hours",
      "Not in a workspace",
      "1 done",
      "Footer links",
    ]);
  });

  it("finds chats by their last line, waiting first, each with where it is, and says what it looks in when nothing matches", async () => {
    const { user } = await toChats(GROUPED);
    await user.type(screen.getByRole("searchbox", { name: "Search chats" }), "rounding");
    expect(rowsOf("Chats found")).toEqual(["Tax rounding", "Cart totals"]);
    expect(screen.getByText("2 chats found")).toBeInTheDocument();
    expect(row(/^Tax rounding/)).toHaveAccessibleName(
      "Tax rounding, Task, Waiting on you. shop › checkout",
    );
    await user.type(screen.getByRole("searchbox", { name: "Search chats" }), " nowhere");
    expect(screen.getByText("No chat matches “rounding nowhere”")).toBeInTheDocument();
    expect(screen.getByText(SEARCH_LOOKS_IN)).toBeInTheDocument();
  });

  it("narrows the groups and the search to the project picked, and offers no filter with one project", async () => {
    const { user, show } = await toChats(GROUPED);
    await user.click(screen.getByRole("button", { name: /Project/ }));
    await user.click(screen.getByRole("option", { name: "website" }));
    expect(screen.queryByRole("grid", { name: /shop/ })).toBeNull();
    expect(rowsOf("Chats")).toEqual([
      "opening-hours",
      "Opening hours",
      "Not in a workspace",
      "1 done",
    ]);
    await user.type(screen.getByRole("searchbox", { name: "Search chats" }), "o");
    expect(rowsOf("Chats found")).toEqual(["Opening hours", "Footer links"]);
    const onlyShop = GROUPED.snapshot.chats.filter((one) => one.project_name === "shop");
    show({ ...GROUPED, snapshot: { ...GROUPED.snapshot, chats: onlyShop } });
    expect(screen.queryByRole("button", { name: /Project/ })).toBeNull();
  });

  it("lets go of the project picked once fewer than two projects have a name", async () => {
    const { user, show } = await toChats(GROUPED);
    await user.click(screen.getByRole("button", { name: /Project/ }));
    await user.click(screen.getByRole("option", { name: "website" }));
    expect(screen.queryByRole("grid", { name: /shop/ })).toBeNull();
    const shopUnnamed = GROUPED.snapshot.chats.map((one) => {
      if (one.project_name !== "shop") return one;
      const rest = { ...one };
      delete rest.project_name;
      return rest;
    });
    const projects = (GROUPED.snapshot.projects ?? []).filter((one) => one.name !== "shop");
    show({ ...GROUPED, snapshot: { ...GROUPED.snapshot, projects, chats: shopUnnamed } });
    expect(screen.queryByRole("button", { name: /Project/ })).toBeNull();
    expect(screen.getByRole("grid", { name: "Chats in A project" })).toBeInTheDocument();
    show(GROUPED);
    expect(screen.getByRole("grid", { name: "Chats in shop" })).toBeInTheDocument();
  });

  it("draws a chat's mark, time and last line only where the home sent them", async () => {
    const { show } = await toChats(GROUPED);
    const order = () => row(/^Order page/);
    expect(order().querySelector('[data-scope="chat-mark"]')).not.toBeNull();
    expect(order()).toHaveTextContent("2m");
    show(GROUPED_TODAY);
    expect(order().querySelector('[data-scope="chat-mark"]')).toBeNull();
    expect(order()).not.toHaveTextContent("2m");
    expect(order()).toHaveTextContent("Running");
    // With no Chat state, a chat waits for you by an ask from it, and none by a word of its task.
    expect(screen.queryByText("Task waits")).toBeNull();
    show(SHOWN);
    expect(rowsOf("Chats")).toEqual([
      "Order page",
      "Opening hours",
      "Price import",
      "Footer links",
    ]);
  });

  it("keeps a chat whose last line is hidden in the list and in the Inbox, with the mask as its line", async () => {
    const hidden: Shown = {
      ...GROUPED,
      snapshot: {
        ...GROUPED.snapshot,
        chats: GROUPED.snapshot.chats.map((one) => ({ ...one, line: "***" })),
        finished: (GROUPED.snapshot.finished ?? []).map((one) => ({ ...one, says: "***" })),
      },
    };
    const { user } = phone({ shown: hidden });
    expect(row(/^Footer links: \*\*\*/)).toBeInTheDocument();
    await user.click(tab("Chats"));
    expect(row(/^Order page/)).toHaveTextContent("***");
  });

  it("marks the Inbox's rows by their chat's state only where the home sent it", () => {
    const { show } = phone({ shown: GROUPED });
    expect(row(/^Order page: Run this command/)).toHaveAccessibleName(/\. Waiting on you$/);
    expect(row(/^Footer links: /).querySelector('[data-scope="chat-mark"]')).not.toBeNull();
    show(GROUPED_TODAY);
    expect(
      row(/^Order page: Run this command/).querySelector('[data-scope="chat-mark"]'),
    ).toBeNull();
  });
});

describe("a chat's whole tree", () => {
  /** A list's rows by their names, each two spaces in for each level past the first. */
  const treeOf = (list: HTMLElement) =>
    within(list)
      .getAllByRole("row")
      .map((one) => {
        const name = (one.getAttribute("aria-label") ?? "").split(/[,.]/)[0] ?? "";
        return "  ".repeat(Number(one.getAttribute("data-level") ?? 1) - 1) + name;
      });
  const chats = () => screen.getByRole("grid", { name: "Chats" });
  const sheet = () => screen.findByRole("dialog");
  const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
  const FOLDED = [
    "checkout",
    "Order page",
    "  Tax rounding",
    "  Payment tests",
    "    5 tasks under Payment tests",
    "  Address form",
    "    1 task under Address form",
    "Cart totals",
  ];

  it("draws a chat and its tasks, and folds what is deeper into a line that counts all of it", async () => {
    const { user } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    expect(treeOf(chats())).toEqual(FOLDED);
    const line = row(/^5 tasks under Payment tests/);
    expect(line).toHaveAccessibleName(
      "5 tasks under Payment tests, 1 waiting on you, 1 failed, 2 working",
    );
    expect(line).toHaveTextContent("5 tasks");
    expect(row(/^Order page/)).toHaveTextContent("Task waits");
  });

  it("unfolds one level at a press, in place, and keeps it when the home sends again", async () => {
    const { user, show } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    await user.click(row(/^5 tasks under Payment tests/));
    const once = [
      "    5 tasks under Payment tests",
      "    Card declines",
      "      2 tasks under Card declines",
      "    Refund totals",
      "    Receipts in euro",
    ];
    const from = () => {
      const rows = treeOf(chats());
      return rows.slice(rows.indexOf(once[0]), rows.indexOf(once[0]) + once.length);
    };
    expect(from()).toEqual(once);
    show({ ...NESTED, snapshot: { ...NESTED.snapshot, revision: 13 } });
    await user.click(tab("Inbox"));
    await user.click(tab("Chats"));
    expect(from()).toEqual(once);
    await user.click(row(/^5 tasks under Payment tests/));
    expect(screen.queryByRole("row", { name: /^Card declines/ })).toBeNull();
  });

  it("says which workspace a task works in where it is not its chat's, and lists it once", async () => {
    const { user } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    expect(screen.queryByRole("row", { name: /^receipts/ })).toBeNull();
    await user.click(row(/^1 task under Address form/));
    expect(row(/^Postcode lookup/)).toHaveTextContent("in receipts · Reading the cases.");
  });

  it("says how many tasks an open chat has, or whose task it is, and nothing on a chat alone", async () => {
    const { user } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    await user.click(row(/^Order page/));
    await heading("Order page");
    expect(screen.getByRole("button", { name: /^9 tasks/ })).toHaveAccessibleName(
      "9 tasks, 2 waiting on you, 1 failed, 4 working",
    );
    await user.click(button("Back to Chats"));
    await user.click(row(/^Tax rounding/));
    await heading("Tax rounding");
    expect(button("In Order page")).toBeInTheDocument();
    await user.click(button("Back to Chats"));
    await user.click(row(/^Cart totals/));
    await heading("Cart totals");
    expect(screen.queryByRole("button", { name: /task|^In / })).toBeNull();
  });

  it("opens the whole tree from the top chat, unfolded to where you are, to your tasks and to what waits for you", async () => {
    const { user } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    await user.click(row(/^Payment tests/));
    await user.click(await screen.findByRole("button", { name: /^In Order page · 5 tasks below/ }));
    const open = await sheet();
    expect(open).toHaveAccessibleName("9 tasks in Order page");
    expect(treeOf(within(open).getByRole("grid"))).toEqual([
      "Order page",
      "  Tax rounding",
      "  Payment tests",
      "    5 tasks under Payment tests",
      "    Card declines",
      "      2 tasks under Card declines",
      "      Retry timing",
      "        1 task under Retry timing",
      "    Refund totals",
      "    Receipts in euro",
      "  Address form",
      "    1 task under Address form",
    ]);
    const here = within(open).getByRole("row", { name: /^Payment tests/ });
    expect(here).toHaveAttribute("aria-current", "page");
    expect(here).toHaveTextContent("You are here");
    await waitFor(() => expect(here).toHaveFocus());
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(
      button("In Order page · 5 tasks below, 1 waiting on you, 1 failed, 2 working"),
    ).toHaveFocus();
  });

  it("switches to the chat pressed in this one's place, so Back goes where it went before", async () => {
    const { user } = phone({ shown: NESTED });
    await user.click(tab("Chats"));
    await user.click(row(/^Order page/));
    for (const name of ["Retry timing", "Address form"]) {
      await user.click(await screen.findByRole("button", { name: /tasks?/ }));
      await user.click(within(await sheet()).getByRole("row", { name: new RegExp(`^${name}`) }));
      const title = await heading(name);
      await waitFor(() => expect(title).toHaveFocus());
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(screen.getByRole("tab", { name: "Conversation" })).toHaveAttribute(
        "aria-selected",
        "true",
      );
    }
    await user.click(button("Back to Chats"));
    expect(screen.getByRole("heading", { level: 1, name: "Chats" })).toBeInTheDocument();
  });

  it("keeps the words not sent to each chat over a switch, and lets go of those that were sent", async () => {
    const running: Shown = {
      ...NESTED,
      snapshot: {
        ...NESTED.snapshot,
        chats: NESTED.snapshot.chats.map((one) => ({ ...one, run: "r1", turn: "t1" })),
      },
    };
    const sent = later<Acted>();
    const { user } = phone({ shown: running, home: { act: () => sent.promise } });
    const box = () => screen.getByRole("textbox", { name: "Message" });
    const switchTo = async (name: RegExp) => {
      await user.click(await screen.findByRole("button", { name: /tasks?|^In Order page/ }));
      await user.click(within(await sheet()).getByRole("row", { name }));
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    };
    await user.click(tab("Chats"));
    await user.click(row(/^Order page/));
    await user.type(box(), "Round per line");
    await switchTo(/^Tax rounding/);
    expect(box()).toHaveValue("");
    await user.type(box(), "Per order");
    await switchTo(/^Order page/);
    expect(box()).toHaveValue("Round per line");
    await user.click(button("Send"));
    await switchTo(/^Tax rounding/);
    expect(box()).toHaveValue("Per order");
    await act(async () => sent.settle({ class: "done", outcome: { done: {} } }));
    await switchTo(/^Order page/);
    expect(box()).toHaveValue("");
  });
});

describe("an ask's marks", () => {
  const named = { project: INSTALL.project, item: INSTALL.ask, digest: INSTALL.digest };
  const order = () => row(/^Order page: Run this command/);
  /** `INSTALL` waiting, with the marks the home sends of it. */
  const marked = (marks: Shown["snapshot"]["marks"]): Shown => {
    const shown = withAsks([INSTALL]);
    return { ...shown, snapshot: { ...shown.snapshot, marks } };
  };
  /** A finger carries `on` across by `across`, and lets go. */
  const swipe = (on: HTMLElement, across: number) => {
    const touch = { pointerId: 7, pointerType: "touch", isPrimary: true, button: 0, clientY: 10 };
    fireEvent.pointerDown(on, { ...touch, clientX: 200 });
    fireEvent.pointerMove(on, { ...touch, clientX: 200 + across });
    fireEvent.pointerUp(on, { ...touch, clientX: 200 + across });
  };
  const openMenu = async (user: ReturnType<typeof userEvent.setup>, on: HTMLElement) => {
    act(() => on.focus());
    await user.keyboard("{Shift>}{F10}{/Shift}");
    return screen.findByRole("menu");
  };

  it("marks an ask seen on a swipe left, with no unlock, and does not open it", async () => {
    const { act: acts } = phone();
    swipe(order(), -150);
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(1));
    expect(acts).toHaveBeenCalledWith({ mark: { ...named, mark: { seen: {} } } });
    expect(screen.queryByRole("heading", { level: 2, name: "Order page" })).toBeNull();
  });

  it("asks how long on a swipe right, and snoozes for what is chosen", async () => {
    const { act: acts, user } = phone();
    swipe(order(), 150);
    await screen.findByRole("dialog", { name: "Snooze Order page?" });
    expect(acts).not.toHaveBeenCalled();
    const before = Math.floor(Date.now() / 1000);
    await user.click(button("For 1 hour"));
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(1));
    const [doing] = acts.mock.calls[0];
    if (!("mark" in doing) || !("snoozed" in doing.mark.mark)) throw new Error("not a snooze");
    expect(doing.mark).toMatchObject(named);
    expect(doing.mark.mark.snoozed.until - before).toBeGreaterThanOrEqual(3_600);
    expect(doing.mark.mark.snoozed.until - before).toBeLessThan(3_700);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("snoozes nothing when the question is cancelled", async () => {
    const { act: acts, user } = phone();
    swipe(order(), 150);
    await screen.findByRole("dialog", { name: "Snooze Order page?" });
    await user.click(button("Cancel"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(acts).not.toHaveBeenCalled();
  });

  it("has both in the row's menu", async () => {
    const { act: acts, user } = phone();
    const menu = await openMenu(user, order());
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((one) => one.textContent)).toEqual(["Mark seen", "Snooze…"]);
    await user.click(items[0]);
    await waitFor(() =>
      expect(acts).toHaveBeenCalledWith({ mark: { ...named, mark: { seen: {} } } }),
    );
  });

  it("shows an ask seen on the computer as seen, still waiting, and offers only Snooze", async () => {
    const seen = [{ project: INSTALL.project, ask: INSTALL.ask }];
    const { user } = phone({ shown: marked({ seen }) });
    const waiting = screen.getByRole("grid", { name: "Waiting for you" });
    const ask = within(waiting).getByRole("row", { name: /^Order page: .*\. Seen/ });
    expect(within(ask).getByText("Seen")).toBeInTheDocument();
    const menu = await openMenu(user, ask);
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((one) => one.textContent)).toEqual(["Snooze…"]);
  });

  it("lists an ask snoozed on the computer apart, uncounted, and still opens it", async () => {
    const until = NOW + 7_200;
    const snoozed = [{ project: INSTALL.project, ask: INSTALL.ask, until }];
    const { user, show } = phone({ shown: marked({ snoozed }) });
    expect(screen.queryByRole("grid", { name: "Waiting for you" })).toBeNull();
    expect(tab("Inbox")).not.toHaveAccessibleDescription();
    const apart = screen.getByRole("grid", { name: "Snoozed" });
    expect(
      within(apart).getByRole("row", { name: /^Order page: .*Snoozed until/ }),
    ).toBeInTheDocument();
    show(marked(undefined));
    expect(screen.getByRole("grid", { name: "Waiting for you" })).toBeInTheDocument();
    expect(screen.queryByRole("grid", { name: "Snoozed" })).toBeNull();
    show(marked({ snoozed }));
    await user.click(within(screen.getByRole("grid", { name: "Snoozed" })).getByRole("row"));
    await screen.findByRole("heading", { level: 2, name: "Order page" });
  });

  it("offers neither while the computer is not reached", async () => {
    const { act: acts } = phone({ shown: { ...withAsks([INSTALL]), reached: false } });
    swipe(order(), -150);
    swipe(order(), 150);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(acts).not.toHaveBeenCalled();
  });

  it("says when the computer did not keep a mark, until it is dismissed", async () => {
    const refused = vi.fn<Home["act"]>(() =>
      Promise.resolve<Acted>({
        class: "nothing_done",
        outcome: { refused: { why: "the record could not be written" } },
      }),
    );
    const { user } = phone({ home: { act: refused } });
    swipe(order(), -150);
    await screen.findByText(/the record could not be written/);
    await user.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() => expect(screen.queryByText(/could not be written/)).toBeNull());
  });

  const DONE: Acted = { class: "done", outcome: { done: {} } };
  const refusedFor = (why: string): Acted => ({
    class: "nothing_done",
    outcome: { refused: { why } },
  });
  /** `INSTALL`'s snooze, as the home sends it, until `until`. */
  const snoozedUntil = (until: number) => ({
    snoozed: [{ project: INSTALL.project, ask: INSTALL.ask, until }],
  });
  const release = () => row(/^Opening hours › Release: /);

  it("ends a refusal that ends in a full stop with that one alone", async () => {
    phone({ home: { act: () => Promise.resolve(refusedFor("the disk is full.")) } });
    swipe(order(), -150);
    await screen.findByText(/the disk is full\.$/);
  });

  it("says a mark was not sent once the computer can't be reached, and nothing of a Deny", async () => {
    const answer = later<Acted>();
    const { show } = phone({ home: { act: () => answer.promise } });
    swipe(order(), -150);
    show({ ...withAsks([INSTALL]), reached: false });
    answer.settle(refusedFor("your computer can't be reached, and only a Deny is sent later"));
    await screen.findByText(/so this mark wasn't sent\. Try again when it's back\.$/);
    expect(screen.queryByText(/Deny/)).toBeNull();
    show(withAsks([INSTALL]));
    expect(screen.getByText(/so this mark wasn't sent/)).toBeInTheDocument();
  });

  it("says a mark is late while the computer is lost before it answers", async () => {
    const answer = later<Acted>();
    const { show, user } = phone({ home: { act: () => answer.promise } });
    const lost = { ...withAsks([INSTALL]), reached: false };
    swipe(order(), -150);
    expect(screen.queryByText(/This mark is late/)).toBeNull();
    show(lost);
    expect(screen.getByText(/This mark is late.*within five minutes/)).toBeInTheDocument();
    show(withAsks([INSTALL]));
    expect(screen.queryByText(/This mark is late/)).toBeNull();
    show(lost);
    await user.click(screen.getByRole("button", { name: /Dismiss/ }));
    await waitFor(() => expect(screen.queryByText(/This mark is late/)).toBeNull());
  });

  it("sends one mark of an ask until the computer shows it", async () => {
    const answer = later<Acted>();
    const acts = vi.fn<Home["act"]>(() => answer.promise);
    const { show } = phone({ home: { act: acts } });
    swipe(order(), -150);
    swipe(order(), -150);
    expect(acts).toHaveBeenCalledTimes(1);
    // The computer answers before its snapshot has the mark.
    await act(async () => {
      answer.settle(DONE);
      await answer.promise;
    });
    swipe(order(), -150);
    expect(acts).toHaveBeenCalledTimes(1);
    show(marked({ seen: [{ project: INSTALL.project, ask: INSTALL.ask }] }));
    swipe(order(), 150);
    await screen.findByRole("dialog", { name: "Snooze Order page?" });
  });

  it("can mark an ask again once the computer did not keep its mark", async () => {
    const acts = vi.fn<Home["act"]>(() => Promise.resolve(refusedFor("the disk is full")));
    phone({ home: { act: acts } });
    swipe(order(), -150);
    await screen.findByText(/the disk is full/);
    swipe(order(), -150);
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(2));
  });

  it.each([
    ["kept", DONE],
    ["refused", refusedFor("the older one")],
  ])("keeps what a newer mark came to when an older one is %s after it", async (_what, older) => {
    const first = later<Acted>();
    const second = later<Acted>();
    phone({
      shown: withAsks([INSTALL, PUSH]),
      home: {
        act: (doing) =>
          "mark" in doing && doing.mark.item === INSTALL.ask ? first.promise : second.promise,
      },
    });
    swipe(order(), -150);
    swipe(release(), -150);
    second.settle(refusedFor("the newer one"));
    await screen.findByText(/the newer one/);
    await act(async () => {
      first.settle(older);
      await first.promise;
    });
    expect(screen.getByText(/the newer one/)).toBeInTheDocument();
    expect(screen.queryByText(/the older one/)).toBeNull();
  });

  it.each<[string, Acted["outcome"], RegExp]>([
    ["changed", { changed: {} }, /^This ask changed before your mark arrived\. Read it again\.$/],
    ["gone", { gone: {} }, /^The chat no longer asks this, so there was nothing to mark\.$/],
    ["too late", { too_old: {} }, /^This mark didn't arrive in time.* Check the list/],
  ])("says why a mark was not made: %s", async (_what, outcome, said) => {
    phone({ home: { act: () => Promise.resolve({ class: "nothing_done", outcome }) } });
    swipe(order(), -150);
    await screen.findByText(said);
  });

  it("says it can't tell when the computer did not answer a mark, and lets it be made again", async () => {
    const acts = vi.fn<Home["act"]>(() => Promise.reject(new Error("no answer")));
    phone({ home: { act: acts } });
    swipe(order(), -150);
    await screen.findByText(/can't tell whether your computer kept this mark/);
    swipe(order(), -150);
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(2));
  });

  it("offers to snooze a snoozed ask for another time, in its menu", async () => {
    const { act: acts, user } = phone({ shown: marked(snoozedUntil(NOW + 7_200)) });
    const menu = await openMenu(user, order());
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((one) => one.textContent)).toEqual(["Snooze…"]);
    await user.click(items[0]);
    await screen.findByRole("dialog", { name: "Snooze Order page?" });
    await user.click(button("For 1 hour"));
    await waitFor(() => expect(acts).toHaveBeenCalledTimes(1));
  });

  it.each([
    ["in the afternoon", 14, 21],
    ["at half past midnight", 0, 20],
  ])("snoozes until 09:00 after the night to come, asked %s", async (_when, hour, day) => {
    pinClock(new Date(2026, 11, 20, hour, 30).getTime(), false);
    try {
      const { act: acts, user } = phone();
      swipe(order(), 150);
      await screen.findByRole("dialog", { name: "Snooze Order page?" });
      await user.click(button("Until tomorrow"));
      const until = new Date(2026, 11, day, 9, 0).getTime() / 1000;
      await waitFor(() =>
        expect(acts).toHaveBeenCalledWith({ mark: { ...named, mark: { snoozed: { until } } } }),
      );
    } finally {
      pinClock(undefined, false);
    }
  });

  it("lists an ask as waiting again once its snooze runs out, with nothing new sent", () => {
    vi.useFakeTimers();
    try {
      phone({ shown: marked(snoozedUntil(NOW + 60)) });
      act(() => {
        vi.advanceTimersByTime(58_000);
      });
      expect(screen.getByRole("grid", { name: "Snoozed" })).toBeInTheDocument();
      act(() => {
        vi.advanceTimersByTime(3_000);
      });
      expect(screen.queryByRole("grid", { name: "Snoozed" })).toBeNull();
      const waiting = screen.getByRole("grid", { name: "Waiting for you" });
      expect(within(waiting).getAllByRole("row")).toHaveLength(1);
      expect(tab("Inbox")).toHaveAccessibleDescription("1 ask waits for you");
    } finally {
      vi.useRealTimers();
    }
  });

  it("says nothing else waits where only snoozed asks are listed", () => {
    const unfinished = (shown: Shown): Shown => ({
      ...shown,
      snapshot: { ...shown.snapshot, finished: [] },
    });
    const { show } = phone({ shown: unfinished(marked(snoozedUntil(NOW + 7_200))) });
    expect(screen.getByText("Nothing else waits for you")).toBeInTheDocument();
    show(unfinished(withAsks([])));
    expect(screen.getByText("Nothing waits for you")).toBeInTheDocument();
  });

  /** Snoozes the ask at `order` from its menu, and waits for the keyboard to be back on it. */
  const snoozeFromItsMenu = async (user: ReturnType<typeof userEvent.setup>) => {
    const menu = await openMenu(user, order());
    await user.click(within(menu).getByRole("menuitem", { name: "Snooze…" }));
    await screen.findByRole("dialog", { name: "Snooze Order page?" });
    await user.click(button("For 1 hour"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(order()).toHaveFocus());
  };

  it("puts the keyboard on the next ask once a snoozed one has left its list", async () => {
    const both = withAsks([INSTALL, PUSH]);
    const { user, show } = phone({ shown: both });
    await snoozeFromItsMenu(user);
    show({ ...both, snapshot: { ...both.snapshot, marks: snoozedUntil(NOW + 3_600) } });
    await waitFor(() => expect(release()).toHaveFocus());
  });

  it("puts the keyboard on the Inbox's title once the only ask that waited is snoozed", async () => {
    const { user, show } = phone();
    await snoozeFromItsMenu(user);
    show(marked(snoozedUntil(NOW + 3_600)));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Inbox" })).toHaveFocus(),
    );
  });
});

describe("an ask's answers", () => {
  it("sends an Allow only once the phone is unlocked, with its proof and the ask's digest", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    expect(screen.getByText("Use Face ID to answer: Allow once.")).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    await screen.findByText("Answered: Allow once.");
    const { project, chat, ask, digest } = INSTALL;
    expect(acts).toHaveBeenCalledExactlyOnceWith(
      { answer: { project, chat, ask, digest, answer: "allow" } },
      "signed",
    );
  });

  it("sends a Deny with no unlock", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ unlock });
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText("Answered: Deny.");
    expect(unlock).not.toHaveBeenCalled();
    expect(acts).toHaveBeenCalledTimes(1);
  });

  it("does nothing on an Allow drawn just now, and says so", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ unlock, settleMs: 60_000 });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    expect(screen.getByText(DRAWN_JUST_NOW)).toBeInTheDocument();
    expect(unlock).not.toHaveBeenCalled();
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends no Deny pressed just after the card was drawn, so a second tap on the row sends nothing", async () => {
    const { act: acts, user } = phone({ settleMs: 60_000 });
    await openTheAsk(user);
    await user.click(button("Deny"));
    expect(screen.getByText(DRAWN_JUST_NOW)).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends nothing when the unlock answers after Cancel", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await user.click(button("Cancel"));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("sends nothing when the unlock answers after the card was left", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await user.click(button("Back to Inbox"));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
  });

  it("sends nothing when the ask changed under the unlock, and asks for it to be read again", async () => {
    const unlocked = later<Unlocked>();
    const { act: acts, user, show } = phone({ unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    show(withAsks([{ ...INSTALL, digest: "a2", says: "rm -rf shop" }]));
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(
      screen.getByText("This changed while you had it open. Read it again."),
    ).toBeInTheDocument();
    expect(screen.getByText("rm -rf shop", { selector: ".phone-says" })).toBeInTheDocument();
  });

  it("sends nothing when the computer was lost and came back under the unlock", async () => {
    const unlocked = later<Unlocked>();
    const shown = withAsks([INSTALL]);
    const { act: acts, user, show } = phone({ shown, unlock: () => unlocked.promise });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    show({ ...shown, reached: false });
    expect(screen.queryByRole("button", { name: "Cancel" })).toBeNull();
    show(shown);
    await act(async () => unlocked.settle({ is: "unlocked", proof: "signed" }));
    expect(acts).not.toHaveBeenCalled();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("offers Try again when the phone was not unlocked", async () => {
    const answers: Unlocked[] = [{ is: "declined" }, { is: "unlocked", proof: "signed" }];
    const { act: acts, user } = phone({
      unlock: () => Promise.resolve(answers.shift() ?? { is: "declined" }),
    });
    await openTheAsk(user);
    await user.click(button("Allow once"));
    await screen.findByText("Face ID didn't go through, so nothing was sent.");
    expect(acts).not.toHaveBeenCalled();
    await user.click(button("Try again"));
    await screen.findByText("Answered: Allow once.");
  });

  it("offers no Allow for an ask not shown whole, and says to open it on the computer", async () => {
    const { user } = phone({ shown: withAsks([NOT_WHOLE]) });
    await user.click(row(/^Price import:/));
    await screen.findByText(/Open it on your computer to read it whole/);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(button("Deny")).toBeInTheDocument();
  });

  it("offers only a Deny while the computer is not reached, and hands it on to be sent later", async () => {
    const { act: acts, user } = phone({ shown: { ...withAsks([INSTALL]), reached: false } });
    await openTheAsk(user);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.getByText(/To allow this, wait until it can be reached/)).toBeInTheDocument();
    await user.click(button("Deny"));
    const answer = { project: INSTALL.project, chat: 4, ask: INSTALL.ask, digest: "a1" };
    expect(acts).toHaveBeenCalledWith({ answer: { ...answer, answer: "deny" } }, undefined);
  });

  it("offers no answer while the computer is not reached where every answer allows", async () => {
    const allowOnly = { ...INSTALL, choices: [{ id: "allow", label: "Allow", allows: true }] };
    const { user } = phone({ shown: { ...withAsks([allowOnly]), reached: false } });
    await openTheAsk(user);
    expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(screen.getByText(/so this can't be answered now/)).toBeInTheDocument();
  });

  it("says an answer kept for the ask in place of its answers, then what it came to", async () => {
    const kept: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
    };
    const offline = { ...withAsks([INSTALL]), reached: false };
    const { act: acts, user, show } = phone({ shown: { ...offline, answers: [kept] } });
    await openTheAsk(user);
    const answering = () => within(screen.getByRole("group", { name: "Your answer" }));
    expect(answering().getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
    const elsewhere: Acted = {
      class: "nothing_done",
      outcome: { answered_elsewhere: { by: "local-ui" } },
    };
    show({ ...withAsks([INSTALL]), answers: [{ ...kept, acted: elsewhere }] });
    expect(
      answering().getByText("This was already answered on your computer. Your answer did nothing."),
    ).toBeInTheDocument();
    expect(acts).not.toHaveBeenCalled();
  });

  it("offers answers again to an ask that changed after an answer was kept for it", async () => {
    const kept: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a0",
      label: "Deny",
      says: "Run this command in the shop folder",
    };
    const { user } = phone({ shown: { ...withAsks([INSTALL]), answers: [kept] } });
    await openTheAsk(user);
    expect(button("Deny")).toBeInTheDocument();
  });

  it("offers the answers again beside an answer kept for the ask that came to nothing", async () => {
    const tooOld: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
      acted: { class: "nothing_done", outcome: { too_old: {} } },
    };
    const { user } = phone({ shown: { ...withAsks([INSTALL]), answers: [tooOld] } });
    await openTheAsk(user);
    const answering = within(screen.getByRole("group", { name: "Your answer" }));
    expect(
      answering.getByText(
        "Your computer couldn't be reached within 24 hours, so your answer, Deny, did nothing.",
      ),
    ).toBeInTheDocument();
    expect(button("Deny")).toBeInTheDocument();
    expect(button("Allow once")).toBeInTheDocument();
  });

  it("holds the answers back while a later answer kept for the ask waits", async () => {
    const refused: KeptAnswer = {
      action: "01JKEPT",
      project: INSTALL.project,
      chat: 4,
      ask: INSTALL.ask,
      digest: "a1",
      label: "Deny",
      says: "Run this command in the shop folder",
      acted: { class: "nothing_done", outcome: { refused: { why: "not now" } } },
    };
    const waiting: KeptAnswer = { ...refused, action: "01JLATER", acted: undefined };
    const offline = { ...withAsks([INSTALL]), reached: false, answers: [refused, waiting] };
    const { user } = phone({ shown: offline });
    await openTheAsk(user);
    const answering = within(screen.getByRole("group", { name: "Your answer" }));
    expect(answering.getByText(/Your answer, Deny, will be sent when/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Deny" })).toBeNull();
  });

  it("never says an answer was sent when the home did not answer", async () => {
    const { user } = phone({ home: { act: () => Promise.reject(new Error("lost")) } });
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText(NOT_KNOWN);
  });

  it("keeps what came of an answer once the home lets the ask go", async () => {
    const { user, show } = phone();
    await openTheAsk(user);
    await user.click(button("Deny"));
    await screen.findByText("Answered: Deny.");
    show(withAsks([]));
    expect(screen.getByText("Answered: Deny.")).toBeInTheDocument();
  });

  it("draws a character nobody would see as its mark", async () => {
    const hidden: Ask = { ...INSTALL, says: "npm install \u202eevil" };
    const { user } = phone({ shown: withAsks([hidden]) });
    await user.click(row(/^Order page:/));
    await screen.findByText("npm install ⟦U+202E⟧evil", { selector: ".phone-says" });
  });
});

describe("what a chat made", () => {
  const openFooter = async (user: ReturnType<typeof userEvent.setup>) => {
    await openChat(user, /^Footer links/);
    await screen.findByRole("list", { name: "Messages" });
  };

  it("goes from a chat to a changed file and back, a screen at a time", async () => {
    const { user } = phone({ shown: SHOWN });
    await openFooter(user);
    await openAFile(user);
    await screen.findByText("This file isn't text, so its change can't be shown");
    await user.click(button("Back to Footer links"));
    // The chat is as it was left: on its changes.
    expect(screen.getByRole("tab", { name: "Changes" })).toHaveAttribute("aria-selected", "true");
    await user.click(button("Back to Chats"));
    await waitFor(() => expect(row(/^Footer links, Ended\. website$/)).toHaveFocus());
  });

  it.each([
    ["conversation", "The conversation can't be shown on a phone"],
    ["changes", "The list of changes can't be shown on a phone"],
  ] as const)("says to open a %s it could not mask on the computer", async (what, said) => {
    const { user } = phone({
      shown: SHOWN,
      home: { [what]: () => Promise.resolve({ masked: false }) },
    });
    await openChat(user, /^Footer links/);
    if (what === "changes") await showTab(user, "Changes");
    await screen.findByText(said);
    expect(screen.getByText(/Open the chat on your computer to read it/)).toBeInTheDocument();
    expect(screen.queryByText(/may hold a secret/)).toBeNull();
  });

  /** A home whose screen says what the test says, and how many of its watches are open. */
  const followed = () => {
    const open: ((said: ScreenSaid) => void)[] = [];
    const watch = vi.fn<Home["screen"]>((_chat, told) => {
      open.push(told);
      return () => void open.splice(open.indexOf(told), 1);
    });
    const says = (said: ScreenSaid) => act(() => open.forEach((told) => told(said)));
    return { watch, says, open };
  };
  const shows = (row: string): ScreenSaid => ({ is: "shown", rows: [row], columns: 40 });
  /** The lines a screen reader has of what is drawn: xterm draws the same words in its own time. */
  const lines = () => screen.queryAllByRole("listitem").map((one) => one.textContent);
  const reads = (line: string) => waitFor(() => expect(lines()).toContain(line));
  const openScreen = async (home: Partial<Home>) => {
    const drawn = phone({ shown: SHOWN, home });
    await openChat(drawn.user, /^Footer links/);
    await showTab(drawn.user, "Screen");
    return drawn;
  };

  it("follows a chat's screen, each in place of the one before, and none once it is withheld", async () => {
    const { watch, says } = followed();
    await openScreen({ screen: watch });
    await screen.findByText("Reading the screen");
    says(shows("first ***"));
    await reads("first ***");
    says(shows("second"));
    await reads("second");
    expect(lines()).not.toContain("first ***");

    says({ is: "withheld" });

    await screen.findByText("This screen can't be shown here");
    expect(screen.getByText("Open it on your computer.")).toBeInTheDocument();
    expect(lines()).not.toContain("second");
    says(shows("third"));
    await reads("third");
    expect(watch).toHaveBeenCalledTimes(1);
  });

  it("asks for a screen again when Try again is pressed on one that isn't shown", async () => {
    const { watch, says } = followed();
    const { user } = await openScreen({ screen: watch });
    says({ is: "withheld" });
    await screen.findByText("This screen can't be shown here");
    expect(watch).toHaveBeenCalledTimes(1);

    await user.click(button("Try again"));

    await screen.findByText("Reading the screen");
    expect(watch).toHaveBeenCalledTimes(2);
    says(shows("first"));
    await reads("first");
  });

  it("says how a chat from before is shown, offers no Try again, and draws its screen once it comes", async () => {
    const { watch, says } = followed();
    await openScreen({ screen: watch });

    says({ is: "withheld", fromBefore: true });

    await screen.findByText("This screen can't be shown here");
    expect(
      screen.getByText(/^purlis may not know every secret this chat has shown/),
    ).toHaveTextContent(
      "Settings › You › This machine › Phones › Older chats on your computer and press Show on phones",
    );
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    says(shows("first"));
    await reads("first");
    expect(watch).toHaveBeenCalledTimes(1);
  });

  /** A home whose chat is kept from phones, as the app sends it (`follow` in `phonescreens.rs`): each watch is
   *  told at once what the screen is now, and of each change. One told that the chat is refused ends there. */
  const kept = (was: ScreenSaid) => {
    let now = was;
    const open = new Set<(said: ScreenSaid) => void>();
    const tell = (told: (said: ScreenSaid) => void) => {
      if (now.is === "withheld" && !now.waits && !now.fromBefore) open.delete(told);
      told(now);
    };
    const watch = vi.fn<Home["screen"]>((_chat, told) => {
      open.add(told);
      tell(told);
      return () => void open.delete(told);
    });
    const becomes = (said: ScreenSaid) =>
      act(() => {
        now = said;
        [...open].forEach(tell);
      });
    return { watch, becomes };
  };

  it("says that a screen can't be shown yet, and draws it once it comes", async () => {
    const { watch, becomes } = kept({ is: "withheld", waits: true });
    await openScreen({ screen: watch });

    await screen.findByText("The screen can't be shown yet");
    expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
    becomes(shows("first"));
    await reads("first");
    expect(watch).toHaveBeenCalledTimes(1);
  });

  it("says that a screen that waited is on the computer once it is refused, and asks again when pressed", async () => {
    const { watch, becomes } = kept({ is: "withheld", waits: true });
    const { user } = await openScreen({ screen: watch });
    await screen.findByText("The screen can't be shown yet");

    becomes({ is: "withheld" });

    await screen.findByText("This screen can't be shown here");
    becomes(shows("first"));
    expect(screen.getByText("This screen can't be shown here")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await reads("first");
    expect(watch).toHaveBeenCalledTimes(2);
  });

  it("says that changes can't be shown yet, and reads them again when asked", async () => {
    let read: Awaited<ReturnType<Home["changes"]>> = { masked: false, waits: true };
    const { user } = phone({ shown: SHOWN, home: { changes: () => Promise.resolve(read) } });
    await openChat(user, /^Footer links/);
    await showTab(user, "Changes");
    await screen.findByText("The list of changes can't be shown yet");

    read = { masked: true, shown: { base: "main", files: [] } };
    await user.click(screen.getByRole("button", { name: "Try again" }));

    await screen.findByText("Nothing changed compared with main");
  });

  it("says how the changes of a chat from before are shown, and reads them again when asked", async () => {
    let read: Awaited<ReturnType<Home["changes"]>> = { masked: false, fromBefore: true };
    const { user } = phone({ shown: SHOWN, home: { changes: () => Promise.resolve(read) } });
    await openChat(user, /^Footer links/);
    await showTab(user, "Changes");
    await screen.findByText("The list of changes can't be shown here");
    expect(screen.getByText(/press Show on phones/)).toBeInTheDocument();

    // The person pressed it meanwhile, at the computer.
    read = { masked: true, shown: { base: "main", files: [] } };
    await user.click(screen.getByRole("button", { name: "Try again" }));

    await screen.findByText("Nothing changed compared with main");
  });

  it("stops following a chat's screen when another part of the chat is shown, or its page is left", async () => {
    const { watch, says, open } = followed();
    const { user } = await openScreen({ screen: watch });
    says(shows("first"));
    await reads("first");
    expect(open.length).toBe(1);

    await showTab(user, "Changes");
    await waitFor(() => expect(open.length).toBe(0));
    await showTab(user, "Screen");
    await waitFor(() => expect(open.length).toBe(1));
    await user.click(tab("Inbox"));

    await waitFor(() => expect(open.length).toBe(0));
    expect(lines()).not.toContain("first");
  });

  it("never follows a screen again by itself once it ended", async () => {
    const { watch, says } = followed();
    const { user } = await openScreen({ screen: watch });
    says(shows("first"));
    await reads("first");

    says({ is: "ended" });

    await screen.findByText("This phone no longer follows the screen");
    expect(lines()).not.toContain("first");
    expect(watch).toHaveBeenCalledTimes(1);
    await user.click(button("Follow it again"));
    await screen.findByText("Reading the screen");
    expect(watch).toHaveBeenCalledTimes(2);
  });

  it.each([
    [{ is: "too_large" }, "This screen is too large to show on a phone"],
    [{ is: "gone" }, "This chat has ended or started again"],
  ] as const)("says why a screen is not shown: %o", async (why, said) => {
    const { watch, says } = followed();
    await openScreen({ screen: watch });
    says(why);
    await screen.findByText(said);
  });

  it("reads the lines above a screen a page at a time, and none it may not show", async () => {
    const { watch, says } = followed();
    const history = vi
      .fn<Home["history"]>()
      .mockResolvedValueOnce({ masked: true, shown: { rows: ["newer"], earlier: 1 } })
      .mockResolvedValueOnce({ masked: false })
      .mockResolvedValueOnce({ masked: false, waits: true })
      .mockResolvedValueOnce({ masked: true, shown: { rows: ["older"] } });
    const { user } = await openScreen({ screen: watch, history });
    says(shows("now"));
    await user.click(await screen.findByRole("button", { name: "Show earlier lines" }));
    await reads("newer");
    await user.click(button("Show earlier lines"));
    await screen.findByText("Those lines can't be shown here. Open them on your computer.");
    await user.click(button("Show earlier lines"));
    await screen.findByText(
      "Those lines can't be shown yet. They may be shown in a moment. Try again.",
    );
    await user.click(button("Show earlier lines"));
    await reads("older");
    expect(lines()).toContain("newer");
    expect(history.mock.calls.map(([, before]) => before)).toEqual([undefined, 1, 1, 1]);
    expect(button("Show earlier lines")).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByText("Your phone can show no earlier lines.")).toBeInTheDocument();
  });

  it("clears the earlier lines once its computer learns a value, and draws none asked for before", async () => {
    const { watch, says } = followed();
    const late = later<{ masked: true; shown: { rows: string[] } }>();
    const history = vi
      .fn<Home["history"]>()
      .mockResolvedValueOnce({ masked: true, shown: { rows: ["token abc"], earlier: 1 } })
      .mockReturnValueOnce(late.promise)
      .mockResolvedValueOnce({ masked: true, shown: { rows: ["token ***"] } });
    const { user } = await openScreen({ screen: watch, history });
    says(shows("now"));
    await user.click(await screen.findByRole("button", { name: "Show earlier lines" }));
    await reads("token abc");
    await user.click(button("Show earlier lines"));
    expect(history).toHaveBeenCalledTimes(2);

    // The screen itself has not moved.
    says({ is: "shown", rows: ["now"], columns: 40, learned: 1 });

    await waitFor(() => expect(lines()).not.toContain("token abc"));
    expect(lines()).toContain("now");
    const cleared = "purlis has a new secret to mask, so the earlier lines were cleared.";
    expect(screen.getByText(cleared)).toBeInTheDocument();
    await act(async () => late.settle({ masked: true, shown: { rows: ["token abd"] } }));
    expect(lines()).not.toContain("token abd");
    expect(lines()).not.toContain("token abc");

    // They are read again from the newest, as the person asks.
    await user.click(button("Show earlier lines"));
    await reads("token ***");
    expect(history.mock.calls.map(([, before]) => before)).toEqual([undefined, 1, undefined]);
    expect(screen.queryByText(cleared)).toBeNull();
  });

  it("draws a screen's rows as text alone, and has nowhere to type into it", async () => {
    const { watch, says } = followed();
    const { user } = await openScreen({ screen: watch });
    says(shows("a\u001b[2Jb"));
    await reads("a [2Jb");
    // The screen takes no typing, and what a phone's home can be asked has no word for any.
    const region = screen.getByRole("region", { name: "The screen of Footer links" });
    region.focus();
    await user.keyboard("ls{Enter}");
    expect(region).not.toHaveTextContent("ls");
    expect(within(region).queryByRole("textbox")).toBeNull();
    expect(Object.keys(sampleHome()).sort()).toEqual([
      "act",
      "changes",
      "conversation",
      "history",
      "report",
      "screen",
    ]);
  });

  it("offers to read again what the home did not send", async () => {
    let isLost = true;
    const conversation: Home["conversation"] = () =>
      isLost
        ? Promise.reject(new Error("lost"))
        : Promise.resolve({ masked: true, shown: { entries: [], from_start: true } });
    const { user } = phone({ shown: SHOWN, home: { conversation } });
    await openChat(user, /^Order page/);
    await screen.findByText("The conversation couldn't be read");
    isLost = false;
    await user.click(button("Try again"));
    await screen.findByText("Nothing to show yet");
  });
});

describe("a running chat", () => {
  /** The home, with Order page in its run and the turn the phone last read. */
  const running = (reached = true): Shown => ({
    ...SHOWN,
    reached,
    snapshot: {
      ...SHOWN.snapshot,
      chats: SHOWN.snapshot.chats.map((one) =>
        one.chat === ORDER_PAGE ? { ...one, run: "r4", turn: "t9" } : one,
      ),
    },
  });
  const openOrderPage = async (user: ReturnType<typeof userEvent.setup>) => {
    await openChat(user, /^Order page/);
    await screen.findByRole("textbox", { name: "Message" });
  };

  it("sends a message only once the phone is unlocked, naming its run and the last turn read", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ shown: running(), unlock });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText(/^Sent\./);
    const doing = {
      send: { chat: ORDER_PAGE, run: "r4", last_turn: "t9", words: "Add the tests too" },
    };
    expect(unlock).toHaveBeenCalledWith(doing);
    expect(acts).toHaveBeenCalledWith(doing, "sample");
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("");
  });

  it("sends no message when the phone was not unlocked, and keeps the words", async () => {
    const { act: acts, user } = phone({
      shown: running(),
      unlock: () => Promise.resolve<Unlocked>({ is: "declined" }),
    });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText("Face ID didn't go through, so nothing was sent.");
    expect(acts).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("Add the tests too");
  });

  it("says a chat that moved on got nothing", async () => {
    const changed = () =>
      Promise.resolve<Acted>({ class: "nothing_done", outcome: { changed: {} } });
    const { user } = phone({ shown: running(), home: { act: changed } });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText(/moved on since you read it, so nothing was sent/);
  });

  it("says why the computer sent nothing in its words alone, and keeps yours", async () => {
    const why = "this chat is at work, so nothing was sent. Send it once the chat waits for you";
    const refused = () =>
      Promise.resolve<Acted>({ class: "nothing_done", outcome: { refused: { why } } });
    const { user } = phone({ shown: running(), home: { act: refused } });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    await user.click(button("Send"));
    await screen.findByText(`Your computer didn't send it: ${why}.`);
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("Add the tests too");
  });

  it("stops the chat in the run it showed, once asked twice, with no unlock", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ shown: running(), unlock });
    await openOrderPage(user);
    await user.click(button("Stop…"));
    expect(acts).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Stop chat" }));
    await screen.findByText(/^Stopped\./);
    expect(acts).toHaveBeenCalledWith({ stop: { chat: ORDER_PAGE, run: "r4" } });
    expect(unlock).not.toHaveBeenCalled();
  });

  it("shows Send at work once it is pressed, and keeps Stop… off (#10789)", async () => {
    const never = () => new Promise<Acted>(() => undefined);
    const { user } = phone({ shown: running(), home: { act: never } });
    await openOrderPage(user);
    await user.type(screen.getByRole("textbox", { name: "Message" }), "Add the tests too");
    const send = button("Send");
    const stop = button("Stop…");
    await user.click(send);
    await waitFor(() => expect(send.querySelector(".spinning")).not.toBeNull());
    expect(send).toHaveFocus();
    expect(stop).toHaveAttribute("aria-disabled", "true");
    expect(stop).not.toHaveAttribute("aria-busy");
  });

  it("shows Stop… at work once the stop is agreed to, and not Send (#10789)", async () => {
    const never = () => new Promise<Acted>(() => undefined);
    const { user } = phone({ shown: running(), home: { act: never } });
    await openOrderPage(user);
    const stop = button("Stop…");
    const send = button("Send");
    await user.click(stop);
    await user.click(await screen.findByRole("button", { name: "Stop chat" }));
    await waitFor(() => expect(stop.querySelector(".spinning")).not.toBeNull());
    expect(send).toHaveAttribute("aria-disabled", "true");
    expect(send).not.toHaveAttribute("aria-busy");
  });

  it("offers neither while the computer is not reached", async () => {
    const { user } = phone({ shown: running(false) });
    await openChat(user, /^Order page/);
    await screen.findByText(/You can send a message when your computer is back in reach/);
    expect(screen.queryByRole("button", { name: "Stop…" })).toBeNull();
  });
});

describe("a new chat", () => {
  /** What the home sends once the chat the act `action` started is listed. */
  const withStarted = (action: string, shown: Shown = STARTS): Shown => ({
    ...shown,
    snapshot: {
      ...shown.snapshot,
      chats: [
        ...shown.snapshot.chats,
        { chat: "new-1", project: "p-shop", number: 40, state: "running", name: "Chat 40", action },
      ],
    },
  });
  const compose = async (user: ReturnType<typeof userEvent.setup>, words = "Fix the footer") => {
    await user.click(tab("Chats"));
    await user.click(button("New chat"));
    await screen.findByRole("heading", { level: 2, name: "New chat" });
    if (words !== "") await user.type(screen.getByRole("textbox", { name: "Message" }), words);
  };
  /** The New chat screen: with room, the Chats list and its own filter stand beside it. */
  const onPage = () => within(screen.getByRole("region", { name: "New chat" }));
  const [first, second] = STARTS.snapshot.projects ?? [];

  it("is offered only where the computer says a project takes a start", async () => {
    const { user, show } = phone({ shown: GROUPED });
    await user.click(tab("Chats"));
    expect(screen.queryByRole("button", { name: "New chat" })).toBeNull();
    show(STARTS);
    expect(button("New chat")).toBeInTheDocument();
  });

  it("starts only once the phone is unlocked, in the project picked, with the first message", async () => {
    const unlock = vi.fn(sampleUnlock);
    const { act: acts, user } = phone({ shown: STARTS, unlock });
    await compose(user);
    await user.click(onPage().getByRole("button", { name: /Project/ }));
    await user.click(await screen.findByRole("option", { name: second?.name }));
    await user.click(button("Start chat"));
    await screen.findByText(/^Started\./);
    const doing = { start_chat: { project: second?.project, words: "Fix the footer" } };
    expect(unlock).toHaveBeenCalledWith(doing);
    expect(acts).toHaveBeenCalledWith(doing, "sample");
    expect(acts).toHaveBeenCalledTimes(1);
  });

  it("offers no choice of project where only one takes a start", async () => {
    const only: Shown = {
      ...STARTS,
      snapshot: {
        ...STARTS.snapshot,
        projects: (STARTS.snapshot.projects ?? []).map((one) =>
          one === first ? one : { project: one.project, name: one.name },
        ),
      },
    };
    const { act: acts, user } = phone({ shown: only });
    await compose(user);
    expect(onPage().queryByRole("button", { name: /Project/ })).toBeNull();
    await user.click(button("Start chat"));
    await waitFor(() =>
      expect(acts).toHaveBeenCalledWith(
        { start_chat: { project: first?.project, words: "Fix the footer" } },
        "sample",
      ),
    );
  });

  it("opens the chat its act started once the computer lists it, and Back goes to Chats", async () => {
    const { user, show } = phone({ shown: STARTS });
    await compose(user);
    await user.click(button("Start chat"));
    await screen.findByText(/^Started\./);
    show(withStarted("another act"));
    expect(screen.getByRole("heading", { level: 2, name: "New chat" })).toBeInTheDocument();
    show(withStarted("sample"));
    await screen.findByRole("heading", { level: 2, name: "Chat 40" });
    await user.click(button("Back to Chats"));
    expect(screen.queryByRole("heading", { level: 2, name: "New chat" })).toBeNull();
  });

  it("sends the person to Chats when the computer lists no chat it said it started", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const { user } = phone({ shown: STARTS });
      await compose(user);
      await user.click(button("Start chat"));
      await screen.findByText(/^Started\./);
      expect(screen.queryByRole("button", { name: "Go to Chats" })).toBeNull();
      await act(() => vi.advanceTimersByTimeAsync(LISTED_WITHIN));
      expect(screen.getByText(/hasn't listed it yet/)).toBeInTheDocument();
      await user.click(button("Go to Chats"));
      expect(screen.queryByRole("heading", { level: 2, name: "New chat" })).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("opens the chat though its answer never came", async () => {
    const { user, show } = phone({
      shown: STARTS,
      home: { act: () => Promise.reject(new Error("no answer")) },
    });
    await compose(user);
    await user.click(button("Start chat"));
    await screen.findByText(/can't tell whether the chat started/);
    show(withStarted("sample"));
    await screen.findByRole("heading", { level: 2, name: "Chat 40" });
  });

  it("starts nothing when the phone was not unlocked, and keeps the words", async () => {
    const { act: acts, user } = phone({
      shown: STARTS,
      unlock: () => Promise.resolve<Unlocked>({ is: "declined" }),
    });
    await compose(user);
    await user.click(button("Start chat"));
    await screen.findByText("Face ID didn't go through, so nothing was started.");
    expect(acts).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("Fix the footer");
  });

  it("says why the computer did not start it, and keeps the words", async () => {
    const why = "the profile isn't approved. Approve it there";
    const { user } = phone({
      shown: STARTS,
      home: {
        act: () => Promise.resolve<Acted>({ class: "nothing_done", outcome: { refused: { why } } }),
      },
    });
    await compose(user);
    await user.click(button("Start chat"));
    await screen.findByText(
      "Your computer didn't start it. The profile isn't approved. Approve it there.",
    );
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("Fix the footer");
  });

  it("starts nothing with no message, or while the computer is not reached", async () => {
    const { user, show } = phone({ shown: STARTS });
    await compose(user, "");
    expect(button("Start chat")).toHaveAttribute("aria-disabled", "true");
    show({ ...STARTS, reached: false });
    expect(screen.queryByRole("button", { name: "Start chat" })).toBeNull();
    expect(
      screen.getByText("You can start a chat when your computer is back in reach."),
    ).toBeInTheDocument();
  });
});
