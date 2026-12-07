// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { widenAsks } from "./test-inbox";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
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
import { aTabForEachChat } from "./laidOut.testkit";
import { forgetThisLaunch } from "./regions";
import { sequenceIn } from "./tabSequence";
import { closeFromTheRail, showTheExplorer, stripNamed, workspaceChips } from "./test-strips";
import { roleOf, wordsOf } from "./a11y.testkit";
import { UNDO_MS } from "./undo";

/**
 * **Where Tab goes in the window outside its dialogs** (charter-app#189).
 *
 * #186 made every modal reachable; this is the rest of the window, where the question is not
 * one attribute but an order. The WAI-ARIA answer, which is what this file holds the window to:
 *
 * - **each strip and each list is ONE Tab stop** — a roving `tabindex`: the selected tab says
 *   `0`, every other says `-1`, and the arrows move inside it (Authoring Practices, "Tabs" and
 *   "Listbox"/"Tree View" keyboard interaction);
 * - **every other control says `tabIndex={0}`**, because WebKit leaves a `<button>` whose
 *   `tabindex` is not written down out of the sequence (`docs/ui-primitives.md`);
 * - **the order is the order the window is drawn in**, top to bottom and left to right.
 *
 * jsdom is not WebKit, so what is asserted is what the engine is handed — the attributes and
 * the document order — through `inWebKitsTabSequence` (`tabSequence.ts`), the engine's own rule written
 * down. Whether WebKit then tabs along that sequence is the one step only a person pressing Tab
 * in the real window can confirm, and a scenario cannot: WebDriver performs no default action.
 */

vi.mock("./SessionPane", async (real) => {
  // The real module's keyboard rule, around a stand-in for xterm: jsdom cannot draw a terminal,
  // and what is under test is what happens to a key delivered inside one.
  const actual = await real<typeof import("./SessionPane")>();
  return {
    ...actual,
    SessionPane: ({ session, focused }: { session: number; focused: boolean }) => (
      <div
        className={focused ? "pane focused" : "pane"}
        data-testid="pane"
        data-chat-keyboard=""
        onKeyDownCapture={actual.leavesTheChat}
      >
        <textarea aria-label={`Terminal ${session}`} tabIndex={0} />
      </div>
    ),
  };
});

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;
const BETA = `${PLANE}/workspaces/beta`;
const CUT = `${ALPHA}/.worktrees/svc`;

function chat(session: number, name: string, inFront = false) {
  return {
    session,
    name,
    cwd: ALPHA,
    harness: "claude",
    in_front: inFront,
    resumed: null,
    fresh: null,
    profile: "claude",
    persona: "steward",
    unreported: null,
    // Its harness's card at a glance (HP-19), which the pane's top-left corner draws as a button.
    card: {
      name: "claude",
      title: "Claude Code",
      label: "What Claude Code can do here",
      lines: [],
      cannot_type: null,
    },
    guessed: null,
    pinned: false,
  };
}

/** A plane with two workspaces, three chats in the first and one worktree cut there. */
function core({
  waiting = [] as number[],
  chats = [chat(1, "one"), chat(2, "two", true), chat(3, "three")],
  /** Whether the core derives the asks registry's list (#1690): each waiting chat a question. */
  registry = false,
} = {}) {
  /** Every command the window sent, by name. */
  const asked: string[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    asked.push(cmd);
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    // A picked branch's files are drawn in Explorer's Files section (#1677), with its changes.
    if (cmd === "branch_tree") return { entries: [], more: 0 };
    if (cmd === "branch_status") return { changes: [], folders: [], more: 0, base: "main" };
    // A picked branch is the cockpit's narrowing (N1), so its head asks how far it is.
    if (cmd === "branch_ahead_behind") return { ahead: 0, behind: 0, base: "main" };
    if (cmd === "opened_chats") return chats;
    // Each chat has its tab on alpha's strip from the stored layout (#4758).
    if (cmd === "reopened_layout") return aTabForEachChat(chats, () => "alpha");
    // The operator has pinned every workspace, so every one is on the strip and can be
    // clicked there: the strip draws what is pinned and the one you are in (ADR 0054).
    if (cmd === "plane_pins") return { project: false, workspaces: ["alpha", "beta"], missing: [] };
    if (cmd === "plane_sidebar")
      return {
        root: PLANE,
        personas: ["steward"],
        persona: "steward",
        unfiled: [],
        workspaces: [
          { name: "alpha", path: ALPHA, vision: "", todos: [], chats },
          { name: "beta", path: BETA, vision: "", todos: [], chats: [] },
        ],
      };
    if (cmd === "workspace_panels")
      return {
        workspace: a.workspace,
        repos: a.workspace === "alpha" ? ["svc"] : [],
        paths: {},
        absent: [],
        refused: [],
        todos: [],
        todos_refused: null,
        personas: ["steward"],
        persona: "steward",
      };
    if (cmd === "workspace_repos")
      return { workspace: a.workspace, repos: [], cache_refused: null };
    if (cmd === "worktree_list")
      return a.workspace === "alpha"
        ? [
            {
              piece: "one",
              path: `${CUT}/one`,
              branch: "one",
              name: "one",
              wired: true,
              stale: false,
            },
          ]
        : [];
    if (cmd === "chat_states")
      return waiting.map((session) => ({ session, state: "waiting", queue: waiting, sequence: 1 }));
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    if (cmd === "alerts_everywhere") return [{ plane: PLANE, alerts: [], stopped: null }];
    if (cmd === "asks_waiting" && registry)
      return {
        plane: PLANE,
        asks: waiting.map((session) => ({
          session,
          ask: `question:${session}`,
          says: "Waiting on your reply",
          options: [],
          source: "question",
          chain: [`steward ${chats.find((one) => one.session === session)?.name ?? session}`],
          answer: { via: "in-its-pane" },
        })),
      };
    return null;
  });
  return { asked };
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
});
afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

/** The tabs of one strip, in the order it draws them. */
const tabsOf = (strip: string) => within(stripNamed(strip)).getAllByRole("tab");

describe("a strip is one Tab stop", () => {
  it("the chat strip: the selected tab is the stop and every other tab says -1", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));

    const tabs = tabsOf("Tabs");
    expect(tabs.map((tab) => tab.getAttribute("tabindex"))).toEqual(["-1", "0", "-1"]);
    expect(tabs[1]).toHaveAttribute("aria-selected", "true");
  });

  it("the chat strip: the arrows, Home and End move along it, and Enter selects", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const [one, two, three] = tabsOf("Tabs");

    two.focus();
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(three).toHaveFocus());
    // The stop follows the keyboard while it is inside, so Tab leaves from here.
    expect(three).toHaveAttribute("tabindex", "0");
    expect(two).toHaveAttribute("tabindex", "-1");
    // Moving is not selecting: the WAI-ARIA pattern with manual activation.
    expect(two).toHaveAttribute("aria-selected", "true");

    await userEvent.keyboard("{Home}");
    await waitFor(() => expect(one).toHaveFocus());
    await userEvent.keyboard("{End}");
    await waitFor(() => expect(three).toHaveFocus());
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(two).toHaveFocus());
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(one).toHaveFocus());

    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(tabsOf("Tabs")[0]).toHaveAttribute("aria-selected", "true"));
  });

  it("the chat strip: leaving it puts the stop back on the selected tab", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const [one, two] = tabsOf("Tabs");

    two.focus();
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(one).toHaveFocus());
    screen.getByRole("button", { name: "New tab" }).focus();
    // Whatever the keyboard did inside, coming back in lands on the selected tab.
    await waitFor(() => expect(two).toHaveAttribute("tabindex", "0"));
    expect(one).toHaveAttribute("tabindex", "-1");
  });

  it("the chat strip's `+`: Tab reaches it from the tabs past the front tab's ×, the arrows pass over it", async () => {
    // DS-7 (#1839): the `+` is inside the strip, right after the last tab. It is a Tab stop of
    // its own after the tab that holds the stop and that tab's `×` (#5341), never a roving item,
    // and Shift+Tab back out of them lands on the selected tab.
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const tabs = tabsOf("Tabs");
    const selected = tabs.find((tab) => tab.getAttribute("aria-selected") === "true");
    if (!selected) throw new Error("no chat tab is selected");
    const plus = screen.getByRole("button", { name: "New tab" });

    tabs[tabs.length - 1].focus();
    await userEvent.keyboard("{ArrowRight}");
    // Wraps to the first tab or stays on a tab, but never lands on the `+`.
    expect(plus).not.toHaveFocus();

    selected.focus();
    await userEvent.tab();
    expect(document.activeElement?.getAttribute("data-part")).toBe("closer");
    await userEvent.tab();
    expect(plus).toHaveFocus();
    await userEvent.tab({ shift: true });
    await userEvent.tab({ shift: true });
    expect(selected).toHaveFocus();
  });

  it("the title bar's pins: the workspace in front is the stop, and the arrows move", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(workspaceChips().length).toBeGreaterThan(1));
    const chips = workspaceChips();
    // ONE stop (#2916, charter-app#189): the chip of the workspace in front.
    expect(chips[0]).toHaveAttribute("aria-current", "true");
    expect(chips.map((chip) => chip.getAttribute("tabindex"))).toEqual([
      "0",
      ...chips.slice(1).map(() => "-1"),
    ]);

    chips[0].focus();
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(chips[1]).toHaveFocus());
    await userEvent.keyboard(" ");
    await waitFor(() => expect(workspaceChips()[1]).toHaveAttribute("aria-current", "true"));
    // And the ⌄ is the strip's last control, at its end.
    await userEvent.keyboard("{End}");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "All workspaces" })).toHaveFocus(),
    );
  });

  it("the project strip: the project in front is the stop", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Projects")).toHaveLength(1));
    expect(tabsOf("Projects")[0]).toHaveAttribute("tabindex", "0");
  });
});

describe("a terminal keeps its Tab", () => {
  it("Tab and Shift+Tab inside a chat's terminal are the shell's, and the window takes neither", async () => {
    core();
    render(<App />);
    const terminal = await screen.findByLabelText("Terminal 2");
    terminal.focus();

    for (const shiftKey of [false, true]) {
      const tab = new KeyboardEvent("keydown", {
        key: "Tab",
        shiftKey,
        bubbles: true,
        cancelable: true,
      });
      terminal.dispatchEvent(tab);
      // Unprevented and still here: what reaches xterm is the key, and xterm sends it on.
      expect(tab.defaultPrevented).toBe(false);
      expect(terminal).toHaveFocus();
    }
  });

  it("Ctrl+J off a Mac is the terminal's newline, and the Panel's key everywhere else (#1737)", async () => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("Linux x86_64");
    try {
      core();
      render(<App />);
      const terminal = await screen.findByLabelText("Terminal 2");
      const half = () =>
        document.querySelector<HTMLElement>('.panel-half[data-side="left"] .region-views');
      await waitFor(() => expect(half()?.hidden).toBe(false));
      const ctrlJ = () =>
        new KeyboardEvent("keydown", { key: "j", ctrlKey: true, bubbles: true, cancelable: true });

      terminal.focus();
      const inChat = ctrlJ();
      terminal.dispatchEvent(inChat);
      // Unprevented, and the Panel where it was: the key went on to xterm.
      expect(inChat.defaultPrevented).toBe(false);
      expect(half()?.hidden).toBe(false);

      terminal.blur();
      const elsewhere = ctrlJ();
      document.body.dispatchEvent(elsewhere);
      expect(elsewhere.defaultPrevented).toBe(true);
      await waitFor(() => expect(half()?.hidden).toBe(true));
    } finally {
      vi.restoreAllMocks();
    }
  });

  it("Ctrl+Tab leaves the terminal forwards and Ctrl+Shift+Tab backwards", async () => {
    core({ waiting: [3] });
    render(<App />);
    const terminal = await screen.findByLabelText("Terminal 2");
    terminal.focus();

    await userEvent.keyboard("{Control>}{Tab}{/Control}");
    // The next stop the window draws after the terminal: the pane foot's harness (#5202), which
    // follows the terminal in the pane, as it is drawn.
    await waitFor(() =>
      expect(document.activeElement).toHaveAccessibleName("What Claude Code can do here"),
    );
    expect(document.activeElement?.closest('[data-scope="pane-foot"]')).not.toBeNull();

    terminal.focus();
    await userEvent.keyboard("{Control>}{Shift>}{Tab}{/Shift}{/Control}");
    // And the one before it: the focused pane's own controls, drawn in its top corner. It is its
    // tab's only pane, so the last of them is Split down and no Close is left to stop on (#5318).
    await waitFor(() => expect(document.activeElement).toHaveAccessibleName("Split down"));
  });
});

/** A window with everything drawn that can be: three chats, one asking, a worktree cut. */
async function theWholeWindow() {
  core({ waiting: [3, 1] });
  render(<App />);
  await screen.findByTestId("piece-svc-one");
  await screen.findByRole("button", { name: "2 chats need you" });
  await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
}

/** How a control reads to someone looking for it: its role, and the words it goes by. */
function said(el: HTMLElement): string {
  const role = roleOf(el);
  const named = wordsOf(el);
  return `${role} ${named.trim()}`.trim();
}

describe("the window's tab order", () => {
  it("goes top to bottom, left to right, one stop per strip and per list", async () => {
    await theWholeWindow();
    // What is `hidden` is not drawn, so the engine never stops in it: the views of a side that
    // are not open (#1673).
    const stops = sequenceIn(document.body)
      .filter((el) => el.closest("[hidden]") === null)
      .map(said);
    expect(stops).toEqual([
      // The title bar, left to right (ADR 0054): with the rail shown, the project's pinned
      // workspaces (#2916): the plane root's house, a stop of its own outside the strip (#3654),
      // then ONE stop, the chip of the one in front, its name and its count; then its
      // right-hand end: what comes and goes on its inner side, the needs-you button
      // (charter-app#249) and the update pill, then the kill switch (OV-1) and About, which
      // stays at the bar's end (#2913).
      "button Plane root",
      "button alpha2",
      "button 2 chats need you",
      "button Updates — … channel, nothing new known",
      "button Stop every chat and shell purlis started, in every project and window",
      "button About purlis — what this version brought",
      // The project rail at the window's left (#2915): ONE stop for its projects, then its +
      // and its hide.
      "tab plane",
      "button Open a project…",
      "button Hide the projects sidebar",
      // The left side's activity bar (#1673): ONE stop, the open view's tab. Then its Lower
      // icons (#1737), the same column below the divider: ONE stop, the left half's open view.
      "tab Chats",
      "tab Repos",
      // The left region, top to bottom, as the Chats view's top stacks it (#3342, Q1 A): the
      // new chat and More on its title's line, the filter's box (#1499), the scope switch (#1679, ONE
      // stop, the arrows between Workspace and All), then the chips, needs you and
      // working, ONE stop with the arrows between them. First on the title's line, the switch to
      // every chat in every open project (#6013).
      "button All chats",
      "button New chat",
      "button More",
      "input Filter chats by name, persona, workspace or state",
      "radio Workspace",
      "checkbox needs you",
      // The project's chats (#1447): ONE stop, the row of the chat in front, a row of the tree
      // family's (#3198), named by its chat's name; its persona and its state's word (#1484,
      // #3342) are its description, said after the name, on its one line (#1675).
      "row steward two",
      // Explorer, Search and Changes are the side's other views, hidden while Chats is open.
      // The handle between it and the centre — `react-resizable-panels`' keyboard resize.
      "separator Resize the left sidebar",
      // The editor (DS-6, #1836): its chat strip first, at the top of the centre column — the
      // selected chat's tab, its `×` (the front tab's is the one `×` that is a stop, #5341), and
      // the `+`.
      "tab steward two",
      "button Close steward two",
      "button New tab",
      // No Tile all at the strip's end (#4765): the tab in front has one pane, so it is not
      // drawn.
      // The focused pane's own controls, drawn in its head left to right — its grip, which picks
      // it up to place it with the keys (#4764), its bell (#4754), then the chat's ⋯ (#4753), split
      // and end — then its terminal, then its foot's harness (HP-19, on the pane foot since #5202).
      // From the terminal Tab is the shell's, and Ctrl+Tab is the way on.
      "button Move steward two",
      "button Pane notices: No notices",
      "button More for steward two",
      "button Split right",
      "button Split down",
      // No Close: this is the tab's only pane, and the tab's own × does the same (#5318).
      "textarea Terminal 2",
      "button What Claude Code can do here",
      "separator Resize the right sidebar",
      // The right panel's × (R125), on its header.
      "button Close Asks",
      "button Quiet now",
      // Attention, on the right, opens on Asks (#1738, #5644), which holds no ask here: its one
      // stop is the "Quiet now" toggle at its top (#6017). The needs-you queue is the title bar's (charter-app#249), and the Vaults view,
      // with its `+`, is hidden while Asks is open.
      // The Panel under them (#1737): the handle that resizes it against the editor, then each
      // half, ONE stop (P-13, #1741): its view's. The chevron on its line is the pointer's.
      // Repos' tree is ONE stop, the picked row (the workspace itself); the handle between the
      // halves; then Memory, which this workspace's answer leaves empty, and so its line's +
      // too.
      "separator Resize the Panel",
      "row alpha",
      "separator Resize the Panel's halves",
      // The right side's activity bar (#1678): ONE stop, the open view's tab, then its Lower
      // icons, ONE stop. The window's rightmost column, so last in the DOM; Tab walks it
      // straight after the right sidebar, before the Panel (#1686, D-1686-2,
      // `RegionFrame.tabOrderOf`).
      "tab Asks",
      "tab Memory",
      // The status line: the project by its name, a button that copies its directory (#1922), then
      // the doctor and Notices, which stays outermost (#2913). The region toggles went; a side's
      // bar is its way away and back.
      "button Project plane",
      "button Doctor",
      "button Notices",
    ]);
  });

  it("leaves no button to full keyboard access: each says whether it is a stop", async () => {
    await theWholeWindow();
    const unsaid = [...document.querySelectorAll<HTMLElement>("button, summary")]
      .filter((el) => !el.hasAttribute("tabindex"))
      .map(said);
    expect(unsaid).toEqual([]);
  });
});

/** The rows of a list-shaped region, in the order it draws them. */
describe("a list is one Tab stop", () => {
  it("the explorer: the current row is the stop, and Up, Down, Home and End move", async () => {
    await theWholeWindow();
    await showTheExplorer();
    const tree = screen.getByRole("treegrid", { name: "Repos and branches" });
    const rows = within(tree).getAllByRole("row");
    // The workspace row, the clone and its one branch. No chat: the Chats view lists them
    // (#1673); no files: the Files section draws them (#1677).
    expect(rows.map(said)).toEqual([
      expect.stringMatching(/^row alpha/),
      "row svc",
      "row one in svc",
    ]);
    expect(rows.map((row) => row.getAttribute("tabindex"))).toEqual(["0", "-1", "-1"]);

    rows[0].focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(rows[1]).toHaveFocus());
    await userEvent.keyboard("{End}");
    await waitFor(() => expect(rows[2]).toHaveFocus());
    await userEvent.keyboard("{ArrowUp}");
    await waitFor(() => expect(rows[1]).toHaveFocus());
    await userEvent.keyboard("{Home}");
    await waitFor(() => expect(rows[0]).toHaveFocus());
    // And it is a tree (#238): Right goes into the workspace row, Left climbs back out. The
    // rest of the tree's keys are `Explorer.test.tsx`'s.
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(rows[1]).toHaveFocus());
    // The clone it lands on is open: Left closes it first, then climbs.
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(rows[1]).toHaveAttribute("aria-expanded", "false"));
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(rows[0]).toHaveFocus());
  });

  it("the explorer: a picked worktree is where the keyboard comes back in", async () => {
    await theWholeWindow();
    await showTheExplorer();
    const piece = screen.getByRole("row", { name: "one in svc" });
    await userEvent.click(piece);
    await waitFor(() => expect(piece).toHaveAttribute("tabindex", "0"));
  });

  it("the hand: its button is the stop, and Enter opens the Inbox, where the arrows move (#1692)", async () => {
    core({ waiting: [3, 1], registry: true });
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const hand = await within(screen.getByTestId("title-bar")).findByRole("button", {
      name: "2 things wait on you",
    });
    expect(hand).toHaveAttribute("tabindex", "0");

    hand.focus();
    await userEvent.keyboard("{Enter}");
    const inbox = await screen.findByRole("tabpanel", { name: "Asks" });
    // Asks opens on Chat, which lists neither: the keyboard lands on its way out, and Enter
    // widens to where they wait (ADR 0121, amended 2026-11-12).
    const out = await within(inbox).findByRole("button", { name: / waiting in this / });
    await waitFor(() => expect(out).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    // Each chat waiting is a group under its chain, in the order the registry first saw them.
    expect(
      within(inbox)
        .getAllByRole("rowheader")
        .map((one) => one.textContent),
    ).toEqual(["steward three", "steward one"]);
    const asks = [...inbox.querySelectorAll<HTMLElement>('[role="row"].inbox-ask')];
    // The keyboard lands on the first ask, never on one of its buttons.
    await waitFor(() => expect(asks[0]).toHaveFocus());
    // → to its Answer link (#3123, ruling B), which opens its reply in the row with the
    // keyboard in it (#5651).
    await userEvent.keyboard("{ArrowRight}");
    expect(within(asks[0]).getByRole("button", { name: "Answer steward three" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(
        within(asks[0]).getByRole("textbox", { name: "Reply to steward three" }),
      ).toHaveFocus(),
    );
  });

  it("the Inbox's Ignore is the queue's own row, which tells the core once its Undo goes (#1692, story 54)", async () => {
    // The Ignore is held for its Undo first: the clock that takes the Undo away is the test's.
    vi.useFakeTimers({ shouldAdvanceTime: true, toFake: ["setTimeout", "clearTimeout"] });
    const { asked } = core({ waiting: [3], registry: true });
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const hand = await within(screen.getByTestId("title-bar")).findByRole("button", {
      name: "1 thing waits on you",
    });
    await userEvent.click(hand);
    const inbox = await screen.findByRole("tabpanel", { name: "Asks" });
    await widenAsks(inbox);

    await userEvent.click(
      within(inbox).getByRole("button", { name: "Ignore steward three until it asks again" }),
    );
    expect(asked).not.toContain("ignore_needs_you");
    act(() => vi.advanceTimersByTime(UNDO_MS + 1));

    await waitFor(() => expect(asked).toContain("ignore_needs_you"));
  });
});

/**
 * **A pane's controls are always drawn** (#5318, ADR 0111): nothing appears or moves as the pointer
 * comes, and each is in the tab sequence. jsdom computes no stylesheet, so the rules are read as
 * text, the way `ChatGauge.test.tsx` reads its own; `keyboard-reach.e2e.ts` computes them in the
 * real WebView.
 */
describe("a pane's controls", () => {
  const css = ["src/App.css", "src/paneFrame.css"]
    .map((file) => readFileSync(join(process.cwd(), file), "utf8"))
    .join("\n")
    .replace(/\/\*[\s\S]*?\*\//g, "");
  /** The rules that name the controls, as their selectors and their declarations. */
  const rules = [...css.matchAll(/([^{}]+)\{([^}]*)\}/g)]
    .map(([, selectors, body]) => ({ selectors, body }))
    .filter((rule) => rule.selectors.includes(".pane-doing"));

  it("have no rule that hides them, fades them or takes the pointer from them", () => {
    expect(rules.length).toBeGreaterThan(0);
    for (const { selectors, body } of rules) {
      expect(`${selectors}{${body}}`).not.toMatch(/visibility:|opacity:|pointer-events:/);
      expect(selectors).not.toMatch(/:hover|:focus-within|\.focused/);
    }
  });
});

/**
 * **Delete closes the focused tab** (charter-app#239) — the optional key of the WAI-ARIA "Tabs"
 * pattern, and on a Mac the only keyboard way to close a tab short of the palette: a tab's `×`
 * is not a stop, and a Mac keyboard has no context-menu key to open the tab's menu with.
 *
 * It runs the row the `×` runs, so it does what the `×` does: it closes the tab, asks nothing
 * and ends no chat (#4756).
 */
describe("Delete on a focused tab", () => {
  /** Pretends the window runs on a Mac, or not, for the length of one test. */
  const onA = (platform: string) =>
    vi.spyOn(navigator, "platform", "get").mockReturnValue(platform);
  afterEach(() => vi.restoreAllMocks());

  it("closes the tab the keyboard is on, not the one in front, asking nothing", async () => {
    const { asked } = core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    const [, two] = tabsOf("Tabs");
    two.focus();
    await userEvent.keyboard("{ArrowLeft}");

    await userEvent.keyboard("{Delete}");

    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(2));
    expect(tabsOf("Tabs").map((tab) => tab.textContent)).not.toContainEqual(
      expect.stringContaining("steward one"),
    );
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked).not.toContain("close_session");
    // The keyboard is not dropped on the page with the tab it was on: it is on the strip's stop,
    // so the next Delete or arrow works.
    await waitFor(() => expect(tabsOf("Tabs").find((tab) => tab.tabIndex === 0)).toHaveFocus());
  });

  it("closes a project from its tab, through the row its × runs", async () => {
    // A project with nothing open closes without a question; one with chats asks
    // ("closing a project" below).
    const { asked } = core({ chats: [] });
    render(<App />);
    await waitFor(() => expect(tabsOf("Projects")).toHaveLength(1));
    await screen.findByRole("button", { name: "New tab" });
    tabsOf("Projects")[0].focus();

    await userEvent.keyboard("{Delete}");

    await waitFor(() => expect(asked).toContain("close_plane"));
  });

  it("closes nothing on a workspace chip, which has no × and whose menu deletes it on disk", async () => {
    const { asked } = core();
    render(<App />);
    await waitFor(() => expect(workspaceChips().length).toBeGreaterThan(1));
    const [alpha] = workspaceChips();
    alpha.focus();

    const del = new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true });
    alpha.dispatchEvent(del);

    expect(del.defaultPrevented).toBe(false);
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(asked.filter((cmd) => cmd.startsWith("delete"))).toEqual([]);
  });

  it("is also Backspace on a Mac, whose key marked delete sends it", async () => {
    onA("MacIntel");
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    tabsOf("Tabs")[1].focus();

    await userEvent.keyboard("{Backspace}");

    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(2));
  });

  it("is not Backspace anywhere else, where Backspace on a tab means nothing", async () => {
    onA("Linux x86_64");
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    tabsOf("Tabs")[1].focus();

    await userEvent.keyboard("{Backspace}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("is left alone with a modifier held", async () => {
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    tabsOf("Tabs")[1].focus();

    await userEvent.keyboard("{Shift>}{Delete}{/Shift}");

    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("never fires in a text field: Delete and Backspace in the palette edit its words", async () => {
    onA("MacIntel");
    core();
    render(<App />);
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    tabsOf("Tabs")[1].focus();

    // ⌘K, because F2 on a chat tab renames it (charter-app#254).
    await userEvent.keyboard("{Meta>}k{/Meta}");
    const palette = await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("end{Backspace}{ArrowLeft}{Delete}");

    expect(within(palette).getByRole("combobox")).toHaveValue("e");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    // Under the modal palette the strip is hidden from a role query, so it is counted as markup.
    expect(document.querySelectorAll('[data-strip="Tabs"] [role="tab"]')).toHaveLength(3);
  });

  it("never fires in a terminal: Delete and Backspace there are the shell's", async () => {
    onA("MacIntel");
    const { asked } = core();
    render(<App />);
    const terminal = await screen.findByLabelText("Terminal 2");
    terminal.focus();

    for (const key of ["Delete", "Backspace"]) {
      const press = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
      terminal.dispatchEvent(press);
      expect(press.defaultPrevented).toBe(false);
    }
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(tabsOf("Tabs")).toHaveLength(3);
    expect(asked).not.toContain("close_session");
  });
});

/**
 * **Closing a project that has chats open asks first**, as ending one chat does. The project's
 * `×` always ended every chat in it without a word, and #239 put that one key away — on a Mac,
 * the ordinary delete key. The question is on the `project.close:<plane>` row's verb, so the
 * `×`, Delete, the tab's menu and the palette all ask it.
 */
describe("closing a project", () => {
  /** Waits for the project to have said what it has open: before that, it would be asked about. */
  const settled = async () => {
    await waitFor(() => expect(tabsOf("Tabs")).toHaveLength(3));
    return tabsOf("Projects")[0];
  };

  it("asks first when chats are open, naming how many end and in which workspaces", async () => {
    const { asked } = core();
    render(<App />);
    await settled();

    await closeFromTheRail("plane");

    const asking = await screen.findByRole("alertdialog");
    expect(asking).toHaveAccessibleName("Close project plane and end 3 chats?");
    expect(asking).toHaveTextContent("in alpha");
    expect(within(asking).getAllByRole("listitem")).toHaveLength(3);
    expect(asked).not.toContain("close_plane");
    // Cancel is first and focused: a stray Return keeps everything.
    expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus();
  });

  it("keeps everything on Cancel, and gives the keyboard back to the tab", async () => {
    const { asked } = core();
    render(<App />);
    const project = await settled();
    project.focus();

    await userEvent.keyboard("{Delete}");
    const asking = await screen.findByRole("alertdialog");
    await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(asked).not.toContain("close_plane");
    expect(tabsOf("Tabs")).toHaveLength(3);
    await waitFor(() => expect(tabsOf("Projects")[0]).toHaveFocus());
  });

  it("closes the project once the question is answered", async () => {
    const { asked } = core();
    render(<App />);
    const project = await settled();
    project.focus();

    await userEvent.keyboard("{Delete}");
    const asking = await screen.findByRole("alertdialog");
    await userEvent.click(within(asking).getByRole("button", { name: /end 3 chats/i }));

    await waitFor(() => expect(asked).toContain("close_plane"));
    expect(asked.filter((cmd) => cmd === "close_plane")).toHaveLength(1);
  });

  it("asks from the palette's row too, because the question is on the row's verb", async () => {
    const { asked } = core();
    render(<App />);
    await settled();

    await userEvent.keyboard("{F2}");
    await screen.findByRole("dialog", { name: "Command palette" });
    await userEvent.keyboard("Close project plane{Enter}");

    expect(await screen.findByRole("alertdialog")).toHaveAccessibleName(
      "Close project plane and end 3 chats?",
    );
    expect(asked).not.toContain("close_plane");
  });
});
