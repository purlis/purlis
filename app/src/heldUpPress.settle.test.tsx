// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { ChatBlocked, ChatFromBefore, PassOnShown, PlaneId } from "./bindings";
import { HeldActAsks } from "./HeldActAsks";
import { TAG } from "./HeldActAsks.fixtures";
import { Notice, NoticeList } from "./Notice";
import { NoticeWayGuard, SETTLE_MS, useNoticeSettle } from "./noticeSettle";
import { PassOnNotice } from "./PassOnNotice";
import { AskPage } from "./phone/AskPage";
import { INSTALL, sampleUnlock } from "./phone/sample";
import { movesCalmly, pressMadeAt } from "./pressMadeAt.testkit";
import { WATCH } from "./projectPolicy.fixture";
import { forgetPolicies } from "./projectPolicy";
import { SandboxBlockNotice } from "./SandboxBlockNotice";
import { olderChats } from "./settings/olderChats";
import { PolicyStanding } from "./settings/policy";
import type { TaskBlockGroup } from "./taskAsks";
import { TaskBlocksNotice } from "./TaskBlocksNotice";
import { askOfBlock } from "./test-asks";
import { RaisedAlert } from "./ui/dialog/RaisedAlert";

/**
 * **A settle guard counts from when the hand made the press** (#11194, ADR 0097): on a page that
 * is busy, a press waits in the browser's queue, and that wait is no time its answer stood. Every
 * guard is the real one, each in the place that asks it: a row, the Notices', each Notice's own,
 * a dialog, Settings and a phone. A held merge's is in `MergeHoldNotice.test.tsx`.
 */

const PLANE = "/home/dev/plane" as PlaneId;

/** What counts, counts at once: a wait that would only end in a failure is short. */
const SOON = { timeout: 1_000 };

/** What each press that counted did. */
let done: string[] = [];
/** What the core answers, by command. */
let answers: Record<string, () => unknown> = {};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
  vi.advanceTimersByTime(10_000);
  // The events' clock is the page's, whatever the test before this one had it be.
  movesCalmly((ms) => vi.advanceTimersByTime(ms));
  done = [];
  answers = {};
  mockIPC((cmd) => answers[cmd]?.() ?? null);
});

afterEach(() => {
  cleanup();
  clearMocks();
  forgetPolicies();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const passes = (ms: number) => act(() => vi.advanceTimersByTime(ms));
const button = (name: string) => screen.findByRole("button", { name });
/** Lets a frame pass: where each answer stands is read in the one after it is drawn. */
const frame = () => act(() => new Promise<void>((done) => setTimeout(done, 40)));
/** Records that the core was asked `cmd`, and answers it `gives`. */
const does = (cmd: string, gives: unknown) => {
  answers[cmd] = () => {
    done.push(cmd);
    return gives;
  };
};

/** The Notices view's list, with the guard it provides. */
function Listed({ children }: { children: ReactNode }) {
  const { at, allows } = useNoticeSettle<HTMLDivElement>("moves");
  return (
    <div ref={at}>
      <NoticeWayGuard value={allows}>
        <NoticeList>{children}</NoticeList>
      </NoticeWayGuard>
    </div>
  );
}

const vaultNotice = (name: string, onPress: () => void) => (
  <Notice
    cause={`vault-refused:7:${name}`}
    label={`Vault ${name}`}
    fixes={[{ label: `Allow ${name}`, onPress, allows: true }]}
  >
    purlis did not open vault {name}.
  </Notice>
);

const HOST: ChatBlocked = {
  plane: PLANE,
  session: 4,
  operation: "connect",
  kind: "host",
  ours: false,
  harness: "claude",
  said: "a connection to a host",
  offer: "host",
  target: "api.example.com",
  route: null,
  levels: ["chat", "you", "project"],
  held: false,
  ruled: null,
};

const TASKS: TaskBlockGroup = {
  key: "host:api.example.com",
  session: 1,
  offer: "host",
  target: "api.example.com",
  said: "a connection to a host",
  levels: ["chat", "you", "project"],
  members: [4, 5].map((session) => ({
    session,
    whose: `task ${session}`,
    block: { ...HOST, session },
  })),
};

const ROOT: PassOnShown = {
  session: 3,
  name: "steward 3",
  persona: "steward",
  state: "asked",
  waiting: [{ id: 1, name: "read the log", brief: "" }],
  held: null,
};

const OLDER: ChatFromBefore = {
  plane: PLANE,
  session: 3,
  chat: "c3",
  name: "Footer links",
  project: "website",
  shown: true,
};

function OlderChats() {
  const { control } = olderChats.useControl();
  return <>{control({ id: "x", labelledBy: "x-label", describedBy: "x-help" })}</>;
}

const IDS = { id: "x", labelledBy: "x-label", describedBy: "x-help" };

function block(over: Partial<ChatBlocked> & { joined?: number }, held = HOST) {
  const one = { ...held, ...over };
  render(
    <SandboxBlockNotice
      block={one}
      asks={askOfBlock(one).map((ask) => ({ ...ask, held_until: null }))}
      more={0}
      onDismiss={vi.fn()}
      onAllowed={vi.fn()}
      onWithoutSandbox={vi.fn()}
    />,
  );
}

/** Each guard: how its answer comes to be drawn just now, and the answer. */
const GUARDS: { guard: string; draws: () => Promise<HTMLElement> }[] = [
  {
    guard: "a row's",
    draws: async () => {
      answers.held_acts_waiting = () => [TAG];
      does("press_held_act", { step: "done", said: "Made it." });
      render(<HeldActAsks plane={PLANE} />);
      return button("Make the tag");
    },
  },
  {
    guard: "the Notices'",
    draws: async () => {
      render(<Listed>{vaultNotice("forge", () => done.push("allowed"))}</Listed>);
      return button("Allow forge");
    },
  },
  {
    guard: "a question for several tasks'",
    draws: async () => {
      does("allow_sandbox_block_for_tasks", { answered: [4, 5], said: "Allowed." });
      render(
        <TaskBlocksNotice
          plane={PLANE}
          group={TASKS}
          asks={TASKS.members.flatMap((one) => askOfBlock(one.block))}
          onAnswered={vi.fn()}
          onKeepBlocked={vi.fn()}
        />,
      );
      return button("Allow for me on this machine");
    },
  },
  {
    guard: "a chat's tasks' start without the sandbox's",
    draws: async () => {
      does("answer_pass_on", "Started.");
      render(<PassOnNotice plane={PLANE} root={ROOT} />);
      fireEvent.click(await button("Run its steward tasks without it…"));
      return button("Run them without the sandbox");
    },
  },
  {
    guard: "a host that joined a block's",
    draws: async () => {
      does("allow_sandbox_block", { said: "Allowed.", live: true });
      block({ joined: performance.now() });
      return button("Allow for me on this machine");
    },
  },
  {
    guard: "the retry an Allow left in its place's",
    draws: async () => {
      answers.allow_sandbox_block = () => ({ said: "Allowed.", live: true });
      does("send_input", null);
      block({ held: true });
      fireEvent.click(await button("Allow for me on this machine"));
      return button("Tell the chat to retry");
    },
  },
  {
    guard: "a raised alert's",
    draws: async () => {
      render(
        <RaisedAlert
          raised
          shows="one"
          title="Policy needs your answer"
          why="Your chats wait."
          cancel={{ children: "Keep my rules", onPress: vi.fn() }}
          main={{ children: "Accept", variant: "grants", onPress: () => void done.push("yes") }}
        />,
      );
      await waitFor(() =>
        expect(screen.getByRole("button", { name: "Keep my rules" })).toHaveFocus(),
      );
      return button("Accept");
    },
  },
  {
    guard: "a new seal key's",
    draws: async () => {
      const state = { ...WATCH, unsealed: true, key_foreign: true };
      answers.project_policy_state = () => state;
      does("accept_project_policy_with_new_key", state);
      render(<PolicyStanding plane={PLANE} ids={IDS} canAccept />);
      return button("Make a new key and accept");
    },
  },
  {
    guard: "an older chat's on phones",
    draws: async () => {
      let shown = true;
      answers.chats_from_before = () => [{ ...OLDER, shown }];
      answers.show_chat_on_phones = () => {
        shown = false;
        return null;
      };
      render(<OlderChats />);
      fireEvent.click(await button("Stop showing: Footer links"));
      const back = await button("Show on phones: Footer links");
      does("show_chat_on_phones", null);
      return back;
    },
  },
  {
    guard: "an ask's on a phone",
    draws: async () => {
      render(
        <AskPage
          ask={INSTALL}
          now={0}
          reached
          back={{ to: "Inbox", go: vi.fn() }}
          act={() => {
            done.push("denied");
            return new Promise(() => {});
          }}
          unlock={sampleUnlock}
        />,
      );
      return button("Deny");
    },
  },
];

describe.each(GUARDS)("$guard settle guard", ({ draws }) => {
  it.each(["pointer", "Enter", " ", "no pointer and no key"] as const)(
    "counts a press by %j from when it was made, not from when the page came to it",
    async (by) => {
      const way = await draws();
      await frame();
      const made = performance.now() + 100;
      // The page is held up for longer than an answer has to stand.
      passes(SETTLE_MS + 500);
      pressMadeAt(way, made, by);
      await act(async () => {});
      expect(done).toEqual([]);

      // It has stood by now: the next press, made now, counts.
      pressMadeAt(way, performance.now(), by);
      await waitFor(() => expect(done).toHaveLength(1), SOON);
    },
  );

  // WebKit's events drift from `performance.now()` on a page open for long (WebKit bug 217099).
  const APART = [
    ["5 ms ahead", 5],
    ["5 s ahead", 5_000],
    ["5 ms behind", -5],
    ["5 s behind", -5_000],
  ] as const;

  it.each(APART)(
    "counts a press on an answer that stood, by the second at the latest, where events are dated %s",
    async (_, ahead) => {
      const way = await draws();
      await frame();
      passes(SETTLE_MS + 500);
      pressMadeAt(way, performance.now() + ahead);
      await act(async () => {});
      if (done.length === 0) {
        passes(SETTLE_MS);
        pressMadeAt(way, performance.now() + ahead);
      }
      await waitFor(() => expect(done).toHaveLength(1), SOON);
    },
  );

  it.each(APART)(
    "counts a held-up press from when it was made where events are dated %s",
    async (_, ahead) => {
      movesCalmly(passes, ahead);
      const way = await draws();
      await frame();
      const made = performance.now() + 100 + ahead;
      passes(SETTLE_MS + 500);
      pressMadeAt(way, made);
      await act(async () => {});
      expect(done).toEqual([]);

      pressMadeAt(way, performance.now() + ahead);
      await waitFor(() => expect(done).toHaveLength(1), SOON);
    },
  );

  it("waits at a press whose event alone says no time, however long its answer stood", async () => {
    const way = await draws();
    await frame();
    passes(SETTLE_MS * 10);
    pressMadeAt(way, 0);
    await act(async () => {});
    expect(done).toEqual([]);

    pressMadeAt(way, performance.now());
    await waitFor(() => expect(done).toHaveLength(1), SOON);
  });

  it("is not opened or held by a step of the wall clock", async () => {
    const way = await draws();
    await frame();
    vi.setSystemTime(Date.now() + 86_400_000);
    pressMadeAt(way, performance.now());
    await act(async () => {});
    expect(done).toEqual([]);

    vi.setSystemTime(Date.now() - 2 * 86_400_000);
    passes(SETTLE_MS + 1);
    pressMadeAt(way, performance.now());
    await waitFor(() => expect(done).toHaveLength(1), SOON);
  });
});

describe("a double press on a page that is held up", () => {
  it("does not make a held act by its second press, drawn where the first was", async () => {
    const asked: unknown[] = [];
    answers.held_acts_waiting = () => [TAG];
    answers.press_held_act = () => {
      asked.push("press");
      return { step: "asks-once-more", shown: TAG, nonce: "one" };
    };
    render(<HeldActAsks plane={PLANE} />);
    const way = await button("Make the tag");
    passes(SETTLE_MS + 1);
    const made = performance.now();
    passes(3_000);
    pressMadeAt(way, made);
    const yes = await button("Yes, make the tag");
    await waitFor(() => expect(yes).not.toHaveAttribute("aria-disabled", "true"));
    // Held up again with the second press in the queue, for longer than an answer has to stand.
    passes(SETTLE_MS + 500);
    pressMadeAt(yes, made + 150);
    await act(async () => {});
    expect(asked).toHaveLength(1);
  });

  it("does not answer the Notice that came where the first was", async () => {
    function Notices() {
      const [at, setAt] = useState(0);
      const name = ["forge", "mail"][at] ?? "none";
      return <Listed>{vaultNotice(name, () => (done.push(name), setAt(at + 1)))}</Listed>;
    }
    render(<Notices />);
    await frame();
    passes(SETTLE_MS + 1);
    const made = performance.now();
    passes(3_000);
    pressMadeAt(await button("Allow forge"), made);
    const next = await button("Allow mail");
    await frame();
    passes(SETTLE_MS + 500);
    pressMadeAt(next, made + 150);
    expect(done).toEqual(["forge"]);
  });

  it("does not answer a dialog whose question changed after the first", async () => {
    function Asked() {
      const [shows, setShows] = useState("one");
      return (
        <RaisedAlert
          raised
          shows={shows}
          title="Policy needs your answer"
          why="Your chats wait."
          cancel={{ children: "Keep my rules", onPress: vi.fn() }}
          main={{
            children: "Accept",
            variant: "grants",
            onPress: () => {
              done.push(shows);
              setShows("two");
            },
          }}
        />
      );
    }
    render(<Asked />);
    const way = await button("Accept");
    passes(SETTLE_MS + 1);
    const made = performance.now();
    passes(3_000);
    pressMadeAt(way, made);
    passes(SETTLE_MS + 500);
    pressMadeAt(way, made + 150);
    expect(done).toEqual(["one"]);
  });
});
