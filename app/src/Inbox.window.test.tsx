// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import {
  ALLOWED_LATELY,
  ASKS,
  CLOSED_QUESTION,
  COPIED,
  NOT_COPIED,
  GONE_REPLY,
  Inbox,
  MOVED_JUST_NOW,
  MOVED_ON,
  NOTICE_MOVED_JUST_NOW,
  NOT_CHECKED,
  NOTHING_WAITS,
  NOTICES,
  NO_MESSAGE,
  UPDATES,
  hiddenSaid,
  landOnGroup,
  MOST_LINES,
  type UpdateRow,
  type Updates,
  REPLY_HINT,
} from "./Inbox";
import { AnswerOpener } from "./AnswerPanel";
import { DISMISS_ALL } from "./dismissHold";
import { drawnWith } from "./cascade.testkit";
import { Notice } from "./Notice";
import type { Elsewhere } from "./InboxElsewhere";
import type { Needing, Quiet } from "./NeedsYou";
import { SETTLE_MS } from "./TaskBlocksNotice";
import { UNDO_MS } from "./undo";
import { DispatchGrantNotice } from "./DispatchGrantNotice";
import { askOfVault } from "./test-asks";
import { forgetInbox, MOST_ANSWERED, noteAnswered, replyBytes } from "./inboxRules";
import { forgetProjectViews } from "./projectViews";
import {
  askRows,
  chatGroup,
  chatGroupOrNone,
  groupNames,
  openEveryAnswer,
  rowsIn,
  updateRows,
} from "./test-inbox";
import { VAULTS_OWN, runAsk } from "./secretAsk.testkit";
import { hearSettingsShown, type SettingsAt } from "./settings/show";
import { NETWORK } from "./settings/GrantedList";
import type { DispatchPending, InboxUpdate, Shown } from "./bindings";

/** The held acts view's own reads: its list, and its hearing of the asks' event. */
const heldActsView = (call: { cmd: string; args?: unknown }) =>
  call.cmd === "held_acts_waiting" ||
  (call.cmd === "plugin:event|listen" &&
    (call.args as { event?: string } | undefined)?.event === "asks-changed");

/**
 * **The Inbox** (#1692, spec #1688): a project's asks grouped by chat, oldest first, each under
 * its chain, answered in place through the path its source's Notice answers with, Go to chat on
 * every one, and the keys of I-11. Driven as the person drives it: what they read and press.
 */

// The clock alone is the test's: an Allow waits for its row to settle (`SETTLE_MS`), and every
// test but the ones about that wait reads the list for longer than that before it presses.
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});

afterEach(() => {
  cleanup();
  clearMocks();
  forgetInbox();
  forgetProjectViews();
  vi.useRealTimers();
});

/** The person reads what is drawn for longer than an Allow waits. */
const read = () => act(() => vi.advanceTimersByTime(SETTLE_MS + 1));

const PLANE = "/home/dev/plane";

const permission = (session: number, ask: string, chain: string[], says = "Run cargo test") =>
  ({
    session,
    ask,
    says,
    options: [
      { id: "allow", label: "Allow", allows: true },
      { id: "deny", label: "Deny", allows: false },
    ],
    source: "permission",
    chain,
    answer: { via: "hook" },
  }) satisfies Shown;

const deny = () => ({ id: "deny", label: "Deny", allows: false });

const HOST: Shown = {
  session: 5,
  ask: "block:5:connect:host:api.example.com",
  says: "The sandbox refused api.example.com",
  options: [
    { id: "chat", label: "Allow for this chat", allows: true },
    { id: "keep", label: "Keep blocked", allows: false },
  ],
  source: "sandbox-host",
  chain: ["steward 5"],
  answer: {
    via: "sandbox-block",
    shown: { operation: "connect", kind: "host", what: "host", target: "api.example.com" },
  },
};

const DISPATCH: Shown = {
  session: 4,
  ask: "dispatch:7",
  says: "Wants to hand a task to devops",
  options: [
    { id: "chat", label: "Allow for this chat", allows: true },
    { id: "keep", label: "Keep blocked", allows: false },
  ],
  source: "dispatch",
  chain: ["steward 4"],
  answer: { via: "dispatch", id: 7, shown: "s0" },
};

const HELD: DispatchPending = {
  plane: PLANE,
  id: 7,
  session: 4,
  chat: "steward 4",
  asking: "steward",
  target: "devops",
  brief: "Check why the prod deploy is red.",
  brief_cut: false,
  brief_lines: 1,
  levels: ["chat"],
  locked: null,
  never_unread: null,
  works_in: null,
  works_in_missing: false,
  allowed_in: [],
  works_with: "devops works with its own access: vault team.",
  also: [],
  shown: "s0",
  task: null,
  task_cut: false,
  profile: null,
  mode: "task",
  runs_on: null,
};

const QUESTION: Shown = {
  session: 6,
  ask: "question:6",
  says: "Waiting on your reply",
  options: [],
  source: "question",
  chain: ["steward 6"],
  answer: { via: "in-its-pane" },
};

const TERMINAL: Shown = {
  session: 8,
  ask: "terminal:8",
  says: "Waiting in its terminal: a permission prompt",
  options: [],
  source: "terminal",
  chain: ["steward 8"],
  answer: { via: "in-its-pane" },
};

/** A core that records what the window sends and answers each command from `answers`. */
function core(answers: Record<string, unknown> = {}) {
  const calls: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: args as Record<string, unknown> });
    if (cmd in answers) {
      const answer = answers[cmd];
      if (answer instanceof Error) throw answer.message;
      return typeof answer === "function" ? (answer as (a: unknown) => unknown)(args) : answer;
    }
    return null;
  });
  return calls;
}

/** Draws the Inbox and opens every ask's Answer (`openEveryAnswer`), as most tests here are
 *  about what an ask's form does; `closed` leaves them as they are drawn. */
function draw(
  asks: readonly Shown[] | undefined,
  more: Partial<Parameters<typeof Inbox>[0]> = {},
  { closed = false }: { closed?: boolean } = {},
) {
  const props = {
    plane: PLANE,
    asks,
    onGo: vi.fn(),
    onLeave: vi.fn(),
    onAnswered: vi.fn(),
    ...more,
  };
  const drawn = render(<Inbox {...props} />);
  if (!closed) openEveryAnswer();
  read();
  return {
    ...drawn,
    props,
    again: (next: readonly Shown[]) => {
      drawn.rerender(<Inbox {...props} asks={next} />);
      if (!closed) openEveryAnswer();
      read();
    },
  };
}

/** The chats the Inbox lists, in order, by the chain each is drawn under, and its sections'
 *  names among them. */
const chats = groupNames;

describe("the asks, grouped by chat", () => {
  it("lists each chat's asks under its chain, the chat waiting longest first", () => {
    core();
    const first = permission(3, "a1", ["steward 3", "#3046 drill", "log watch"]);
    const { again } = draw([first]);
    // A newer ask of another chat comes first in the registry's order, and still stands after.
    const newer = permission(5, "b1", ["steward 5"], "Run npm test");
    const later = permission(3, "a2", ["steward 3", "#3046 drill", "log watch"], "Run ls");
    again([newer, later, first]);
    expect(chats()).toEqual(["steward 3 › #3046 drill › log watch", "steward 5"]);
    const group = chatGroup("steward 3 › #3046 drill › log watch");
    // Inside a group, its oldest ask first.
    expect(rowsIn(group).map((row) => within(row).getByText(/^Run /).textContent)).toEqual([
      "Run cargo test",
      "Run ls",
    ]);
  });

  it("lists the chat whose ask began longest ago first, by when the registry says it began (#1700)", () => {
    core();
    // Seen in one read, in the registry's order: what began first stands first all the same,
    // and an ask whose source keeps no time stands where this window first saw it.
    const question: Shown = {
      ...permission(7, "q", ["steward 7"], "Run make"),
      since: undefined,
    };
    const newer: Shown = { ...permission(5, "b", ["steward 5"], "Run npm test"), since: 2_000 };
    const older: Shown = { ...permission(3, "a", ["steward 3"], "Run ls"), since: 1_000 };
    draw([question, newer, older]);
    expect(chats()).toEqual(["steward 3", "steward 5", "steward 7"]);
  });

  it("lists an Expiring ask first with its countdown, then one that blocks other chats (#6006)", () => {
    // The countdown's own clock beats on an interval, which this test drives too.
    vi.useFakeTimers({ toFake: ["Date", "performance", "setInterval", "clearInterval"] });
    core();
    const now = Math.floor(Date.now() / 1000);
    const older: Shown = { ...permission(3, "a", ["steward 3"], "Run ls"), since: now - 600 };
    const blocks: Shown = {
      ...permission(5, "b", ["steward 5"], "Run npm test"),
      since: now - 60,
      blocks: 2,
    };
    const expiring: Shown = {
      ...permission(7, "c", ["steward 7"], "Run make"),
      since: now - 10,
      expires: now + 40,
    };
    draw([older, blocks, expiring], {}, { closed: true });
    expect(chats()).toEqual(["steward 7", "steward 5", "steward 3"]);
    const reason = (group: string) =>
      within(chatGroup(group)).getByText(/^(Expires|Blocks|Waiting)/);
    const seconds = () =>
      Number(/^Expires in (\d+) s$/.exec(reason("steward 7").textContent ?? "")?.[1]);
    const left = seconds();
    expect(left).toBeGreaterThan(35);
    expect(left).toBeLessThanOrEqual(40);
    expect(reason("steward 5").textContent).toBe("Blocks 2 chats");
    expect(reason("steward 3").textContent).toBe("Waiting 10 min");
    // It counts down by the second.
    act(() => vi.advanceTimersByTime(5_000));
    expect(seconds()).toBe(left - 5);
  });

  it("lists a timed-out ask after an Expiring one, says the chat is told, and answers it (#6007)", async () => {
    const calls = core();
    const now = Math.floor(Date.now() / 1000);
    const older: Shown = { ...permission(3, "a", ["steward 3"], "Run ls"), since: now - 600 };
    const timedOut: Shown = {
      ...permission(5, "b", ["steward 5"], "Run npm test"),
      since: now - 120,
      timed_out: now - 60,
    };
    const expiring: Shown = {
      ...permission(7, "c", ["steward 7"], "Run make"),
      since: now - 10,
      expires: now + 40,
    };
    draw([older, timedOut, expiring]);
    expect(chats()).toEqual(["steward 7", "steward 5", "steward 3"]);
    expect(
      within(chatGroup("steward 5")).getByText(
        "Timed out. Answer, and the chat is told to try again.",
      ),
    ).toBeTruthy();
    await userEvent.click(within(chatGroup("steward 5")).getByRole("button", { name: "Allow" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "answer_ask",
        args: { plane: PLANE, session: 5, ask: "b", option: "allow" },
      }),
    );
  });

  it("puts a new ask in its place by its facts and keeps an Answer open where it was (#6006)", () => {
    core();
    const now = Math.floor(Date.now() / 1000);
    // A reply's strip stands behind its Answer link (#5651); a decision is answered on its row.
    const older: Shown = { ...QUESTION, session: 3, ask: "question:3", chain: ["steward 3"] };
    const drawn = draw([older], {}, { closed: true });
    // Opened from the keyboard, which stays in its form while the new ask arrives.
    act(() => {
      const answer = screen.getByRole("button", { name: "Answer steward 3" });
      answer.focus();
      answer.click();
    });
    expect(screen.getByRole("button", { name: "Cancel answering steward 3" })).toBeTruthy();
    const newer: Shown = { ...permission(5, "b", ["steward 5"], "Run npm test"), since: now + 600 };
    act(() => vi.advanceTimersByTime(600_000));
    drawn.rerender(<Inbox {...drawn.props} asks={[newer, older]} />);
    read();
    // Never at the top for being new, and the open Answer stays open.
    expect(chats()).toEqual(["steward 3", "steward 5"]);
    expect(screen.getByRole("button", { name: "Cancel answering steward 3" })).toBeTruthy();
  });

  it("draws a task's question in its own words, with its asking chat's note marked apart (ADR 0107)", () => {
    const question: Shown = {
      session: 9,
      ask: "task-question:9:4",
      says: "Which host?",
      options: [],
      source: "task-question",
      chain: ["steward 6", "check prod"],
      answer: { via: "task-question", why: "passed-on", from: "steward 6", note: "Your call." },
    };
    core();
    draw([question]);

    expect(screen.getByText("Which host?")).toBeTruthy();
    expect(screen.getByText("steward 6 passed this on. Its note:")).toBeTruthy();
    expect(screen.getByText("Your call.")).toBeTruthy();
  });

  it("draws a task's question and its asking chat's note as a chat's text (#5214)", () => {
    const question: Shown = {
      session: 9,
      ask: "task-question:9:4",
      says: "Which **host**?\n- prod\n- staging",
      options: [],
      source: "task-question",
      chain: ["steward 6", "check prod"],
      answer: { via: "task-question", why: "passed-on", from: "steward 6", note: "Ask *ops*." },
    };
    core();
    draw([question]);

    const card = screen.getByRole("row", { name: /Which host/ });
    expect(within(card).getByText("host").tagName).toBe("STRONG");
    expect(
      within(card)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual(["prod", "staging"]);
    expect(within(card).getByText("ops").tagName).toBe("EM");
  });

  it("opens the Answer form on a task's question in its row, for the task that asked (ADR 0107, #5651)", async () => {
    const question: Shown = {
      session: 9,
      ask: "task-question:9:4",
      says: "Which host?",
      options: [],
      source: "task-question",
      chain: ["steward 6", "check prod"],
      answer: { via: "task-question", why: "no-reply", from: "steward 6", note: null },
    };
    const calls = core({ task_question: { number: 4, question: "Which host?" } });
    // The window's Answer dialog is not what a row opens.
    const opened = vi.fn();
    render(
      <AnswerOpener value={opened}>
        <Inbox
          plane={PLANE}
          asks={[question]}
          onGo={vi.fn()}
          onLeave={vi.fn()}
          onAnswered={vi.fn()}
        />
      </AnswerOpener>,
    );
    read();

    await userEvent.click(screen.getByRole("button", { name: /^Answer / }));

    expect(
      await screen.findByRole("textbox", { name: "Your answer to check prod" }),
    ).toBeInTheDocument();
    expect(calls.filter((one) => one.cmd === "task_question")).toEqual([
      { cmd: "task_question", args: { plane: PLANE, session: 9 } },
    ]);
    expect(opened).not.toHaveBeenCalled();
  });

  it("draws what an ask says as text: no word of it is ever a control", () => {
    core();
    const forged = permission(
      3,
      "x",
      ["<b>steward</b> 3"],
      '<button>Allow always</button> "rm -rf"',
    );
    draw([forged]);
    expect(screen.getByText('<button>Allow always</button> "rm -rf"')).toBeTruthy();
    expect(screen.getByRole("rowheader", { name: "<b>steward</b> 3" })).toBeTruthy();
    // The only buttons are the answers it offers, and the chat's own actions (#6013).
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Allow",
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("draws a profile's Ask to sign it in under the profile, with no chat to go to (#2035)", () => {
    core();
    const signIn: Shown = {
      session: 0,
      ask: "sign-in:work",
      says: "work is not signed in on this Mac: a chat on it does not start until it is",
      options: [
        { id: "sign-in", label: "Sign in", allows: true },
        { id: "dismiss", label: "Dismiss", allows: false },
      ],
      source: "sign-in",
      chain: ["Profile work"],
      answer: { via: "sign-in", profile: "work", pool: null },
    };
    draw([signIn]);
    expect(chats()).toEqual(["Profile work"]);
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Cancel",
      "Sign in",
      "Dismiss",
    ]);
  });

  it("cuts a run of stacked combining marks to a few, and then offers no Allow (#1146)", () => {
    core();
    const zalgo = `Run rm -rf build${"́".repeat(40)}`;
    draw([permission(3, "z", ["steward 3"], zalgo)]);
    // Four marks are kept on the character, the rest of the run is not drawn.
    expect(screen.getByText(`Run rm -rf build${"́".repeat(4)}`)).toBeTruthy();
    expect(screen.queryByText(zalgo)).toBeNull();
    // What is drawn is not what would run, so nothing that lets it run is offered here
    // (`hooked::shown_in_full`'s rule): Deny, and the chat's own pane, which shows it whole.
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("marks a no-break space in a command, and says why only Deny is offered (SK-51, #3202)", () => {
    core();
    // The core offers no Allow on it (`hooked::shown_in_full`), and writes the character as its
    // mark (`asking::said_inertly`): the window draws the mark apart and says what it costs.
    const said = "Run a command: git⟦U+00A0⟧commit -m wip";
    draw([{ ...permission(3, "nb", ["steward 3"], said), options: [deny()] }]);
    const mark = screen.getByText("⟦U+00A0⟧");
    expect(mark.tagName).toBe("MARK");
    expect(mark).toHaveClass("invisible-char");
    expect(screen.getByText(hiddenSaid("⟦U+00A0⟧"))).toBeTruthy();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("marks a line break the command holds, and says why only Deny is offered (#3470)", () => {
    core();
    // A next line, a vertical tab or a line separator is not how a shell lays a line out: the
    // core keeps it in the command, marks it, and offers no Allow. The row says what it is.
    for (const mark of ["⟦U+0085⟧", "⟦U+000B⟧", "⟦U+2028⟧"]) {
      const { unmount } = draw([
        {
          ...permission(3, "lb", ["steward 3"], `Run a command: ls${mark}rm -rf x`),
          options: [deny()],
        },
      ]);
      expect(screen.getByText(mark).tagName).toBe("MARK");
      expect(
        screen.getByText(
          `Allow is not offered. It holds ${mark}, a character that breaks the line here.`,
        ),
      ).toBeTruthy();
      unmount();
    }
    expect(hiddenSaid("⟦U+00A0⟧")).toBe(
      "Allow is not offered. It holds ⟦U+00A0⟧, a character that looks like another one here.",
    );
  });

  it("names the mark that misleads most, and what each kind does (#3470)", () => {
    core();
    // A no-break space and a line separator: the separator, which can hide a second command.
    const said = "Run a command: git⟦U+00A0⟧commit⟦U+2028⟧rm -rf x";
    draw([{ ...permission(3, "lb", ["steward 3"], said), options: [deny()] }]);
    expect(
      screen.getByText(
        "Allow is not offered. It holds ⟦U+2028⟧, a character that breaks the line here.",
      ),
    ).toBeTruthy();
    expect(hiddenSaid("⟦U+000D⟧")).toBe(
      "Allow is not offered. It holds ⟦U+000D⟧, a character that breaks the line here.",
    );
    for (const mark of ["⟦U+202E⟧", "⟦U+001B⟧", "⟦U+200B⟧"]) {
      expect(hiddenSaid(mark)).toBe(
        `Allow is not offered. It holds ${mark}, a character a reader does not see here.`,
      );
    }
  });

  it("draws a command over several lines on them, and says why only Deny is offered (#3502)", () => {
    core();
    // The core puts `ls` and `rm -rf x` on one line, offers no Allow (`hooked::shown_in_full`),
    // and gives the lines as that line has them (`asking::lines_of`).
    const said = "Run a command: ls rm -rf x";
    draw([
      {
        ...permission(3, "ml", ["steward 3"], said),
        options: [deny()],
        lines: { count: 2, shown: ["Run a command: ls", "rm -rf x"] },
      },
    ]);
    const lines = Array.from(document.querySelectorAll(".ask-line"), (one) => one.textContent);
    expect(lines).toEqual(["Run a command: ls", "rm -rf x"]);
    expect(document.querySelector(".ask-lines")).not.toHaveClass("inbox-clamped");
    expect(screen.getByText("Allow is not offered. It runs over 2 lines.")).toBeTruthy();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("draws the first few lines of a long command, and counts the rest (#3502)", () => {
    core();
    const shown = Array.from({ length: 9 }, (_, at) => `echo ${at}`);
    draw([
      {
        ...permission(3, "ml", ["steward 3"], shown.join(" ")),
        options: [deny()],
        lines: { count: 40, shown },
      },
    ]);
    const lines = Array.from(document.querySelectorAll(".ask-line"), (one) => one.textContent);
    expect(lines).toEqual([...shown.slice(0, MOST_LINES), `and ${40 - MOST_LINES} more lines`]);
    expect(screen.getByText("Allow is not offered. It runs over 40 lines.")).toBeTruthy();
    cleanup();
    draw([
      {
        ...permission(3, "ml", ["steward 3"], shown.slice(0, 6).join(" ")),
        options: [deny()],
        lines: { count: 6, shown: shown.slice(0, 6) },
      },
    ]);
    expect(document.querySelector(".ask-more-lines")?.textContent).toBe("and 1 more line");
  });

  it("says how many lines a command runs over where it cannot draw them (#3502)", () => {
    core();
    // A line masked whole: the core gives the count and no lines.
    draw([
      {
        ...permission(3, "ml", ["steward 3"], "[vault value]"),
        options: [deny()],
        lines: { count: 3, shown: [] },
      },
    ]);
    expect(document.querySelector(".ask-line")).toBeNull();
    expect(screen.getByText("[vault value]")).toBeTruthy();
    expect(
      screen.getByText("Allow is not offered. It runs over 3 lines, put on one here."),
    ).toBeTruthy();
  });

  it("says the lines and a mark they hold, and never offers Allow it was not given (#3502)", () => {
    core();
    const said = "Run a command: git⟦U+00A0⟧commit rm -rf x";
    draw([
      {
        ...permission(3, "ml", ["steward 3"], said),
        lines: { count: 2, shown: ["Run a command: git⟦U+00A0⟧commit", "rm -rf x"] },
      },
    ]);
    // Where the core offered Allow, the row draws its line as it is and says no reason.
    expect(screen.queryByText(/Allow is not offered/)).toBeNull();
    cleanup();
    draw([
      {
        ...permission(3, "ml", ["steward 3"], said),
        options: [deny()],
        lines: { count: 2, shown: ["Run a command: git⟦U+00A0⟧commit", "rm -rf x"] },
      },
    ]);
    expect(screen.getByText("⟦U+00A0⟧").tagName).toBe("MARK");
    expect(
      screen.getByText(
        "Allow is not offered. It runs over 2 lines. It also holds ⟦U+00A0⟧, a character that looks like another one here.",
      ),
    ).toBeTruthy();
    // The row's name reads the lines apart.
    expect(document.querySelector(".ask-lines")?.textContent).toBe(
      "Run a command: git⟦U+00A0⟧commit rm -rf x",
    );
  });

  it("says nothing of a ⟦ the command wrote itself, which keeps its Allow (SK-51, #3202)", () => {
    core();
    draw([permission(3, "lb", ["steward 3"], "Run a command: echo ⟦U+27E6⟧U+00A0⟧")]);
    expect(screen.queryByText(/Allow is not offered/)).toBeNull();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Allow",
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("draws a path in NFD as it is, with its Allow (#1146)", () => {
    core();
    const nfd = "Run cat /Users/dev/Tiếng Việt/café.md".normalize("NFD");
    draw([permission(3, "n", ["steward 3"], nfd)]);
    expect(screen.getByText(nfd)).toBeTruthy();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Allow",
      "Deny",
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });

  it("says it is reading before the project's asks first arrive", () => {
    core();
    draw(undefined);
    expect(screen.getByText("Reading what waits on you…")).toBeTruthy();
    expect(screen.queryByText(NOTHING_WAITS)).toBeNull();
  });
});

describe("answering in place", () => {
  it("answers a permission on its chat's own hook, and lists it as recently answered once it goes", async () => {
    const calls = core();
    const ask = permission(3, "01J0A", ["steward 3"]);
    const { again } = draw([ask]);
    await userEvent.click(screen.getByRole("button", { name: "Allow" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "answer_ask",
        args: { plane: PLANE, session: 3, ask: "01J0A", option: "allow" },
      }),
    );
    // The hook carried it out, so its source stops waiting and the registry drops it.
    again([]);
    expect(screen.getByText(NOTHING_WAITS)).toBeTruthy();
    const recent = screen.getByRole("region", { name: "Recently answered" });
    expect(within(recent).getByText("steward 3")).toBeTruthy();
    expect(within(recent).getByText("Run cargo test")).toBeTruthy();
    expect(within(recent).getByText("Allow")).toBeTruthy();
    // Read-only: nothing in it can be pressed.
    expect(within(recent).queryAllByRole("button")).toEqual([]);
  });

  it("links the held vault's Notice to Settings › Sandbox › Network › Allowed where its sentence sends the person there (#5939)", async () => {
    const listed =
      "You kept vault team blocked for this chat, but devops can already use it, so Keep blocked does not stop this chat's runs on it. Remove it in Settings › Sandbox › Network › Allowed to stop them.";
    core({ answer_run_grant: { said: listed, allowed_list: true } });
    const ask = { ...runAsk({ offer: "vault" }, VAULTS_OWN), chain: ["devops 4"] };
    const other = permission(3, "01J0A", ["steward 3"]);
    const { again, props } = draw([ask, other]);
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() => expect(props.onAnswered).toHaveBeenCalled());
    again([other]);
    const notice = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-cause^="answer-said:"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });

    const followed: SettingsAt[] = [];
    const heard = hearSettingsShown((at) => followed.push(at));
    try {
      await userEvent.click(within(notice).getByRole("button", { name: "Open the Allowed list" }));
    } finally {
      heard();
    }
    expect(followed).toEqual([
      {
        level: "project",
        plane: PLANE,
        link: { group: NETWORK, setting: `${NETWORK}.allowed` },
        origin: { plane: PLANE, chat: 7 },
      },
    ]);
    // A link is a way out beside Dismiss, never in its place.
    expect(within(notice).getByRole("button", { name: "Dismiss" })).toBeInTheDocument();
  });

  it("says an Always allow on a pool held for this run only, and links its Notice to the Allowed list (#9840)", async () => {
    const held =
      "purlis allowed gh on pool builds, but could not keep that Allow on this machine, so it holds for this run of the app only. After a restart the next run asks again.";
    const covers = "Always allow gh on pool builds for devops? Remove it in Settings";
    const calls = core({ always_allow_pool_tool: { said: held, allowed_list: true } });
    const ask: Shown = {
      session: 4,
      ask: "pool-tool:4:12",
      says: "Its tool gh asks for its vault values for one run on the pool's runner.",
      options: [
        { id: "allow", label: "Allow this run", allows: true },
        {
          id: "always",
          label: "Always allow gh on pool builds for devops",
          allows: true,
          confirm: covers,
        },
        { id: "keep", label: "Keep off", allows: false },
      ],
      source: "pool-tool",
      chain: ["devops 4"],
      answer: { via: "pool-tool", run: 12 },
      since: 10,
    };
    const other = permission(3, "01J0A", ["steward 3"]);
    const { again, props } = draw([ask, other]);
    await userEvent.click(screen.getByRole("button", { name: /^Always allow/ }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "always_allow_pool_tool",
        args: { plane: PLANE, session: 4, run: 12, shown: covers },
      }),
    );
    await waitFor(() => expect(props.onAnswered).toHaveBeenCalled());
    again([other]);
    const notice = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-cause^="answer-said:"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent(held);

    const followed: SettingsAt[] = [];
    const heard = hearSettingsShown((at) => followed.push(at));
    try {
      await userEvent.click(within(notice).getByRole("button", { name: "Open the Allowed list" }));
    } finally {
      heard();
    }
    expect(followed).toEqual([
      {
        level: "project",
        plane: PLANE,
        link: { group: NETWORK, setting: `${NETWORK}.allowed` },
        origin: { plane: PLANE, chat: 4 },
      },
    ]);
    expect(within(notice).getByRole("button", { name: "Dismiss" })).toBeInTheDocument();
  });

  it("gives the held vault's Notice no link where only the vault's tag holds it (#5939)", async () => {
    const tagged =
      "You kept vault team blocked for this chat, but devops can already use it, so Keep blocked does not stop this chat's runs on it. The project's vaults tag it for devops: change that tag to stop them.";
    core({ answer_run_grant: { said: tagged, allowed_list: false } });
    const ask = { ...runAsk({ offer: "vault" }, VAULTS_OWN), chain: ["devops 4"] };
    const other = permission(3, "01J0A", ["steward 3"]);
    const { again, props } = draw([ask, other]);
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() => expect(props.onAnswered).toHaveBeenCalled());
    again([other]);
    const notice = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-cause^="answer-said:"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });

    expect(notice).toHaveTextContent(tagged);
    expect(within(notice).queryByRole("button", { name: "Open the Allowed list" })).toBeNull();
  });

  it("says what Keep blocked said, where the persona already holds the vault, in a Notice that stands while other asks wait, until dismissed (#5890)", async () => {
    const held =
      "You kept vault team blocked for this chat, but devops can already use it, so Keep blocked does not stop this chat's runs on it. Remove it in Settings › Sandbox › Network › Allowed to stop them.";
    core({ answer_run_grant: { said: held } });
    const ask = { ...runAsk({ offer: "vault" }, VAULTS_OWN), chain: ["devops 4"] };
    const other = permission(3, "01J0A", ["steward 3"]);
    const { again, props } = draw([ask, other]);
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() => expect(props.onAnswered).toHaveBeenCalled());
    // The run's ask goes; another still waits, so nothing of the Inbox is empty.
    again([other]);

    const notice = await waitFor(() => {
      const found = document.querySelector<HTMLElement>('[data-cause^="answer-said:"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent("devops 4");
    expect(notice).toHaveTextContent(held);
    // Told as the refused vault's own Notice tells it: news, not a decision.
    expect(notice).not.toHaveTextContent("Needs a decision");
    // Above whatever waits.
    const row = screen.getByText("Run cargo test");
    expect(notice.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Recently answered" })).toBeNull();
    // Ten more answers do not put it away: only Dismiss does (review of #5934).
    act(() => {
      for (let at = 0; at < MOST_ANSWERED + 1; at += 1)
        noteAnswered(PLANE, {
          at: at + 1,
          chain: ["steward 3"],
          says: `ask ${at}`,
          answer: "Allow",
        });
    });
    const still = document.querySelector<HTMLElement>('[data-cause^="answer-said:"]');
    expect(still).not.toBeNull();

    await userEvent.click(within(still as HTMLElement).getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(document.querySelector('[data-cause^="answer-said:"]')).toBeNull());
    // The keyboard is not dropped on the page.
    expect(document.activeElement).not.toBe(document.body);
    // Once nothing waits, Recently answered lists the newest answers, and the sentence, dismissed,
    // is said nowhere.
    again([]);
    const recent = screen.getByRole("region", { name: "Recently answered" });
    expect(within(recent).getAllByRole("listitem")).toHaveLength(MOST_ANSWERED);
    expect(screen.queryByText(held)).toBeNull();
  });

  it("opens Delete workspace from a workspace's removal, removes nothing, and notes no answer (qw356)", async () => {
    // A removal is for good, and a chat raised it: no press on a row among Allows removes
    // anything. Remove… opens the window's own dialog, and the ask waits on.
    const calls = core();
    const removal: Shown = {
      session: 6,
      ask: "removal:6:alpha",
      says: "Removing workspace alpha deletes its memory, its todos and its clones",
      options: [
        { id: "remove", label: "Remove…", allows: true },
        { id: "keep", label: "Keep", allows: false },
      ],
      source: "workspace-removal",
      chain: ["steward 6"],
      answer: { via: "workspace-removal", workspace: "alpha", memories: 2, todos: 0 },
    };
    const opened: unknown[] = [];
    const heard = (event: Event) => opened.push((event as CustomEvent).detail);
    window.addEventListener("purlis-remove-workspace-ask", heard);
    try {
      const { props, again } = draw([removal]);
      await userEvent.click(screen.getByRole("button", { name: "Remove…" }));
      await waitFor(() => expect(opened).toEqual([{ plane: PLANE, workspace: "alpha" }]));
      expect(
        calls.filter(
          (one) => one.cmd !== "asks_waiting" && one.cmd !== "rules_made" && !heldActsView(one),
        ),
      ).toEqual([]);
      expect(props.onAnswered).not.toHaveBeenCalled();
      // The person closed the dialog, and the question was answered elsewhere: nothing says
      // they answered Remove… here.
      again([]);
      expect(screen.queryByRole("region", { name: "Recently answered" })).toBeNull();
    } finally {
      window.removeEventListener("purlis-remove-workspace-ask", heard);
    }
  });

  it("offers every choice a harness gave, a question of several answers included", async () => {
    const calls = core();
    const choosing: Shown = {
      ...permission(3, "q1", ["steward 3"], "Which database should it use?"),
      options: [
        { id: "0", label: "Postgres", allows: true },
        { id: "1", label: "SQLite", allows: true },
        { id: "2", label: "Neither", allows: false },
      ],
    };
    draw([choosing]);
    await userEvent.click(screen.getByRole("button", { name: "SQLite" }));
    await waitFor(() =>
      expect(calls.find((one) => one.cmd === "answer_ask")?.args.option).toBe("1"),
    );
  });

  it("draws each Allow as a grant and its refusal plain, neither primary (ADR 0097 §6)", async () => {
    core();
    draw([permission(3, "p1", ["steward 3"]), HOST]);
    const answers = (who: string) =>
      within(screen.getByRole("group", { name: `Answers to ${who}` })).getAllByRole("button");
    for (const [who, allow, keep] of [
      ["steward 3", "Allow", "Deny"],
      ["steward 5", "Allow for this chat", "Keep blocked"],
    ]) {
      const [first, second] = answers(who);
      expect(first).toHaveAccessibleName(allow);
      expect(first).toHaveAttribute("data-variant", "grants");
      expect(first).not.toHaveAttribute("data-variant", "primary");
      expect(second).toHaveAccessibleName(keep);
      expect(second).toHaveAttribute("data-scope", "button");
      expect(second).not.toHaveAttribute("data-variant", "grants");
      expect(second).not.toHaveAttribute("data-variant", "primary");
    }
  });

  it("marks a persona's declared browser in its place, and answers only on a press (#2241)", async () => {
    const calls = core();
    const browser: Shown = {
      session: 8,
      ask: "browser:8",
      says: "Wants a browser: what may it reach? Its persona qa declares the open web too",
      options: [
        { id: "project", label: "This project's sites", allows: true },
        {
          id: "open-web",
          label: "Also the open web (qa uses this)",
          allows: true,
          preselected: true,
        },
        { id: "project-always", label: "This project's sites, always for qa", allows: true },
        { id: "open-web-always", label: "Also the open web, always for qa", allows: true },
        { id: "keep", label: "Keep off", allows: false },
      ],
      source: "browser",
      chain: ["qa 8"],
      answer: { via: "browser" },
    };
    draw([browser]);
    const answers = within(screen.getByRole("group", { name: "Answers to qa 8" })).getAllByRole(
      "button",
    );
    expect(answers.map((one) => one.textContent)).toEqual([
      "This project's sites",
      "Also the open web (qa uses this)",
      "This project's sites, always for qa",
      "Also the open web, always for qa",
      "Keep off",
    ]);
    expect(answers[1]).toHaveAttribute("data-variant", "primary");
    expect(answers[3]).not.toHaveAttribute("data-variant", "primary");
    expect(calls.some((one) => one.cmd === "allow_chat_browser")).toBe(false);
    await userEvent.click(answers[0]);
    await waitFor(() =>
      expect(calls.find((one) => one.cmd === "allow_chat_browser")?.args).toEqual({
        plane: PLANE,
        session: 8,
        openWeb: false,
        always: false,
      }),
    );
  });

  it("allows a refused host by the block Notice's own command, and owes the chat its restart", async () => {
    const calls = core({ allow_sandbox_block: { said: "Allowed." } });
    const { props } = draw([HOST]);
    await userEvent.click(screen.getByRole("button", { name: "Allow for this chat" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "allow_sandbox_block",
        args: {
          plane: PLANE,
          session: 5,
          shown: HOST.answer.via === "sandbox-block" ? HOST.answer.shown : null,
          level: "chat",
        },
      }),
    );
    // What the block Notice does after an Allow, the window does too: its pane's copy is put
    // away and the chat is owed a restart to take the grant.
    await waitFor(() =>
      expect(props.onAnswered).toHaveBeenCalledWith(HOST, HOST.options[0], false),
    );
  });

  it("keeps a refused host blocked with the reason typed beside it, which its chat is told (#1987)", async () => {
    const calls = core();
    draw([HOST, permission(3, "a1", ["steward 3"])]);
    // The box opens only once Keep blocked is pressed (#5998), and only a sandbox ask has it: a
    // permission's own answers go to its harness.
    expect(screen.queryByRole("textbox", { name: /Why you keep it blocked/ })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await userEvent.click(screen.getByRole("button", { name: "Deny" }));
    const boxes = screen.getAllByRole("textbox", { name: /Why you keep it blocked/ });
    expect(boxes).toHaveLength(1);
    expect(calls.some((one) => one.cmd === "keep_sandbox_block")).toBe(false);
    await userEvent.type(boxes[0], "use the internal mirror");
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "keep_sandbox_block",
        args: {
          plane: PLANE,
          session: 5,
          shown: HOST.answer.via === "sandbox-block" ? HOST.answer.shown : null,
          reason: "use the internal mirror",
        },
      }),
    );
  });

  it("keeps a refused host blocked with no reason where none is typed (#1987)", async () => {
    const calls = core();
    draw([HOST]);
    // Once to open why, once to keep it blocked with nothing typed there (#5998).
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "keep_sandbox_block",
        args: {
          plane: PLANE,
          session: 5,
          shown: HOST.answer.via === "sandbox-block" ? HOST.answer.shown : null,
          reason: null,
        },
      }),
    );
  });

  it("allows a refused vault's persona, or keeps it blocked with the reason, by its Notice's own commands (#5160)", async () => {
    // A chat in no pane: the Inbox is where its refusal is answered.
    const vault = askOfVault(
      {
        plane: PLANE,
        session: 6,
        vault: "devops",
        persona: "steward",
        tagged_for: "devops",
        dispatch_to: null,
        locked: null,
      },
      ["steward 6"],
    );
    const calls = core({ allow_refused_vault: { said: "Allowed." } });
    draw([vault]);
    expect(screen.getByText(vault.says)).toBeInTheDocument();
    expect(vault.says).toContain(
      "Allow lets every chat opened as steward use it in this project on this machine",
    );
    // A grant, told apart from Keep blocked at a glance, as the Notice's is (ADR 0097 §6).
    expect(screen.getByRole("button", { name: "Allow steward to use this vault" })).toHaveAttribute(
      "data-variant",
      "grants",
    );
    await userEvent.type(
      screen.getByRole("textbox", { name: /Why you keep it blocked/ }),
      "ask devops instead",
    );
    await userEvent.click(screen.getByRole("button", { name: "Keep blocked" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "keep_vault_blocked",
        args: { plane: PLANE, session: 6, vault: "devops", reason: "ask devops instead" },
      }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Allow steward to use this vault" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "allow_refused_vault",
        args: { plane: PLANE, session: 6, vault: "devops" },
      }),
    );
  });

  it("says the source's own sentence when it refuses, and lists the ask still", async () => {
    core({ answer_ask: new Error("This ask was answered elsewhere.") });
    const { props } = draw([permission(3, "late", ["steward 3"])]);
    await userEvent.click(screen.getByRole("button", { name: "Deny" }));
    expect(await screen.findByText("This ask was answered elsewhere.")).toBeTruthy();
    expect(props.onAnswered).not.toHaveBeenCalled();
  });

  it("draws a dispatch grant as its own Notice, brief and all, and allows it by its digest", async () => {
    let held = [HELD];
    const calls = core({
      dispatch_grants_needed: () => held,
      allow_dispatch: () => {
        held = [];
        return { said: "Allowed for this chat." };
      },
    });
    draw([DISPATCH]);
    // What the Allow is bound to is on screen before it: the brief as the chat wrote it.
    expect(await screen.findByText("Check why the prod deploy is red.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Allow for this chat" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "allow_dispatch",
        args: { plane: PLANE, id: 7, level: "chat", also: [], shown: "s0" },
      }),
    );
  });

  it("clears the dispatch's Notice on its chat's pane when it is answered here, and the other way", async () => {
    let held = [HELD];
    const calls = core({
      dispatch_grants_needed: () => held,
      allow_dispatch: () => {
        held = [];
        return { said: "Allowed for this chat." };
      },
      keep_dispatch_blocked: () => {
        held = [];
        return true;
      },
    });
    const props = { plane: PLANE, onGo: vi.fn(), onLeave: vi.fn() };
    const both = (asks: readonly Shown[]) => (
      <>
        <section aria-label="pane">
          <DispatchGrantNotice plane={PLANE} session={4} asks={asks} />
        </section>
        <Inbox {...props} asks={asks} />
      </>
    );
    const { rerender } = render(both([DISPATCH]));
    openEveryAnswer();
    const pane = screen.getByRole("region", { name: "pane" });
    const inbox = screen.getByRole("region", { name: "Inbox" });
    await within(pane).findByText("Check why the prod deploy is red.");
    await within(inbox).findByText("Check why the prod deploy is red.");

    // An Allow on the row as it is drawn waits for it to settle (#1695): nothing is sent.
    await userEvent.click(within(inbox).getByRole("button", { name: "Allow for this chat" }));
    expect(within(inbox).getByText(MOVED_JUST_NOW)).toBeTruthy();
    expect(calls.filter((one) => one.cmd === "allow_dispatch")).toEqual([]);
    read();
    await userEvent.click(within(inbox).getByRole("button", { name: "Allow for this chat" }));

    // Both are drawn from the one list the core holds: the pane's question is gone with it.
    await waitFor(() =>
      expect(within(pane).queryByText("Check why the prod deploy is red.")).toBeNull(),
    );
    rerender(both([]));
    // And the Inbox keeps what it answered.
    expect(within(inbox).getByText(NOTHING_WAITS)).toBeTruthy();
    const recent = within(inbox).getByRole("region", { name: "Recently answered" });
    // With the words of the way out that was pressed.
    expect(within(recent).getByText("Allow for this chat")).toBeTruthy();
  });

  it("holds a dispatch's Allow from the keyboard until the row settles, as from the pointer", async () => {
    let held = [HELD];
    const calls = core({
      dispatch_grants_needed: () => held,
      allow_dispatch: () => {
        held = [];
        return { said: "Allowed for this chat." };
      },
    });
    render(<Inbox plane={PLANE} onGo={vi.fn()} onLeave={vi.fn()} asks={[DISPATCH]} />);
    openEveryAnswer();
    const inbox = screen.getByRole("region", { name: "Inbox" });
    await within(inbox).findByText("Check why the prod deploy is red.");
    const allow = within(inbox).getByRole("button", { name: "Allow for this chat" });
    allow.focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard(" ");
    expect(within(inbox).getByText(MOVED_JUST_NOW)).toBeTruthy();
    expect(calls.filter((one) => one.cmd === "allow_dispatch")).toEqual([]);
    read();
    allow.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(calls.filter((one) => one.cmd === "allow_dispatch")).toHaveLength(1),
    );
  });

  it("gives a chat waiting on a reply a box, and sends what is typed as the person's message", async () => {
    const calls = core({ asks_waiting: { asks: [QUESTION] } });
    draw([QUESTION]);
    await userEvent.type(
      screen.getByRole("textbox", { name: "Reply to steward 6" }),
      "Yes, ship it",
    );
    await userEvent.click(screen.getByRole("button", { name: /^Send reply to / }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "send_input",
        args: { plane: PLANE, session: 6, text: replyBytes("Yes, ship it") },
      }),
    );
    expect((screen.getByRole("textbox") as HTMLInputElement).value).toBe("");
  });

  it("says why a chat waits where it asked nothing, and offers it no reply box", () => {
    core();
    draw([QUESTION], { whyOf: (session) => (session === 6 ? "deep failed" : undefined) });
    expect(screen.getByText("deep failed")).toBeTruthy();
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.getByRole("button", { name: "Go to chat steward 6" })).toBeTruthy();
  });

  it("shows what a chat waiting on a reply said, whole, and its waiting line once", () => {
    core();
    const said = "I checked both branches.\nWhich should I use, main or dev?";
    draw([{ ...QUESTION, last_message: said }]);

    const card = screen.getByRole("row", {
      name: "Waiting on your reply",
      description: /I checked both branches\.\s*Which should I use, main or dev\?/,
    });
    // Its line break is kept, as a chat's text is drawn (#5214).
    const words = within(card).getByText(/I checked both branches/);
    expect(words.querySelector("br")).not.toBeNull();
    expect(words.textContent).toContain("Which should I use, main or dev?");
    expect(words.className).not.toContain("inbox-clamped");
    expect(within(card).getAllByText("Waiting on your reply")).toHaveLength(1);
    expect(within(card).getByRole("textbox", { name: "Reply to steward 6" })).toBeTruthy();
  });

  it("draws what a chat said as its markdown, and never loads a picture it names (#5214)", () => {
    core();
    draw([
      {
        ...QUESTION,
        last_message:
          "Done:\n\n- **tests** pass\n- see [the run](https://ci.example/1)\n\n![graph](https://x.example/g.png)",
      },
    ]);

    const card = screen.getByRole("row", { name: "Waiting on your reply" });
    expect(within(card).getByText("tests").tagName).toBe("STRONG");
    expect(within(card).getByRole("link", { name: "the run" })).toBeTruthy();
    expect(within(card).getByText("(ci.example)")).toBeTruthy();
    expect(card.querySelector("img, [src]")).toBeNull();
    expect(within(card).getByText("graph")).toBeTruthy();
  });

  it("shows a long ask's three lines and Show all · N lines, reached by → before its links (#5649, #3123)", async () => {
    core();
    const long = Array.from({ length: 9 }, (_, at) => `Line ${at + 1}`).join("\n");
    draw([{ ...QUESTION, last_message: long }], { onIgnore: vi.fn() });

    const show = screen.getByRole("button", { name: "Show all · 9 lines" });
    expect(show).toHaveAttribute("aria-expanded", "false");
    // Folded at three of its lines: the rest is still the page's, for a screen reader.
    const body = document.getElementById(show.getAttribute("aria-controls") ?? "") as HTMLElement;
    expect(body).toHaveAttribute("data-folded", "true");
    expect(body).toHaveAttribute("data-fold-at", "3");
    expect(drawnWith(body, "max-block-size")).toBe("3lh");
    expect(body).toHaveTextContent("Line 9");

    // Ruling B (#3123): the row's own controls are reached by →, in their order.
    await userEvent.tab();
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(show);
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Show less" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    expect(body).toHaveAttribute("data-folded", "false");
    // Its links: Answer, open here, reading Cancel (#5651), then Go to chat.
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Cancel answering steward 6" }),
    );
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(
      screen.getByRole("button", { name: "Go to chat steward 6" }),
    );
    // Then the chat's own Snooze and Stop (#6013), and its reply.
    await userEvent.keyboard("{ArrowRight}{ArrowRight}{ArrowRight}");
    expect(document.activeElement).toBe(
      screen.getByRole("textbox", { name: "Reply to steward 6" }),
    );
  });

  it("draws three lines of an ask whole, with no Show all (#5649)", () => {
    core();
    draw([{ ...QUESTION, last_message: "One\nTwo\nThree" }]);
    expect(screen.queryByRole("button", { name: /^Show all/ })).toBeNull();
  });

  it("is a row of Asks, not a card: its title and age, its links, its reply, a × in the age's place (#5649)", () => {
    core();
    const ignored = vi.fn();
    draw([{ ...QUESTION, last_message: "Which branch?" }], { onIgnore: ignored });

    const row = screen.getByRole("row", { name: "Waiting on your reply" });
    const part = (name: string) =>
      row.querySelector(`[data-scope="message"][data-part="${name}"]`) as HTMLElement;
    expect(row).toHaveAttribute("data-scope", "message");
    expect(row).toHaveAttribute("data-variant", "waiting");
    expect(row.closest('[data-scope="card"]')).toBeNull();
    expect(document.querySelector('[data-scope="card"]')).toBeNull();
    expect(drawnWith(row, "border")).toBe("0");
    expect(drawnWith(row, "background-color")).toBe("transparent");
    expect(part("title")).toHaveTextContent("steward 6");
    expect(part("meta")).toHaveTextContent("Waiting on your reply");
    // What it waits on is the family's own part, drawn in the waiting colour by its variant.
    expect(part("state")).toHaveTextContent("Waiting on your reply");
    // Go to chat, a quiet link among its links; the queue's Ignore, its ×.
    expect(
      within(part("links")).getByRole("button", { name: "Go to chat steward 6" }),
    ).toHaveAttribute("data-variant", "quiet-link");
    expect(
      within(part("dismiss")).getByRole("button", { name: "Ignore steward 6 until it asks again" }),
    ).toBeTruthy();
    expect(row).toHaveAttribute("data-dismiss");
    // The reply is answered in the row, under its links: Send its one button.
    const strip = part("form").querySelector(
      '[data-scope="textarea"][data-foot-strip]',
    ) as HTMLElement;
    expect(within(strip).getByRole("button", { name: /^Send reply to / })).toBeTruthy();
    expect(row.querySelectorAll('[data-scope="button"][data-variant="primary"]')).toHaveLength(0);
  });

  it("presses Ignore from the row's ×", async () => {
    vi.useFakeTimers({
      shouldAdvanceTime: true,
      toFake: ["Date", "performance", "setTimeout", "clearTimeout"],
    });
    core();
    const ignored = vi.fn();
    draw([{ ...QUESTION, last_message: "Which branch?" }], { onIgnore: ignored });
    await userEvent.click(
      screen.getByRole("button", { name: "Ignore steward 6 until it asks again" }),
    );
    // Held for its Undo first (story 54).
    act(() => vi.advanceTimersByTime(UNDO_MS + 1));
    expect(ignored).toHaveBeenCalledWith(6);
  });

  it("says once that a chat waiting on a reply has no message to show", () => {
    core();
    draw([QUESTION]);
    expect(screen.getAllByText(NO_MESSAGE)).toHaveLength(1);
    expect(screen.getAllByText("Waiting on your reply")).toHaveLength(1);
  });

  it("keeps what a chat said under the reason it also waits for", () => {
    core();
    draw([{ ...QUESTION, last_message: "Which branch?" }], {
      whyOf: (session) => (session === 6 ? "its report has nowhere to go" : undefined),
      asked: (session) => session === 6,
    });
    expect(screen.getByText("its report has nowhere to go")).toBeTruthy();
    expect(screen.getByText("Which branch?")).toBeTruthy();
    // Heard on the card: a screen reader on it goes on to the box from there, and hears why the
    // row stands where it does (#6006).
    expect(
      screen.getByRole("row", {
        name: "its report has nowhere to go",
        description: "Waiting on your reply Which branch? Waiting under a minute",
      }),
    ).toBeTruthy();
  });

  it("reaches a reply box from its row with one Tab and →, past its head, the message and its links (#3123)", async () => {
    core();
    draw([{ ...QUESTION, last_message: "Which branch?" }]);
    await userEvent.tab();
    const row = askRows()[0];
    expect(document.activeElement).toBe(row);
    // Its links first: Cancel, as its Answer is open (#5651), Go to chat, Snooze and Stop
    // (#6013).
    await userEvent.keyboard("{ArrowRight}{ArrowRight}{ArrowRight}{ArrowRight}{ArrowRight}");
    expect(document.activeElement).toBe(
      screen.getByRole("textbox", { name: "Reply to steward 6" }),
    );
    // In the box ← is its caret's: Esc gives the keyboard back to the row.
    await userEvent.keyboard("{ArrowLeft}");
    expect(document.activeElement).toBe(
      screen.getByRole("textbox", { name: "Reply to steward 6" }),
    );
    await userEvent.keyboard("{Escape}");
    expect(document.activeElement).toBe(row);
    await userEvent.tab({ shift: true });
    expect(row.contains(document.activeElement)).toBe(false);
  });

  it("says once under the reason it also waits for that it has no message to show", () => {
    core();
    draw([QUESTION], {
      whyOf: (session) => (session === 6 ? "its report has nowhere to go" : undefined),
      asked: (session) => session === 6,
    });
    expect(screen.getByText("its report has nowhere to go")).toBeTruthy();
    expect(screen.getAllByText(NO_MESSAGE)).toHaveLength(1);
  });

  it("shows no message on a chat that asked nothing, whose card is its reason", () => {
    core();
    draw([{ ...QUESTION, last_message: "All done." }], {
      whyOf: (session) => (session === 6 ? "deep failed" : undefined),
    });
    expect(screen.queryByText("All done.")).toBeNull();
    expect(screen.queryByText(NO_MESSAGE)).toBeNull();
  });

  it("sends nothing for an empty reply: its send is inert, and Enter in it sends nothing", async () => {
    const calls = core({ asks_waiting: { asks: [QUESTION] } });
    draw([QUESTION]);
    const send = screen.getByRole("button", { name: /^Send reply to / });
    expect(send).toHaveAttribute("aria-disabled", "true");
    expect(send).toHaveAttribute("data-variant", "quiet");
    await userEvent.click(send);
    await userEvent.type(screen.getByRole("textbox", { name: "Reply to steward 6" }), "   {Enter}");
    expect(calls.map((one) => one.cmd)).not.toContain("asks_waiting");
    expect(calls.map((one) => one.cmd)).not.toContain("send_input");
  });

  it("keeps the reply strip at the card's foot, one line at rest, two holding the caret, its hint only then (#5214)", async () => {
    core();
    draw([{ ...QUESTION, last_message: "Which branch?" }]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" });
    const strip = box.closest("[data-foot-strip]") as HTMLElement;
    expect(box).toHaveAttribute("placeholder", "Reply to steward 6…");
    expect(strip).toHaveAttribute("data-rows", "1");
    const hint = within(strip).getByText(REPLY_HINT);
    expect(hint).not.toHaveAttribute("data-shown");
    // Heard as the box's description, whether or not it is seen.
    expect(box).toHaveAccessibleDescription(REPLY_HINT);

    act(() => box.focus());
    expect(strip).toHaveAttribute("data-rows", "2");
    expect(hint).toHaveAttribute("data-shown");

    act(() => box.blur());
    expect(strip).toHaveAttribute("data-rows", "1");
    expect(hint).not.toHaveAttribute("data-shown");
  });

  it("sends on Enter, and starts a new line on Shift+Enter, growing to four lines (#5214)", async () => {
    const calls = core({ asks_waiting: { asks: [QUESTION] } });
    draw([QUESTION]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" });
    const strip = box.closest("[data-foot-strip]") as HTMLElement;
    await userEvent.type(box, "one{Shift>}{Enter}{/Shift}two{Shift>}{Enter}{/Shift}three");
    expect((box as HTMLTextAreaElement).value).toBe("one\ntwo\nthree");
    expect(strip).toHaveAttribute("data-rows", "3");
    expect(calls.map((one) => one.cmd)).not.toContain("send_input");
    expect(screen.getByRole("button", { name: /^Send reply to / })).toHaveAttribute(
      "data-variant",
      "primary",
    );
    await userEvent.type(box, "{Shift>}{Enter}{/Shift}four{Shift>}{Enter}{/Shift}five");
    expect(strip).toHaveAttribute("data-rows", "4");

    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "send_input",
        args: { plane: PLANE, session: 6, text: replyBytes("one\ntwo\nthree\nfour\nfive") },
      }),
    );
    await waitFor(() => expect((box as HTMLTextAreaElement).value).toBe(""));
  });

  it("leaves the reply for its row on Esc, keeping what was typed (#5214, #3123)", async () => {
    core();
    const { props } = draw([QUESTION]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" });
    await userEvent.type(box, "half a thought");
    await userEvent.keyboard("{Escape}");
    expect(document.activeElement).toBe(askRows()[0]);
    expect((box as HTMLTextAreaElement).value).toBe("half a thought");
    expect(props.onLeave).not.toHaveBeenCalled();
  });

  it("keeps ↑ and ↓ between a reply's lines, and leaves it for the row above from its first line (#5214, #3123)", async () => {
    core();
    draw([permission(3, "01J0A", ["steward 3"]), QUESTION]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" }) as HTMLTextAreaElement;
    await userEvent.type(box, "abc{Shift>}{Enter}{/Shift}de");
    expect(box.value).toBe("abc\nde");
    // The browser moves the caret between its lines; the test's document lays out none, so the
    // caret is put on each line by hand, and only who keeps the key is read.
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement).toBe(box);
    act(() => box.setSelectionRange(1, 1));
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(box);
    await userEvent.keyboard("{Home}");
    expect(box.selectionStart).toBe(0);
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement).toBe(askRows()[0]);
  });

  it("names a prompt waiting in a harness's terminal, with only the chat's own actions", () => {
    core();
    draw([TERMINAL]);
    expect(screen.getByText("Waiting in its terminal: a permission prompt")).toBeTruthy();
    expect(screen.getAllByRole("button").map((one) => one.textContent)).toEqual([
      "Go to chat",
      "Snooze",
      "Stop",
    ]);
  });
});

describe("the train 43 review (#1700)", () => {
  it("sends no reply when the chat no longer waits on one, and says so", async () => {
    // The chat moved on between the last read and the press: its Enter would land on whatever
    // is in front, so the asks are read again first.
    const calls = core({ asks_waiting: { asks: [] } });
    draw([QUESTION]);
    await userEvent.type(screen.getByRole("textbox", { name: "Reply to steward 6" }), "Yes");
    await userEvent.click(screen.getByRole("button", { name: /^Send reply to / }));

    expect(await screen.findByText(MOVED_ON)).toBeTruthy();
    expect(calls.map((one) => one.cmd)).not.toContain("send_input");
    // What was typed is kept, to be sent in the chat itself.
    expect((screen.getByRole("textbox") as HTMLInputElement).value).toBe("Yes");
  });

  it("keeps Home and End in the reply box: they move its cursor, not the list", async () => {
    core();
    draw([permission(3, "01J0A", ["steward 3"]), QUESTION]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" });
    await userEvent.type(box, "abc");

    await userEvent.keyboard("{Home}X");
    expect(box).toHaveFocus();
    expect((box as HTMLInputElement).value).toBe("Xabc");
    await userEvent.keyboard("{End}Y");
    expect((box as HTMLInputElement).value).toBe("XabcY");
  });

  it("offers the reply box to a chat waiting on a reply that also has a reason, beside it", () => {
    core();
    draw([QUESTION], {
      whyOf: (session) => (session === 6 ? "its report has nowhere to go" : undefined),
      asked: (session) => session === 6,
    });

    expect(screen.getByText("its report has nowhere to go")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Reply to steward 6" })).toBeTruthy();
  });

  it("keeps the keyboard in the list after an answer takes its ask away", async () => {
    core();
    const first = permission(3, "01J0A", ["steward 3"]);
    const second = permission(4, "01J0B", ["steward 4"], "Run cargo build");
    const { again } = draw([first, second]);
    const allow = within(chatGroup("steward 3")).getByRole("button", {
      name: "Allow",
    });
    await userEvent.click(allow);
    // Pressed and busy, it keeps the keyboard: a disabled button would drop it to the page.
    expect(allow).toHaveFocus();

    again([second]);

    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement?.closest(".inbox-list")).not.toBeNull();
  });
});

describe("the keyboard after an answer (#1700)", () => {
  it("is never taken back for a press on nothing, while what it was on is still drawn", () => {
    core();
    const first = permission(3, "01J0A", ["steward 3"]);
    const second = permission(4, "01J0B", ["steward 4"], "Run cargo build");
    const { again } = draw([first, second]);
    const allow = within(chatGroup("steward 3")).getByRole("button", {
      name: "Allow",
    });
    allow.focus();
    act(() => allow.blur());

    again([first, second, permission(5, "01J0C", ["steward 5"], "Run cargo fmt")]);

    expect(document.activeElement).toBe(document.body);
  });

  it("keeps the keyboard in the reply box once Send reply is pressed", async () => {
    // Send reply is disabled while it sends and once the box is empty: the keyboard goes back
    // to the box rather than to the page.
    const calls = core({ asks_waiting: { asks: [QUESTION] } });
    draw([QUESTION]);
    const box = screen.getByRole("textbox", { name: "Reply to steward 6" });
    await userEvent.type(box, "Yes");
    await userEvent.click(screen.getByRole("button", { name: /^Send reply to / }));

    await waitFor(() => expect(calls.map((one) => one.cmd)).toContain("send_input"));
    expect(box).toHaveFocus();
  });

  it("says so and sends nothing where the asks could not be read before a reply", async () => {
    const calls = core({ asks_waiting: new Error("the project is not open") });
    draw([QUESTION]);
    await userEvent.type(screen.getByRole("textbox", { name: "Reply to steward 6" }), "Yes");
    await userEvent.click(screen.getByRole("button", { name: /^Send reply to / }));

    expect(await screen.findByText(NOT_CHECKED)).toBeTruthy();
    expect(calls.map((one) => one.cmd)).not.toContain("send_input");
  });
});

describe("the project's Notices (#1695)", () => {
  const line = (cause: string, words: string) => (
    <Notice cause={cause} onDismiss={() => undefined}>
      {words}
    </Notice>
  );

  it("lists them after the asks and before the updates, each with its ways out", () => {
    core();
    draw([permission(3, "01J0A", ["steward 3"])], {
      notices: <>{line("pin-dormant:able", "able is gone, kept dormant")}</>,
      updates: {
        rows: [
          {
            update: {
              key: "task:1",
              kind: "task-done",
              at: 1,
              session: 3,
              chain: ["steward 3"],
              says: "deep: done",
              read: false,
            },
            dismiss: vi.fn(),
          },
        ],
        onMarkAllRead: vi.fn(),
        onDismissAll: vi.fn(),
      },
    });

    expect(chats()).toEqual(["steward 3", NOTICES, UPDATES]);
    const notices = screen.getByRole("region", { name: NOTICES });
    expect(within(notices).getByText("able is gone, kept dormant")).toBeTruthy();
    expect(within(notices).getByRole("button", { name: "Dismiss" })).toBeTruthy();
  });

  it("says nothing of Notices while there are none, and counts the ones it lists", () => {
    core();
    const onNotices = vi.fn();
    const { props } = draw([], { notices: <></>, onNotices });

    expect(screen.queryByRole("region", { name: NOTICES })).toBeNull();
    expect(onNotices).toHaveBeenLastCalledWith(0);
    cleanup();

    render(
      <Inbox
        {...props}
        notices={<>{line("pin-dormant:able", "able is gone")}</>}
        onNotices={onNotices}
      />,
    );
    expect(screen.getByRole("region", { name: NOTICES })).toBeTruthy();
    expect(onNotices).toHaveBeenLastCalledWith(1);
  });
});

describe("what was allowed lately, in an empty Inbox (D-1700-7)", () => {
  it("lists the grants of the last day the sources keep, read-only, under what was answered here", async () => {
    core({
      sandbox_grants: [
        {
          id: "g1",
          what: "host",
          target: "api.example.com",
          persona: null,
          level: "you",
          by: null,
          at: Math.floor(Date.now() / 1000) - 600,
          chat: "steward 3",
          locked: null,
          waiting: null,
          for_no_persona: false,
          expected: false,
        },
      ],
      dispatch_grants: { grants: [], all_locked: null, locked_pairs: [], locked_by: null },
    });
    draw([]);
    const allowed = await screen.findByRole("region", { name: ALLOWED_LATELY });
    expect(within(allowed).getByText("Reach api.example.com")).toBeTruthy();
    expect(within(allowed).getByText("for you on this machine")).toBeTruthy();
    // Read-only: revoked where the grants are listed whole.
    expect(within(allowed).queryAllByRole("button")).toEqual([]);
  });

  it("lists a Keep blocked the person answered beside what was allowed (#1700)", async () => {
    core({
      sandbox_grants: [],
      dispatch_grants: { grants: [], all_locked: null, locked_pairs: [], locked_by: null },
      sandbox_kept_blocked: [
        { target: "pypi.org:443", chat: "steward 3", at: Math.floor(Date.now() / 1000) - 60 },
      ],
    });
    draw([]);
    const allowed = await screen.findByRole("region", { name: ALLOWED_LATELY });
    expect(within(allowed).getByText("Kept pypi.org:443 blocked")).toBeTruthy();
    expect(within(allowed).getByText("for that chat")).toBeTruthy();
    expect(within(allowed).queryAllByRole("button")).toEqual([]);
  });

  it("reads no grants while something waits", async () => {
    const calls = core();
    draw([permission(3, "a1", ["steward 3"])]);
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(calls.some(({ cmd }) => cmd === "sandbox_grants")).toBe(false);
  });
});

describe("the window's own lines, with a project in front (D-LB-1)", () => {
  it("gives the window a place at the top of the Notices, shown while it lists any", () => {
    core();
    let place: HTMLDivElement | null = null;
    const at = (element: HTMLDivElement | null) => {
      place = element;
    };
    const { rerender, props } = draw([], { windowLines: { at, count: 0 } });
    // Nothing listed yet: the section is there and hidden, so it is no region a reader meets.
    expect(screen.queryByRole("region", { name: NOTICES })).toBeNull();
    const notices = document.querySelector<HTMLElement>("section.inbox-notices") as HTMLElement;
    expect(notices.hidden).toBe(true);
    expect(place).not.toBeNull();
    expect(notices.contains(place)).toBe(true);

    // The window lists a line there: the section is drawn, and the line is in it.
    rerender(<Inbox {...props} windowLines={{ at, count: 1 }} />);
    expect(screen.getByRole("region", { name: NOTICES }).hidden).toBe(false);
    // Its title heads it, with Dismiss all beside it where the view offers one (#5650).
    expect(
      (
        screen.getByRole("region", { name: NOTICES }).firstElementChild
          ?.firstElementChild as HTMLElement
      ).tagName,
    ).toBe("H3");
  });
});

describe("a Notice that grants something waits to settle (#1695)", () => {
  const granting = (onPress: () => void) => (
    <Notice
      cause="sandbox-hosts:persona:devops"
      fixes={[{ label: "Allow devops's hosts", onPress }]}
      onDismiss={() => undefined}
    >
      devops reaches 2 hosts
    </Notice>
  );

  it("does nothing on a press as it is drawn, says why, and acts once the person has read it", async () => {
    core();
    const allowed = vi.fn();
    render(
      <Inbox
        plane={PLANE}
        asks={[]}
        onGo={vi.fn()}
        onLeave={vi.fn()}
        notices={granting(allowed)}
      />,
    );
    const notices = screen.getByRole("region", { name: NOTICES });
    await userEvent.click(within(notices).getByRole("button", { name: "Allow devops's hosts" }));
    expect(allowed).not.toHaveBeenCalled();
    expect(within(notices).getByText(NOTICE_MOVED_JUST_NOW)).toBeTruthy();
    read();
    await userEvent.click(within(notices).getByRole("button", { name: "Allow devops's hosts" }));
    expect(allowed).toHaveBeenCalledOnce();
  });

  it("holds a press from the keyboard as it holds one from the pointer", async () => {
    core();
    const allowed = vi.fn();
    render(
      <Inbox
        plane={PLANE}
        asks={[]}
        onGo={vi.fn()}
        onLeave={vi.fn()}
        notices={granting(allowed)}
      />,
    );
    const notices = screen.getByRole("region", { name: NOTICES });
    const allow = within(notices).getByRole("button", { name: "Allow devops's hosts" });
    allow.focus();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard(" ");
    expect(allowed).not.toHaveBeenCalled();
    expect(within(notices).getByText(NOTICE_MOVED_JUST_NOW)).toBeTruthy();
    read();
    await userEvent.keyboard("{Enter}");
    expect(allowed).toHaveBeenCalledOnce();
  });

  it("leaves a Notice that grants nothing to answer at once", async () => {
    core();
    const fixed = vi.fn();
    render(
      <Inbox
        plane={PLANE}
        asks={[]}
        onGo={vi.fn()}
        onLeave={vi.fn()}
        notices={
          <Notice cause="pin-dormant:able" fixes={[{ label: "Forget", onPress: fixed }]}>
            able is gone
          </Notice>
        }
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Forget" }));
    expect(fixed).toHaveBeenCalledOnce();
  });
});

describe("ignoring a chat that waits on a reply", () => {
  // An Ignore is held for its Undo (story 54): the clock that takes the Undo away is the test's.
  beforeEach(() => {
    vi.useFakeTimers({
      shouldAdvanceTime: true,
      toFake: ["Date", "performance", "setTimeout", "clearTimeout"],
    });
  });

  it("offers the queue's own Ignore on a chat waiting on a reply, and on nothing that asks a decision", async () => {
    core();
    const ignored: number[] = [];
    draw([QUESTION, TERMINAL, permission(3, "p", ["steward 3"])], {
      onIgnore: (session) => ignored.push(session),
    });
    const ignores = screen.getAllByRole("button", { name: /^Ignore .+ until it asks again$/ });
    // A question and a prompt in its terminal: the chat asks again at its next stop. A
    // permission is a decision, and is never put away unanswered.
    expect(ignores.map((one) => one.getAttribute("aria-label"))).toEqual([
      "Ignore steward 6 until it asks again",
      "Ignore steward 8 until it asks again",
    ]);
    await userEvent.click(ignores[0]);
    act(() => vi.advanceTimersByTime(UNDO_MS + 1));
    expect(ignored).toEqual([6]);
  });

  describe("with its Undo (story 54)", () => {
    const press = () => userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });

    it("takes the ask away at once and stands an Undo, ignoring nothing yet", async () => {
      core();
      const ignored = vi.fn();
      draw([QUESTION, TERMINAL], { onIgnore: ignored });
      await press().click(
        screen.getByRole("button", { name: "Ignore steward 6 until it asks again" }),
      );
      expect(chats()).toEqual(["steward 8"]);
      expect(screen.getByText("Ignored steward 6.")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
      expect(ignored).not.toHaveBeenCalled();
    });

    it("brings the ask back on Undo, and never ignores it", async () => {
      core();
      const ignored = vi.fn();
      draw([QUESTION, TERMINAL], { onIgnore: ignored });
      await press().click(
        screen.getByRole("button", { name: "Ignore steward 6 until it asks again" }),
      );
      await press().click(screen.getByRole("button", { name: "Undo" }));
      expect(chats()).toEqual(["steward 6", "steward 8"]);
      act(() => vi.advanceTimersByTime(UNDO_MS + 1));
      expect(ignored).not.toHaveBeenCalled();
      expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
    });

    it("ignores the chat once the Undo goes", async () => {
      core();
      const ignored = vi.fn();
      draw([QUESTION, TERMINAL], { onIgnore: ignored });
      await press().click(
        screen.getByRole("button", { name: "Ignore steward 6 until it asks again" }),
      );
      act(() => vi.advanceTimersByTime(UNDO_MS + 1));
      expect(ignored).toHaveBeenCalledExactlyOnceWith(6);
      expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
    });
  });
});

describe("updates, after the asks (#1693)", () => {
  const update = (key: string, at: number, more: Partial<InboxUpdate> = {}): InboxUpdate => ({
    key,
    kind: "task-done",
    at,
    session: 3,
    chain: ["steward 3"],
    says: `${key}: done`,
    read: false,
    ...more,
  });
  const rows = (list: InboxUpdate[], more: Partial<UpdateRow> = {}): UpdateRow[] =>
    list.map((one) => ({ update: one, dismiss: vi.fn(), ...more }));
  const updates = (list: UpdateRow[]): Updates => ({
    rows: list,
    onMarkAllRead: vi.fn(),
    onDismissAll: vi.fn(),
  });

  it("lists them after the asks, in the order given, newest first, each with its kind and words", () => {
    core();
    draw([permission(3, "a1", ["steward 3"])], {
      updates: updates(
        rows([
          update("task:b", 2_000, { kind: "task-failed", says: "drill: failed" }),
          update("doctor:git:fail", 1_000, { kind: "doctor", chain: [], says: "git: no identity" }),
        ]),
      ),
    });
    const list = screen.getByRole("region", { name: UPDATES });
    // After the asks: the ask's group comes first in the list.
    expect(chats()).toEqual(["steward 3", UPDATES]);
    expect(rowsIn(list).map((row) => row.getAttribute("data-kind"))).toEqual([
      "task-failed",
      "doctor",
    ]);
    // Whose it is for its title, what happened under it; named by both, as its line said them.
    const failed = within(list).getByRole("row", { name: "steward 3: drill: failed" });
    expect(within(failed).getByText("steward 3")).toBeTruthy();
    expect(within(failed).getByText("drill: failed")).toBeTruthy();
    expect(within(list).getByText("git: no identity")).toBeTruthy();
    expect(within(list).getAllByText(/Task failed|Doctor/).length).toBe(2);
  });

  it("draws an update's words as text, never as a control", () => {
    core();
    draw([], {
      updates: updates(rows([update("x", 1, { says: "<button>Allow</button>" })])),
    });
    expect(screen.getByRole("row", { name: "steward 3: <button>Allow</button>" })).toBeTruthy();
    expect(screen.getByText("<button>Allow</button>")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Allow" })).toBeNull();
  });

  it("stands under the empty Inbox's sentence: an update is nothing that waits", () => {
    core();
    draw([], { updates: updates(rows([update("task:a", 1)])) });
    expect(screen.getByText(NOTHING_WAITS)).toBeTruthy();
    expect(screen.getByRole("region", { name: UPDATES })).toBeTruthy();
  });

  it("marks every update read and dismisses every one, and answers no ask doing either", async () => {
    const calls = core();
    const these = updates(rows([update("task:a", 1)]));
    draw([permission(3, "a1", ["steward 3"])], { updates: these });
    await userEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    await userEvent.click(screen.getByRole("button", { name: "Dismiss all" }));
    expect(these.onMarkAllRead).toHaveBeenCalledOnce();
    expect(these.onDismissAll).toHaveBeenCalledOnce();
    // No ask was answered in bulk: nothing went to any source.
    expect(calls.filter((one) => one.cmd === "answer_ask")).toEqual([]);
    expect(screen.getByRole("button", { name: "Allow" })).toBeTruthy();
  });

  it("offers Mark all read only while something is unread", () => {
    core();
    draw([], { updates: updates(rows([update("task:a", 1, { read: true })])) });
    expect(screen.getByRole("button", { name: "Mark all read" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.queryByText(/· new/)).toBeNull();
  });

  it("says nothing of updates while there are none", () => {
    core();
    draw([], { updates: updates([]) });
    expect(screen.queryByRole("region", { name: UPDATES })).toBeNull();
    expect(screen.queryByRole("button", { name: "Dismiss all" })).toBeNull();
  });

  it("dismisses one, goes to its chat, and presses a source's own answers", async () => {
    core();
    const go = vi.fn();
    const never = vi.fn();
    const [row] = rows([update("away:steward#devops#", 1, { kind: "refused-away", chain: [] })], {
      go,
      more: "devops works with its own access.",
      answers: [
        {
          label: "Never for this pair",
          name: "Never for this pair: steward",
          title: "",
          press: never,
        },
      ],
    });
    draw([], { updates: updates([row]) });
    expect(screen.getByText("devops works with its own access.")).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Never for this pair: steward" }));
    await userEvent.click(screen.getByRole("button", { name: /^Go to chat/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Dismiss: / }));
    expect(never).toHaveBeenCalledOnce();
    expect(go).toHaveBeenCalledOnce();
    expect(row.dismiss).toHaveBeenCalledOnce();
  });

  it("draws an away refusal's Allow from now on as a grant and Never for this pair plain (ADR 0097 §6)", () => {
    core();
    const [row] = rows([update("away:steward#devops#", 1, { kind: "refused-away", chain: [] })], {
      answers: [
        {
          label: "Never for this pair",
          name: "Never for this pair: steward",
          title: "",
          press: vi.fn(),
        },
        {
          label: "Allow from now on",
          name: "Allow from now on: steward to devops",
          title: "",
          allows: true,
          press: vi.fn(),
        },
      ],
    });
    draw([], { updates: updates([row]) });
    const allow = screen.getByRole("button", { name: "Allow from now on: steward to devops" });
    const never = screen.getByRole("button", { name: "Never for this pair: steward" });
    expect(allow).toHaveAttribute("data-variant", "grants");
    expect(allow).toHaveClass("inbox-answer", "allows");
    expect(allow.querySelector('[data-part="icon"] svg.lucide-lock-open')).toHaveAttribute(
      "aria-hidden",
      "true",
    );
    expect(never).not.toHaveAttribute("data-variant", "grants");
    expect(never).not.toHaveAttribute("data-variant", "primary");
  });

  it("is reached by Tab from the asks, its two buttons first, then its own list, and Enter presses one (#3123)", async () => {
    core();
    const these = updates(rows([update("task:a", 1)]));
    draw([permission(3, "a1", ["steward 3"])], { updates: these });
    const ask = askRows()[0];
    act(() => ask.focus());
    // Ruling B: the asks are one list and the updates another, each one Tab stop; ↓ from the
    // last ask stays on it. The updates' two buttons stand between them.
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(ask);
    await userEvent.tab();
    expect(document.activeElement?.textContent).toBe("Mark all read");
    await userEvent.tab();
    expect(document.activeElement?.textContent).toBe(DISMISS_ALL);
    await userEvent.tab();
    expect(document.activeElement).toBe(updateRows()[0]);
    await userEvent.tab({ shift: true });
    await userEvent.keyboard("{Enter}");
    expect(these.onDismissAll).toHaveBeenCalledOnce();
  });
});

describe("going to the chat", () => {
  it("has Go to chat on every ask, a task's too, which goes to the chat that asked", async () => {
    core({ dispatch_grants_needed: [HELD] });
    const task = permission(9, "t1", ["steward 3", "#3046 drill"]);
    const { props } = draw([task, HOST, DISPATCH, QUESTION, TERMINAL]);
    const goes = screen.getAllByRole("button", { name: /^Go to chat / });
    expect(goes).toHaveLength(5);
    await userEvent.click(
      screen.getByRole("button", { name: "Go to chat steward 3 › #3046 drill" }),
    );
    expect(props.onGo).toHaveBeenCalledWith(9);
  });
});

describe("the keyboard (I-11)", () => {
  it("moves with ↑ and ↓ between the asks, with → and ← through an ask's buttons, and Enter presses the one focused (#3123)", async () => {
    const calls = core();
    draw([permission(3, "k1", ["steward 3"]), permission(5, "k2", ["steward 5"], "Run ls")]);
    const [first, second] = askRows();
    act(() => first.focus());
    // Ruling B: ↓ and ↑ move between the rows, never into one.
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(second);
    await userEvent.keyboard("{ArrowUp}");
    expect(document.activeElement).toBe(first);
    // → walks the row's own controls in their order: a decision's answers on its row, then Go to
    // chat (#5998).
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Allow");
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Deny");
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Go to chat");
    // Then the chat's own Snooze and Stop (#6013).
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Snooze");
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Stop");
    // From a button, ↓ goes to the row below, as from the row.
    await userEvent.keyboard("{ArrowDown}");
    expect(second.contains(document.activeElement)).toBe(true);
    await userEvent.keyboard("{ArrowUp}");
    expect(first.contains(document.activeElement)).toBe(true);
    act(() => within(first).getByRole("button", { name: "Deny" }).focus());
    await userEvent.keyboard("{ArrowLeft}{Enter}");
    await waitFor(() =>
      expect(calls.find((one) => one.cmd === "answer_ask")?.args).toMatchObject({
        ask: "k1",
        option: "allow",
      }),
    );
  });

  it("is one Tab stop, on the first ask, and Home and End go to the first and last ask (#3123)", async () => {
    core();
    // Answers closed: a fresh list, whose one Tab stop is its first row until the keyboard has
    // been in another.
    draw(
      [permission(3, "h1", ["steward 3"]), permission(5, "h2", ["steward 5"], "Run ls")],
      {},
      { closed: true },
    );
    const [first, second] = askRows();
    await userEvent.tab();
    expect(document.activeElement).toBe(first);
    await userEvent.tab();
    expect(screen.getByRole("grid", { name: ASKS }).contains(document.activeElement)).toBe(false);
    await userEvent.tab({ shift: true });
    expect(document.activeElement).toBe(first);
    // Ruling B: the ends are the rows, not the last row's last button.
    await userEvent.keyboard("{End}");
    expect(document.activeElement).toBe(second);
    await userEvent.keyboard("{Home}");
    expect(document.activeElement).toBe(first);
  });

  it("leaves on Escape, for the chat in front", async () => {
    core();
    const { props } = draw([permission(3, "e1", ["steward 3"])]);
    act(() => askRows()[0].focus());
    await userEvent.keyboard("{Escape}");
    expect(props.onLeave).toHaveBeenCalledOnce();
  });

  it("answers nothing on a single letter, wherever the keyboard is", async () => {
    const calls = core();
    draw([permission(3, "l1", ["steward 3"]), HOST]);
    for (const row of askRows()) {
      act(() => row.focus());
      await userEvent.keyboard("aydnk1 ");
    }
    act(() => screen.getAllByRole("button", { name: "Allow" })[0].focus());
    await userEvent.keyboard("ydn");
    // Reads alone: which dispatches wait, and the rules made (#6010).
    expect(
      calls.filter(
        (one) =>
          one.cmd !== "dispatch_grants_needed" && one.cmd !== "rules_made" && !heldActsView(one),
      ),
    ).toEqual([]);
  });
});

describe("where a notification lands (#1694)", () => {
  it("is the chat's group, its first ask given the keyboard, and the list keeps one Tab stop", async () => {
    core();
    draw([
      permission(3, "n1", ["steward 3"]),
      permission(5, "n2", ["steward 5"], "Run ls"),
      permission(5, "n3", ["steward 5"], "Run pwd"),
    ]);
    act(() => {
      expect(landOnGroup(5)).toBe(true);
    });
    const group = chatGroup("steward 5");
    expect(document.activeElement).toBe(rowsIn(group)[0]);
    // From there the keys go on as from any ask: → to its answers on its row (#5998); ↓ to the
    // ask below (#3123).
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement?.textContent).toBe("Allow");
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(rowsIn(group)[1]);
  });

  it("is nowhere for a chat with nothing left in the Inbox", () => {
    core();
    draw([permission(3, "n1", ["steward 3"])]);
    expect(landOnGroup(9)).toBe(false);
  });
});

describe("the bytes a reply is typed as", () => {
  it("are one paste and Enter, with nothing typed able to end the paste early", () => {
    expect(replyBytes("yes")).toBe("\u001b[200~yes\u001b[201~\r");
    expect(replyBytes("go\u001b[201~\rrm -rf /")).toBe("\u001b[200~go[201~\nrm -rf /\u001b[201~\r");
    expect(replyBytes("  ")).toBeUndefined();
  });
});

describe("an Allow waits for its row to settle (#1695)", () => {
  it("allows nothing pressed just after the ask was drawn, says so, and allows once it was read", async () => {
    const calls = core();
    render(
      <Inbox
        plane={PLANE}
        asks={[permission(3, "01J0A", ["steward 3"])]}
        onGo={vi.fn()}
        onLeave={vi.fn()}
      />,
    );
    openEveryAnswer();
    await userEvent.click(screen.getByRole("button", { name: "Allow" }));
    expect(screen.getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);
    expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(false);

    read();
    await userEvent.click(screen.getByRole("button", { name: "Allow" }));
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(true));
  });

  it("allows nothing pressed just after Other scopes… opened, though the ask was read long before (#5998)", async () => {
    const calls = core();
    const ask = permission(3, "01J0A", ["steward 3"]);
    draw([
      { ...ask, options: [...ask.options, { id: "always", label: "Allow always", allows: true }] },
    ]);
    // Read long ago; Other scopes… opens the wider grants under the line, and a press on its
    // heels must allow nothing.
    act(() => screen.getByRole("button", { name: "Other scopes…" }).focus());
    await userEvent.keyboard("{Enter}");
    act(() => screen.getByRole("button", { name: "Allow always" }).focus());
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);
    expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(false);

    read();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(true));
  });

  it("allows nothing on a row an ask joining above it just moved", async () => {
    const calls = core();
    const first = permission(3, "01J0A", ["steward 3"]);
    const later = permission(4, "01J0B", ["steward 4"], "Run cargo build");
    const { rerender, props } = draw([first, later]);
    // The chat above asks a second thing: its group grows, and steward 4's row moves down
    // under the pointer, with no time to read it.
    rerender(
      <Inbox
        {...props}
        asks={[first, permission(3, "01J0C", ["steward 3"], "Run cargo fmt"), later]}
      />,
    );
    const group = chatGroup("steward 4");
    await userEvent.click(within(group).getByRole("button", { name: "Allow" }));
    expect(within(group).getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);
    expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(false);
  });

  it("allows nothing on an ask whose words changed under the pointer, though it kept its place", async () => {
    const calls = core();
    const { rerender, props } = draw([HOST]);
    // The same ask, under the same key, now saying something else: read anew before an Allow.
    rerender(
      <Inbox
        {...props}
        asks={[{ ...HOST, says: "A connection to api.example.com waits on your answer" }]}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Allow for this chat" }));
    expect(screen.getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);
    expect(calls.some(({ cmd }) => cmd === "allow_sandbox_block")).toBe(false);
  });

  it("never holds a Deny: only what allows waits", async () => {
    const calls = core();
    render(
      <Inbox
        plane={PLANE}
        asks={[permission(3, "01J0A", ["steward 3"])]}
        onGo={vi.fn()}
        onLeave={vi.fn()}
      />,
    );
    openEveryAnswer();
    await userEvent.click(screen.getByRole("button", { name: "Deny" }));
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "answer_ask")).toBe(true));
  });
});

describe("what the hand's list named, listed in the Inbox (#1695)", () => {
  const away: Needing = {
    plane: "/home/dev/ops",
    project: "ops",
    session: 7,
    name: "steward 7",
    workspace: "infra",
    go: {
      id: "needs.show:7",
      title: "Show steward 7",
      available: true,
      reason: "",
      does: { verb: "showChat", session: 7 },
      name: "steward 7",
    },
    ignore: {
      id: "needs.ignore:7",
      title: "Ignore steward 7 until it asks again",
      available: true,
      reason: "",
      does: { verb: "ignoreNeedsYou", session: 7 },
      name: "steward 7",
    },
  };
  const shell: Quiet = { name: "shell 2", project: "plane", plane: PLANE, session: 2 };
  const codex: Quiet = { name: "codex 4", project: "ops", plane: "/home/dev/ops", session: 4 };
  const elsewhere = (over: Partial<Elsewhere> = {}): Elsewhere => ({
    asking: [],
    quiet: [],
    onPress: vi.fn(),
    ...over,
  });

  it("lists no chat waiting in another project, whose own Asks answers it (ADR 0121, amended 2026-11-12)", () => {
    core();
    draw([permission(3, "01J0A", ["steward 3"])], { elsewhere: elsewhere({ asking: [away] }) });
    expect(chats()).toEqual(["steward 3"]);
  });

  it("is empty while a chat waits only in another project", () => {
    core();
    draw([], { elsewhere: elsewhere({ asking: [away] }) });
    expect(screen.getByText(NOTHING_WAITS)).toBeTruthy();
    expect(chatGroupOrNone("steward 7")).toBeNull();
  });

  it("names each chat that cannot say it waits as a Notice, in this project and in any other, with Go to chat", async () => {
    core();
    const onNotices = vi.fn();
    const there = elsewhere({ quiet: [shell, codex] });
    draw([], { elsewhere: there, notices: <></>, onNotices });

    // Never "nothing" over a chat purlis cannot see.
    expect(screen.queryByText(NOTHING_WAITS)).toBeNull();
    expect(
      screen.getByText("Nothing has asked for you, but 2 chats can't tell purlis they're waiting"),
    ).toBeTruthy();
    const notices = screen.getByRole("region", { name: NOTICES });
    // This project's own is named alone; another project's says which.
    expect(notices.querySelector("[data-cause='chat-quiet:/home/dev/plane#2']")).toHaveTextContent(
      "shell 2 can't tell purlis it's waiting.",
    );
    expect(notices.querySelector("[data-cause='chat-quiet:/home/dev/ops#4']")).toHaveTextContent(
      "codex 4 in ops can't tell purlis it's waiting.",
    );
    // The faint hand stands for them; the status line does not count them a second time.
    expect(onNotices).toHaveBeenLastCalledWith(0);

    const codexNotice = notices.querySelector<HTMLElement>(
      "[data-cause='chat-quiet:/home/dev/ops#4']",
    );
    await userEvent.click(
      within(codexNotice as HTMLElement).getByRole("button", { name: "Go to chat" }),
    );
    expect(there.onPress).toHaveBeenLastCalledWith(
      "/home/dev/ops",
      expect.objectContaining({ does: { verb: "showChat", session: 4 } }),
    );
  });

  it("draws no line for another project with something waiting, whose tab and Asks say it", () => {
    core();
    draw([permission(3, "01J0A", ["steward 3"])], {
      elsewhere: elsewhere({
        waitingHere: [
          { plane: PLANE, project: "plane", count: 1 },
          { plane: "/home/dev/ops", project: "ops", count: 2 },
        ],
      }),
    });
    expect(chatGroupOrNone("Other projects in this window")).toBeNull();
    expect(chats()).toEqual(["steward 3"]);
  });

  it("draws the Notices while it lists only what the status line leaves out", () => {
    core();
    draw([], {
      notices: (
        <Notice cause="doctor-finding:hooks" onDismiss={() => undefined}>
          hooks are not installed
        </Notice>
      ),
      onNotices: vi.fn(),
    });
    expect(
      within(screen.getByRole("region", { name: NOTICES })).getByText("hooks are not installed"),
    ).toBeTruthy();
  });
});

describe("an ask to let a chat push a branch (#10508)", () => {
  const push = (session: number, branch: string): Shown => ({
    session,
    ask: `let-chat-push:${session}:github.com|41|${branch}`,
    says: `${branch} in acme/app is not a branch this chat made through purlis.`,
    options: [
      { id: "press", label: "Allow", allows: true },
      { id: "keep-blocked", label: "Keep blocked", allows: false },
    ],
    source: "let-chat-push",
    chain: [`steward ${session}`],
    answer: {
      via: "let-chat-push",
      chat: `chat-${session}`,
      host: "github.com",
      repo: "acme/app",
      repo_id: "41",
      branch,
    },
  });

  it("leaves the list once it went unanswered, and the others stay", () => {
    core();
    const { again } = draw([push(4, "theirs"), push(5, "other")]);
    expect(chats()).toEqual(["steward 4", "steward 5"]);

    again([push(5, "other")]);

    expect(chats()).toEqual(["steward 5"]);
    expect(screen.queryByText(/^theirs in acme\/app/)).toBeNull();
  });

  it("raised before a restart, is listed at its own age and answered under the chat's number now", async () => {
    const calls = core({ allow_chat_push: "4".repeat(40) });
    const threeHoursAgo = Math.floor(Date.now() / 1000) - 3 * 60 * 60;
    draw([{ ...push(9, "theirs"), since: threeHoursAgo }]);
    const group = within(chatGroup("steward 9"));
    expect(group.getByText(/^Waiting 3 h/)).toBeTruthy();

    await userEvent.click(group.getByRole("button", { name: "Allow" }));

    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "allow_chat_push",
        args: {
          plane: PLANE,
          session: 9,
          chat: "chat-9",
          host: "github.com",
          repo: "acme/app",
          repoId: "41",
          branch: "theirs",
        },
      }),
    );
  });
});

describe("a folder's ask in the Inbox (#1986)", () => {
  const FOLDER: Shown = {
    session: 3,
    ask: "block:3:write:outside:/work/notes",
    says: "The sandbox refused a write in /work/notes",
    options: [
      { id: "chat", label: "Allow for this chat", allows: true },
      { id: "keep", label: "Keep blocked", allows: false },
    ],
    source: "sandbox-write",
    chain: ["steward 3"],
    answer: {
      via: "sandbox-block",
      shown: { operation: "write", kind: "outside", what: "write", target: "/work/notes" },
    },
  };

  it("says before its Allow which chat restarts and what will stop", async () => {
    core({ what_a_restart_ends: { listening: [{ program: "node", port: 5173 }], others: 0 } });
    draw([FOLDER]);

    await waitFor(() =>
      expect(
        screen.getByText(/^Allowing restarts steward 3 /, { selector: "p" }),
      ).toHaveTextContent(
        "Allowing restarts steward 3 on its conversation at its next pause between turns; its node on port 5173 will stop.",
      ),
    );
  });

  it("says nothing of a restart for a host's ask", () => {
    const calls = core();
    draw([HOST]);
    expect(screen.queryByText(/^Allowing restarts/)).toBeNull();
    expect(calls.map((one) => one.cmd)).not.toContain("what_a_restart_ends");
  });
});

describe("a secret fill (#5115)", () => {
  it("draws the key, its vault, the site large and the field's label before its Allow", () => {
    core();
    const fill: Shown = {
      session: 7,
      ask: "secret-fill:1",
      says: "Wants to put dash-api-key from vault qa into a field on dash.example.test",
      options: [
        { id: "once", label: "Allow once", allows: true, preselected: null },
        { id: "keep", label: "Keep blocked", allows: false, preselected: null },
      ],
      source: "secret-fill",
      chain: ["steward 7"],
      answer: { via: "secret-fill", id: 1, shown: "digest" },
      fill: {
        key: "dash-api-key",
        vault: "qa",
        site: "dash.example.test",
        page: "https://dash.example.test/settings",
        label: "API key",
        browser: "b1",
        warnings: [],
        card: false,
        multi_line: false,
        vault_too: false,
        code: false,
      },
    };
    draw([fill]);
    expect(screen.getByTestId("fill-site-site")).toHaveTextContent("dash.example.test");
    expect(screen.getByTestId("fill-site")).toHaveTextContent("labels API key");
    expect(screen.getByRole("button", { name: "Allow once" })).toBeInTheDocument();
  });

  it("as a vault use, asks once more before it fills, and only that Allow answers (#6178)", async () => {
    const calls = core();
    const confirm = "Allow handing dash-api-key to a field on dash.example.test?";
    draw([
      {
        session: 7,
        ask: "secret-fill:1",
        says: "Wants to put dash-api-key from vault qa into a field on dash.example.test",
        options: [
          { id: "once", label: "Allow once", allows: true, preselected: null },
          { id: "keep", label: "Keep blocked", allows: false, preselected: null },
        ],
        source: "secret-fill",
        chain: ["steward 7"],
        answer: { via: "secret-fill", id: 1, shown: "digest" },
        risk: {
          class: "vault-use",
          why: "Hands dash-api-key from vault qa to a field on dash.example.test",
          confirm,
        },
      },
    ]);
    read();
    await userEvent.click(screen.getByRole("button", { name: "Allow once" }));
    const again = screen.getByRole("group", { name: confirm });
    expect(calls.some(({ cmd }) => cmd === "answer_secret_fill")).toBe(false);

    // The question just drawn is read before its Allow acts (ADR 0097).
    read();
    await userEvent.click(within(again).getByRole("button", { name: "Allow once" }));
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "answer_secret_fill")).toBe(true));
  });

  it("as a run with values, asks once more with the words its pressed button said (#6178)", async () => {
    const calls = core();
    const confirm = "Allow handing STRIPE_API_KEY to curl?";
    draw([
      {
        ...runAsk(),
        risk: {
          class: "vault-use",
          why: "Hands STRIPE_API_KEY from vault team to curl",
          confirm,
        },
      },
    ]);
    read();
    await userEvent.type(screen.getByLabelText("Value of STRIPE_API_KEY"), "s3cret");
    await userEvent.click(screen.getByRole("button", { name: "Fill and allow once" }));
    const again = screen.getByRole("group", { name: confirm });
    expect(within(again).queryByRole("button", { name: "Allow once" })).toBeNull();
    expect(calls.some(({ cmd }) => cmd === "answer_run_grant")).toBe(false);

    read();
    await userEvent.click(within(again).getByRole("button", { name: "Fill and allow once" }));
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "answer_run_grant")).toBe(true));
  });
});

describe("a secret ask's Remember (#5240)", () => {
  const ask = (remember: boolean): Shown => ({
    session: 7,
    ask: "secret:3",
    says: "Needs STRIPE_KEY (not declared by this persona) from devops's vault team",
    options: [
      { id: "fill", label: "Fill", allows: true, preselected: null },
      { id: "keep", label: "Not now", allows: false, preselected: null },
    ],
    source: "secret",
    chain: ["steward 7"],
    answer: { via: "secret", id: 3 },
    secret: {
      persona: "devops",
      vault: "team",
      key: "STRIPE_KEY",
      declared: false,
      waiting: 1,
      remember: remember
        ? {
            file: "personas/devops/persona.md",
            need: true,
            purpose: "charge https://shop.example/",
            vault: null,
          }
        : null,
    },
  });
  const REMEMBER = { name: "Remember this need for the persona" };
  const fill = async (user: ReturnType<typeof userEvent.setup>) => {
    read();
    await user.type(screen.getByLabelText("Value of STRIPE_KEY"), "s3cret");
    await user.click(screen.getByRole("button", { name: "Fill" }));
  };
  const answered = (asked: { cmd: string; args: unknown }[]) =>
    asked.find((one) => one.cmd === "answer_secret_ask")?.args;

  it("fills and remembers nothing, unticked", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const asked = core();
    draw([ask(true)]);
    await fill(user);
    await waitFor(() =>
      expect(answered(asked)).toEqual({
        plane: PLANE,
        id: 3,
        value: "s3cret",
        vault: null,
        key: null,
        remember: null,
      }),
    );
  });

  it("sends the purpose as the person edited it, ticked", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const asked = core();
    draw([ask(true)]);
    await user.click(screen.getByRole("checkbox", REMEMBER));
    const purpose = screen.getByRole("textbox", { name: "What STRIPE_KEY is for" });
    expect(purpose).toHaveValue("charge https://shop.example/");
    await user.clear(purpose);
    await user.type(purpose, "test cards");
    await fill(user);
    await waitFor(() =>
      expect(answered(asked)).toMatchObject({ value: "s3cret", remember: "test cards" }),
    );
  });

  it("asks for a purpose before it fills, ticked with none, and keeps the value typed", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const asked = core();
    draw([ask(true)]);
    await user.click(screen.getByRole("checkbox", REMEMBER));
    await user.clear(screen.getByRole("textbox", { name: "What STRIPE_KEY is for" }));
    await fill(user);
    expect(await screen.findByText(/Say what STRIPE_KEY is for/)).toBeInTheDocument();
    expect(answered(asked)).toBeUndefined();
    expect(screen.getByLabelText("Value of STRIPE_KEY")).toHaveValue("s3cret");
  });

  it("sends no purpose on Not now, even ticked", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const asked = core();
    draw([ask(true)]);
    await user.click(screen.getByRole("checkbox", REMEMBER));
    read();
    await user.click(screen.getByRole("button", { name: "Not now" }));
    await waitFor(() =>
      expect(answered(asked)).toEqual({
        plane: PLANE,
        id: 3,
        value: null,
        vault: null,
        key: null,
        remember: null,
      }),
    );
  });
});

describe("a half-written reply is never lost (#11265)", () => {
  const TASKS_QUESTION: Shown = {
    session: 9,
    ask: "task-question:9:4",
    says: "Which host?",
    options: [],
    source: "task-question",
    chain: ["steward 6", "check prod"],
    answer: { via: "task-question", why: "passed-on", from: "steward 6", note: "Your call." },
  };
  const replyBox = (who = "steward 6") => screen.getByRole("textbox", { name: `Reply to ${who}` });
  const sent = (calls: { cmd: string; args: Record<string, unknown> }[]) =>
    calls.filter((one) => one.cmd === "send_input").map((one) => one.args.text);

  it("stays, says why and can be copied, once its ask is gone", async () => {
    const calls = core({ asks_waiting: { asks: [QUESTION] } });
    // Set up first, so there is a clipboard to watch however few tests ran before this one.
    const person = userEvent.setup();
    const { again } = draw([QUESTION]);
    await person.type(replyBox(), "Yes, but");
    again([]);

    const box = replyBox();
    expect(box).toHaveValue("Yes, but");
    expect(box).toHaveAttribute("readonly");
    expect(box).toHaveFocus();
    expect(screen.getByText(GONE_REPLY)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Send reply to / })).toBeNull();
    await person.keyboard("{Enter}");
    expect(sent(calls)).toEqual([]);

    const copy = vi.spyOn(navigator.clipboard, "writeText");
    await person.click(screen.getByRole("button", { name: "Copy" }));
    expect(copy).toHaveBeenCalledWith("Yes, but");
  });

  it("goes when it is thrown away", async () => {
    core();
    const { again } = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes, but");
    again([]);

    await userEvent.click(screen.getByRole("button", { name: "Discard" }));

    await waitFor(() => expect(screen.queryByRole("textbox")).toBeNull());
    expect(screen.getByText(NOTHING_WAITS)).toBeTruthy();
  });

  it("never goes to the chat's next message, which has a box of its own", async () => {
    const first = { ...QUESTION, last_message: "Ship it?" };
    const next = { ...QUESTION, last_message: "Delete it?" };
    const calls = core({ asks_waiting: { asks: [next] } });
    const { again } = draw([first]);
    await userEvent.type(replyBox(), "Yes");
    again([next]);

    const boxes = screen.getAllByRole("textbox", { name: "Reply to steward 6" });
    expect(boxes.map((box) => (box as HTMLTextAreaElement).value).sort()).toEqual(["", "Yes"]);
    await userEvent.type(boxes.find((box) => !box.hasAttribute("readonly")) as HTMLElement, "No");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(sent(calls)).toEqual([replyBytes("No")]));
  });

  it("is not sent to a newer message the list has not drawn yet", async () => {
    const calls = core({
      asks_waiting: { asks: [{ ...QUESTION, last_message: "Delete it?" }] },
    });
    draw([{ ...QUESTION, last_message: "Ship it?" }]);
    await userEvent.type(replyBox(), "Yes{Enter}");

    expect(await screen.findByText(MOVED_ON)).toBeTruthy();
    expect(sent(calls)).toEqual([]);
    expect(replyBox()).toHaveValue("Yes");
  });

  it("never goes to a later turn's wait, though the chat says the same words", async () => {
    const first = { ...QUESTION, turn: 1, last_message: "Done. Anything else?" };
    const later = { ...first, turn: 2 };
    const calls = core({ asks_waiting: { asks: [later] } });
    const { again } = draw([first]);
    await userEvent.type(replyBox(), "Yes");
    again([later]);

    const boxes = screen.getAllByRole("textbox", { name: "Reply to steward 6" });
    expect(boxes.map((box) => (box as HTMLTextAreaElement).value).sort()).toEqual(["", "Yes"]);
    await userEvent.type(
      boxes.find((box) => !box.hasAttribute("readonly")) as HTMLElement,
      "No{Enter}",
    );
    await waitFor(() => expect(sent(calls)).toEqual([replyBytes("No")]));
  });

  it("is not sent to a later turn the list has not drawn yet", async () => {
    const calls = core({ asks_waiting: { asks: [{ ...QUESTION, turn: 2 }] } });
    draw([{ ...QUESTION, turn: 1 }]);
    await userEvent.type(replyBox(), "Yes{Enter}");

    expect(await screen.findByText(MOVED_ON)).toBeTruthy();
    expect(sent(calls)).toEqual([]);
  });

  it("keeps the words and the reason after a refused send", async () => {
    core({ asks_waiting: { asks: [] } });
    const { again } = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await screen.findByText(MOVED_ON);
    again([]);

    expect(replyBox()).toHaveValue("Yes");
    expect(screen.getByText(MOVED_ON)).toBeTruthy();
  });

  /** Closes the row's Answer and opens it again: its form is drawn anew. */
  const reopenAnswer = async (who = "steward 6") => {
    await userEvent.click(screen.getByRole("button", { name: `Cancel answering ${who}` }));
    expect(screen.queryByRole("textbox")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: `Answer ${who}` }));
  };

  it("is not sent twice by closing and opening its Answer while it is on its way", async () => {
    let arrive = () => {};
    const calls = core({
      asks_waiting: { asks: [QUESTION] },
      send_input: () => new Promise<null>((done) => (arrive = () => done(null))),
    });
    draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await waitFor(() => expect(sent(calls)).toEqual([replyBytes("Yes")]));

    await reopenAnswer();
    await userEvent.type(replyBox(), "{Enter}");
    await act(async () => arrive());

    expect(sent(calls)).toEqual([replyBytes("Yes")]);
    expect(replyBox()).toHaveValue("");
  });

  it("keeps the reason of a refused send when its Answer is opened again", async () => {
    core({ asks_waiting: { asks: [] } });
    draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await screen.findByText(MOVED_ON);

    await reopenAnswer();

    expect(screen.getByText(MOVED_ON)).toBeTruthy();
    expect(replyBox()).toHaveValue("Yes");
  });

  it("does both for an answer to a task's question too", async () => {
    let refuse = () => {};
    const calls = core({
      task_question: { number: 4, question: "Which host?" },
      answer_task_question: () =>
        new Promise<null>((_, no) => (refuse = () => no("The task has its answer."))),
    });
    draw([TASKS_QUESTION]);
    await userEvent.type(await screen.findByRole("textbox"), "prod{Enter}");

    await reopenAnswer("steward 6 › check prod");
    await userEvent.type(await screen.findByRole("textbox"), "{Enter}");
    expect(calls.filter((one) => one.cmd === "answer_task_question")).toHaveLength(1);
    await act(async () => refuse());
    await reopenAnswer("steward 6 › check prod");

    expect(await screen.findByText("The task has its answer.")).toBeTruthy();
    expect(screen.getByRole("textbox")).toHaveValue("prod");
  });

  it("is still there after the project's view went and came back", async () => {
    core();
    const first = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes, but");
    first.unmount();

    draw([QUESTION]);

    expect(replyBox()).toHaveValue("Yes, but");
  });

  it("is kept where its ask went while the view was gone", async () => {
    core();
    const first = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes, but");
    first.unmount();

    draw([]);

    expect(replyBox()).toHaveValue("Yes, but");
    expect(screen.getByText(GONE_REPLY)).toBeTruthy();
  });

  it("stays where its ask was among the others", async () => {
    core();
    const other = { ...QUESTION, session: 7, ask: "question:7", chain: ["steward 7"] };
    const { again } = draw([QUESTION, other]);
    expect(chats()).toEqual(["steward 6", "steward 7"]);
    await userEvent.type(replyBox(), "Yes, but");

    again([other]);

    expect(chats()).toEqual(["steward 6", "steward 7"]);
  });

  /** Half an answer written, the view gone, and the question closed by the time it is back. */
  const keptAnswer = async (later: Record<string, unknown>) => {
    core({ task_question: { number: 4, question: "Which host?" } });
    const first = draw([TASKS_QUESTION]);
    await userEvent.type(await screen.findByRole("textbox"), "prod, but");
    first.unmount();
    const calls = core(later);
    draw([]);
    await act(async () => {});
    return calls;
  };

  it("says its question is closed, whatever reading the task's question answers", async () => {
    await keptAnswer({ task_question: new Error("No task asks that now.") });

    expect(screen.getByText(CLOSED_QUESTION)).toBeTruthy();
    expect(screen.queryByText("No task asks that now.")).toBeNull();
  });

  it("takes no focus and sends nothing on Enter, as an answer to a closed question", async () => {
    const calls = await keptAnswer({ task_question: { number: 5, question: "Which port?" } });
    const box = screen.getByRole("textbox");
    expect(box).not.toHaveFocus();

    await userEvent.type(box, "{Enter}");

    expect(calls.filter((one) => one.cmd === "answer_task_question")).toEqual([]);
  });

  it("says what its Copy did, and that it failed where it did", async () => {
    core();
    const person = userEvent.setup();
    const { again } = draw([QUESTION]);
    await person.type(replyBox(), "Yes, but");
    again([]);

    await person.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByText(COPIED, { exact: false })).toBeTruthy();

    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValueOnce(new Error("refused"));
    await person.click(screen.getByRole("button", { name: "Copy" }));
    expect(await screen.findByText(NOT_COPIED, { exact: false })).toBeTruthy();
  });

  it("forgets why a send was refused once its box is emptied", async () => {
    core({ asks_waiting: { asks: [] } });
    const { again } = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await screen.findByText(MOVED_ON);
    await userEvent.clear(replyBox());
    again([]);
    again([QUESTION]);

    expect(screen.queryByText(MOVED_ON)).toBeNull();
  });

  it("keeps no reason for a box emptied while its send was on the way", async () => {
    let answer = () => {};
    core({
      asks_waiting: () => new Promise((done) => (answer = () => done({ asks: [] }))),
    });
    const { again } = draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await userEvent.clear(replyBox());
    await act(async () => answer());
    again([]);
    again([QUESTION]);

    expect(screen.queryByText(MOVED_ON)).toBeNull();
  });

  it("keeps what was typed while a reply was being sent", async () => {
    let arrive = () => {};
    const calls = core({
      asks_waiting: { asks: [QUESTION] },
      send_input: () => new Promise<null>((done) => (arrive = () => done(null))),
    });
    draw([QUESTION]);
    await userEvent.type(replyBox(), "Yes{Enter}");
    await waitFor(() => expect(sent(calls)).toEqual([replyBytes("Yes")]));
    await userEvent.type(replyBox(), " and tag it");
    await act(async () => arrive());

    expect(replyBox()).toHaveValue("and tag it");
  });

  it("keeps a half-written answer to a task's question that has closed", async () => {
    core({ task_question: { number: 4, question: "Which host?" } });
    const { again } = draw([TASKS_QUESTION]);
    await userEvent.type(await screen.findByRole("textbox"), "prod, but");
    again([]);

    expect(screen.getByRole("textbox")).toHaveValue("prod, but");
    expect(screen.getByText(CLOSED_QUESTION)).toBeTruthy();
    expect(screen.queryByRole("button", { name: /^Send answer to / })).toBeNull();
  });

  const snoozingOf = (snoozed: readonly Shown[]) => ({
    snoozed,
    snooze: vi.fn(() => Promise.resolve(undefined)),
    wake: vi.fn(() => Promise.resolve(undefined)),
  });

  it("is no ask to Snooze all", async () => {
    core();
    const snoozing = snoozingOf([]);
    const other = permission(3, "a1", ["steward 3"]);
    const { again } = draw([QUESTION, other], { snoozing });
    await userEvent.type(replyBox(), "Yes, but");
    again([other]);

    await userEvent.click(screen.getByRole("button", { name: "Snooze all" }));
    expect(screen.getByText(/^Snooze 1 ask\?/)).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Snooze all" }));

    expect(snoozing.snooze).toHaveBeenCalledWith([{ session: 3, asks: ["a1"] }], null);
  });

  it("is listed in every scope, since no count leads to it", async () => {
    core();
    const askedBy = () => undefined;
    const { props, rerender } = draw([QUESTION], {
      askedBy,
      chat: { session: 6, name: "steward 6", tasks: 0 },
    });
    await userEvent.type(replyBox(), "Yes, but");

    rerender(<Inbox {...props} asks={[]} chat={{ session: 3, name: "steward 3", tasks: 0 }} />);

    expect(replyBox()).toHaveValue("Yes, but");
  });

  it("comes back into its box after its ask was snoozed", async () => {
    core();
    const { props, rerender } = draw([QUESTION], { snoozing: snoozingOf([]) });
    await userEvent.type(replyBox(), "Yes, but");

    rerender(<Inbox {...props} asks={[]} snoozing={snoozingOf([QUESTION])} />);
    expect(screen.queryByRole("textbox")).toBeNull();
    rerender(<Inbox {...props} asks={[QUESTION]} />);
    openEveryAnswer();

    expect(replyBox()).toHaveValue("Yes, but");
    expect(replyBox()).not.toHaveAttribute("readonly");
  });

  it("keeps all of a box that was written afresh while its reply was being sent", async () => {
    let arrive = () => {};
    const calls = core({
      asks_waiting: { asks: [QUESTION] },
      send_input: () => new Promise<null>((done) => (arrive = () => done(null))),
    });
    draw([QUESTION]);
    await userEvent.type(replyBox(), "ok{Enter}");
    await waitFor(() => expect(sent(calls)).toEqual([replyBytes("ok")]));
    await userEvent.clear(replyBox());
    await userEvent.type(replyBox(), "okay, and tag it");
    await act(async () => arrive());

    expect(replyBox()).toHaveValue("okay, and tag it");
  });
});
