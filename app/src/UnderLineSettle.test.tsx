// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { ChatBlocked, PassOnShown, PlaneId, Shown } from "./bindings";
import { BrowserAskNotice } from "./BrowserAskNotice";
import { Notice, NoticeInCentre, NoticeList, NoticePaneRow } from "./Notice";
import { NOTICE_MOVED_JUST_NOW, NoticeWayGuard, SETTLE_MS, useNoticeSettle } from "./noticeSettle";
import { PassOnNotice } from "./PassOnNotice";
import { pressMadeAt } from "./pressMadeAt.testkit";
import { SandboxBlockNotice } from "./SandboxBlockNotice";
import { TaskBlocksNotice } from "./TaskBlocksNotice";
import { askOfBlock } from "./test-asks";
import { NothingDone } from "./inboxRowParts";

/**
 * **An answer under a Notice's line waits as one on it does** (#11192, ADR 0097): what a way out
 * opens (the wider scopes, the answer asked once more) is drawn beside the Notice's line, and the
 * place's own settle guard reads it there. Each Notice stands in each place that provides the
 * guard, and the guard is the real one.
 */

const PLANE = "/home/dev/plane" as PlaneId;

/** Where every answer that grants is drawn: a test moves them all by changing it. */
let top = 0;
/** The answers the core was sent. */
let sent: string[] = [];

const ANSWERS: Record<string, unknown> = {
  allow_sandbox_block_for_tasks: { answered: [4, 5], said: "Allowed." },
  allow_sandbox_block: { said: "Allowed.", live: true },
  answer_pass_on: "Started.",
  cancel_pass_on_task: "It will not start.",
  allow_browser_sites: "Allowed.",
};

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
  vi.advanceTimersByTime(10_000);
  top = 0;
  sent = [];
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    const grants = this.closest('[data-variant="grants"]') !== null;
    return DOMRect.fromRect({ x: 0, y: grants ? top : 0, width: 90, height: 24 });
  });
  mockIPC((cmd) => {
    if (!(cmd in ANSWERS)) return null;
    sent.push(cmd);
    return ANSWERS[cmd];
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

/** Lets a frame pass: where each answer stands is read in the one after it is drawn. */
const frame = () => act(() => new Promise<void>((done) => setTimeout(done, 40)));
/** The person reads what is drawn for longer than a press waits. */
const read = async () => {
  await frame();
  act(() => vi.advanceTimersByTime(SETTLE_MS + 1));
};
const press = async (name: string) => userEvent.click(await screen.findByRole("button", { name }));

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
const TASKS = [4, 5].map((session) => ({
  session,
  whose: `task ${session}`,
  block: { ...HOST, session },
}));
const ROOT: PassOnShown = {
  session: 3,
  name: "steward 3",
  persona: "steward",
  state: "asked",
  waiting: [{ id: 1, name: "read the log", brief: "" }],
  held: null,
};
const SITE: Shown = {
  session: 4,
  ask: "browser-sites:4",
  says: "Its browser wants to reach news.example.org:443.",
  options: [
    { id: "chat", label: "Allow for this chat", allows: true },
    { id: "you", label: "Always allow on this machine", allows: true },
    {
      id: "project",
      label: "Allow for everyone",
      allows: true,
      confirm: "Everyone in the project?",
    },
    { id: "keep", label: "Keep blocked", allows: false },
  ],
  source: "browser-site",
  chain: ["claude 4"],
  answer: { via: "browser-sites", sites: ["news.example.org:443"] },
  since: 10,
};

const browserAsk = <BrowserAskNotice plane={PLANE} session={4} asks={[SITE]} />;

/** Each answer that grants under a line: its Notice, what opens it, and what a press sends. */
const UNDER: {
  grant: string;
  notice: ReactNode;
  opens: readonly string[];
  /** The group it is drawn in, where another answer has its name. */
  group?: string;
  sends: string;
}[] = [
  {
    grant: "Allow only for these 2 tasks",
    notice: (
      <TaskBlocksNotice
        plane={PLANE}
        group={{
          key: "host:api.example.com",
          session: 1,
          offer: "host",
          target: "api.example.com",
          said: "a connection to a host",
          levels: ["chat", "you", "project"],
          members: TASKS,
        }}
        asks={TASKS.flatMap((one) => askOfBlock(one.block))}
        onAnswered={vi.fn()}
        onKeepBlocked={vi.fn()}
      />
    ),
    opens: ["Other scopes…"],
    sends: "allow_sandbox_block_for_tasks",
  },
  {
    grant: "Allow only for this chat",
    notice: (
      <SandboxBlockNotice
        block={HOST}
        asks={askOfBlock(HOST)}
        more={0}
        onDismiss={vi.fn()}
        onAllowed={vi.fn()}
        onWithoutSandbox={vi.fn()}
      />
    ),
    opens: ["Other scopes…"],
    sends: "allow_sandbox_block",
  },
  {
    grant: "Run them without the sandbox",
    notice: <PassOnNotice plane={PLANE} root={ROOT} />,
    opens: ["Run its steward tasks without it…"],
    sends: "answer_pass_on",
  },
  {
    grant: "Always allow on this machine",
    notice: browserAsk,
    opens: ["Other scopes…"],
    sends: "allow_browser_sites",
  },
  {
    grant: "Allow for everyone",
    notice: browserAsk,
    opens: ["Other scopes…", "Allow for everyone"],
    group: "Everyone in the project?",
    sends: "allow_browser_sites",
  },
];

function Guarded({ children }: { children: ReactNode }) {
  const { at, allows, said } = useNoticeSettle<HTMLDivElement>("moves");
  return (
    <div ref={at}>
      <NothingDone said={said} />
      <NoticeWayGuard value={allows}>{children}</NoticeWayGuard>
    </div>
  );
}

const BELL = {
  minimised: false,
  minimise: () => undefined,
  expand: () => undefined,
  onHolds: () => undefined,
  focus: () => undefined,
};

/** Each place a Notice stands in, with the guard that place provides. */
const PLACES: { place: string; stands: (notice: ReactNode) => ReactNode }[] = [
  {
    place: "a chat pane's band",
    stands: (notice) => <NoticePaneRow bell={BELL}>{notice}</NoticePaneRow>,
  },
  { place: "a pane's row", stands: (notice) => <NoticePaneRow>{notice}</NoticePaneRow> },
  {
    place: "the Notices view",
    stands: (notice) => (
      <Guarded>
        <NoticeInCentre.Provider value={() => undefined}>
          <NoticeList>{notice}</NoticeList>
        </NoticeInCentre.Provider>
      </Guarded>
    ),
  },
  { place: "a box of its own", stands: (notice) => <Guarded>{notice}</Guarded> },
];

describe.each(PLACES)("in $place", ({ stands }) => {
  describe.each(UNDER)("$grant", ({ grant, notice, opens, group, sends }) => {
    /** Draws the Notice, reads it, and opens what the answer is under. */
    const opened = async () => {
      render(stands(notice));
      for (const way of opens) {
        await read();
        await press(way);
      }
    };
    const answer = async () =>
      group === undefined
        ? screen.findByRole("button", { name: grant })
        : within(await screen.findByRole("group", { name: group })).findByRole("button", {
            name: grant,
          });

    it("grants nothing right after it appears, says so, and grants once it has stood", async () => {
      await opened();
      await userEvent.click(await answer());
      expect(sent).toEqual([]);
      expect(screen.getByText(NOTICE_MOVED_JUST_NOW)).toBeInTheDocument();

      await read();
      await userEvent.click(await answer());
      await waitFor(() => expect(sent).toEqual([sends]), { timeout: 1_000 });
      expect(screen.queryByText(NOTICE_MOVED_JUST_NOW)).toBeNull();
    });

    it("grants nothing right after it moved, by the pointer, by Enter or by Space", async () => {
      await opened();
      await read();
      top = 40;
      const way = await answer();
      await userEvent.click(way);
      act(() => way.focus());
      await userEvent.keyboard("{Enter}");
      await userEvent.keyboard(" ");
      expect(sent).toEqual([]);
      expect(screen.getByText(NOTICE_MOVED_JUST_NOW)).toBeInTheDocument();

      await read();
      await userEvent.keyboard(" ");
      await waitFor(() => expect(sent).toEqual([sends]), { timeout: 1_000 });
    });
  });
});

describe("an answer under a line", () => {
  const passOn = UNDER[2];
  const opened = async () => {
    render(<NoticePaneRow bell={BELL}>{passOn.notice}</NoticePaneRow>);
    await read();
    await press(passOn.opens[0]);
    return screen.findByRole("button", { name: passOn.grant });
  };

  it("does not count a press begun before it had stood, however long it is held", async () => {
    const way = await opened();
    const user = userEvent.setup();
    await user.pointer({ keys: "[MouseLeft>]", target: way });
    await read();
    await user.pointer({ keys: "[/MouseLeft]", target: way });
    expect(sent).toEqual([]);
    expect(screen.getByText(NOTICE_MOVED_JUST_NOW)).toBeInTheDocument();
  });

  it("waits at a press with no pointer and no key, as at any other", async () => {
    const way = await opened();
    pressMadeAt(way, performance.now(), "no pointer and no key");
    expect(sent).toEqual([]);

    await read();
    pressMadeAt(way, performance.now(), "no pointer and no key");
    await waitFor(() => expect(sent).toEqual([passOn.sends]));
  });

  it("does not wait where it grants nothing", async () => {
    render(<NoticePaneRow bell={BELL}>{passOn.notice}</NoticePaneRow>);
    await press("Cancel task read the log");
    await waitFor(() => expect(sent).toEqual(["cancel_pass_on_task"]));
  });

  it("waits on a card too, whose ways stand beside its words", async () => {
    const allowed = vi.fn();
    render(
      <Guarded>
        <Notice
          cause="vault-refused:7:forge"
          title="Vault forge was not opened"
          fixes={[{ label: "Allow forge", onPress: allowed, allows: true }]}
        >
          A command asked for it.
        </Notice>
      </Guarded>,
    );
    await press("Allow forge");
    expect(allowed).not.toHaveBeenCalled();
    await read();
    await press("Allow forge");
    expect(allowed).toHaveBeenCalledTimes(1);
  });
});

describe.each(PLACES)("what an early press says in $place", ({ stands }) => {
  it("is put in anew at a second one, so a screen reader says it again", async () => {
    const { notice, opens, grant } = UNDER[2];
    render(stands(notice));
    await read();
    await press(opens[0]);
    await read();
    top = 40;
    await press(grant);
    // Where the guard does not read it, the answer was sent: nothing is said.
    const said = screen.getByText(NOTICE_MOVED_JUST_NOW);
    expect(said.closest('[role="status"]')).not.toBeNull();
    const putIn: (string | null)[] = [];
    const watching = new MutationObserver((changes) => {
      for (const change of changes)
        for (const node of change.addedNodes) putIn.push(node.textContent);
    });
    watching.observe(document.body, { childList: true, subtree: true });
    await press(grant);
    await waitFor(() => expect(putIn).toContain(NOTICE_MOVED_JUST_NOW), { timeout: 1_000 });
    watching.disconnect();
    expect(sent).toEqual([]);
  });
});
