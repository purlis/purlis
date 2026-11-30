// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Profiler } from "react";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { commands } from "./bindings";
import { LANES, WRITERS, keepTheirOrder } from "./commandOrder";
import { WAITS_BY_DESIGN, watchTheAnswers } from "./answerWatch";
import { HIBERNATION_CHANGED, TASK_QUIET } from "./paneEvents";
import { ProjectShownProvider, afterPaint } from "./projectShown";
import {
  READS,
  askRead,
  followTheLanes,
  readAgain,
  reads,
  useHeld,
  useRead,
  wroteThrough,
} from "./reads";

/** Every answer the window times, so a test can count how many asks were timed. */
const timings = vi.hoisted(() => [] as string[]);
vi.mock("./slowLog", async (original) => ({
  ...(await original<typeof import("./slowLog")>()),
  answered: (command: string) => timings.push(command),
}));

/**
 * **The window's one store of the core's reads** (`reads.ts`, FS-W4a, #7912): one ask per key
 * per moment, asked again by the core's events, newest wins, an equal answer draws nothing,
 * errors are not kept, a change's state writes through, and the lanes stay under it.
 */

beforeAll(() => {
  // As `main.tsx` wires them: the lanes, the timing, then the store's following of the lanes.
  keepTheirOrder();
  watchTheAnswers();
  followTheLanes();
});
/** Answers every command the test's core still holds: a read left unanswered holds its lane. */
let releaseTheRest: () => void = () => undefined;

afterEach(async () => {
  cleanup();
  releaseTheRest();
  releaseTheRest = () => undefined;
  await tick();
  clearMocks();
  timings.length = 0;
});

const tick = () => new Promise((settled) => setTimeout(settled, 0));
/** Past the window's next paint, and what is asked after it (`afterPaint`, `projectShown.tsx`). */
const painted = () =>
  act(() => new Promise<void>((settled) => requestAnimationFrame(() => setTimeout(settled, 0))));

/** A core that answers each command only when the test says, and says what was sent. */
function aCoreAnsweringWhenTold({ events = false } = {}) {
  const sent: { cmd: string; args: unknown }[] = [];
  const waiting: { cmd: string; answer: (said: unknown) => void; fail: (why: string) => void }[] =
    [];
  mockIPC(
    (cmd, args) =>
      new Promise((answer, fail) => {
        sent.push({ cmd, args });
        waiting.push({ cmd, answer, fail });
      }),
    { shouldMockEvents: events },
  );
  /** Answers every command `cmd` sent so far, and not yet answered, with `said`. */
  const release = (cmd: string, said: unknown = null) => {
    for (const one of waiting.filter((w) => w.cmd === cmd)) {
      waiting.splice(waiting.indexOf(one), 1);
      one.answer(said);
    }
  };
  /** Answers the oldest command `cmd` sent, and not yet answered, with `said`. */
  const releaseOldest = (cmd: string, said: unknown = null) => {
    const one = waiting.find((w) => w.cmd === cmd);
    if (one === undefined) throw new Error(`no ${cmd} waiting`);
    waiting.splice(waiting.indexOf(one), 1);
    one.answer(said);
  };
  /** Refuses the oldest command `cmd` sent, and not yet answered, with the core's `why`. */
  const refuseOldest = (cmd: string, why: string) => {
    const one = waiting.find((w) => w.cmd === cmd);
    if (one === undefined) throw new Error(`no ${cmd} waiting`);
    waiting.splice(waiting.indexOf(one), 1);
    one.fail(why);
  };
  const count = (cmd: string) => sent.filter((one) => one.cmd === cmd).length;
  releaseTheRest = () => {
    for (const one of waiting.splice(0)) one.answer(null);
  };
  return { sent, release, releaseOldest, refuseOldest, count };
}

/** A sandbox notice's read, drawn as its offer. */
function Offer({
  plane = "/p",
  again,
  id = "offer",
}: {
  plane?: string;
  again?: number;
  id?: string;
}) {
  const state = useRead(READS.sandboxState(plane), again);
  return <p data-testid={id}>{state === undefined ? "unread" : String(state?.offer)}</p>;
}

describe("an identical read already in flight", () => {
  it("is asked of the core once for seventeen asks in one tick, and all seventeen get its answer", async () => {
    const core = aCoreAnsweringWhenTold();
    const asks = Array.from({ length: 17 }, () => askRead(READS.signingWaiting("/p")));
    await tick();
    expect(core.count("signing_waiting")).toBe(1);

    const waiting = [{ forge: "GitHub" }];
    core.release("signing_waiting", waiting);
    const answers = await Promise.all(asks);
    expect(answers).toHaveLength(17);
    for (const one of answers) expect(one).toEqual({ status: "ok", data: waiting });
  });

  it("is timed once, as the one ask the core was sent", async () => {
    const core = aCoreAnsweringWhenTold();
    const asks = Array.from({ length: 17 }, () => askRead(READS.signingWaiting("/p")));
    await tick();
    core.release("signing_waiting", []);
    await Promise.all(asks);
    expect(timings.filter((one) => one === "signingWaiting")).toHaveLength(1);
  });

  it("is not shared with the same read of another project or another chat", async () => {
    const core = aCoreAnsweringWhenTold();
    void askRead(READS.chatSkills("/p", 1));
    void askRead(READS.chatSkills("/p", 2));
    void askRead(READS.chatSkills("/q", 1));
    void askRead(READS.chatSkills("/p", 1));
    await tick();
    expect(core.sent.filter((one) => one.cmd === "chat_skills").map((one) => one.args)).toEqual([
      { plane: "/p", session: 1 },
      { plane: "/p", session: 2 },
      { plane: "/q", session: 1 },
    ]);
  });

  it("shares its error too, and the next ask after it asks again", async () => {
    const core = aCoreAnsweringWhenTold();
    const answers = Promise.all([
      askRead(READS.skillDrafts("/p")),
      askRead(READS.skillDrafts("/p")),
    ]);
    await tick();
    core.refuseOldest("skill_drafts", "the plane is gone");
    for (const one of await answers)
      expect(one).toEqual({ status: "error", error: "the plane is gone" });
    void askRead(READS.skillDrafts("/p"));
    await tick();
    expect(core.count("skill_drafts")).toBe(2);
  });
});

describe("a read asked after the one in flight answered", () => {
  it("asks the core afresh: nothing is kept past the answer", async () => {
    const core = aCoreAnsweringWhenTold();
    const first = askRead(READS.signingWaiting("/p"));
    await tick();
    core.release("signing_waiting", []);
    await first;
    void askRead(READS.signingWaiting("/p"));
    await tick();
    expect(core.count("signing_waiting")).toBe(2);
  });

  it("asks the core afresh for a followed read a reader holds, never handing back what it holds", async () => {
    // A followed read holds its answer until a reason (`staleTime: Infinity`); an ask of the
    // caller's own is one, as the caller asks for the core's answer now.
    const core = aCoreAnsweringWhenTold();
    function Quiet() {
      const quiet = useRead(READS.taskQuiet("/p", 7));
      return <p data-testid="quiet">{quiet === undefined ? "unread" : String(quiet)}</p>;
    }
    render(<Quiet />);
    await tick();
    core.release("task_quiet", "quiet for an hour");
    await waitFor(() => expect(screen.getByTestId("quiet")).toHaveTextContent("quiet for an hour"));
    const asked = askRead(READS.taskQuiet("/p", 7));
    await tick();
    expect(core.count("task_quiet")).toBe(2);
    core.release("task_quiet", "quiet for two hours");
    await expect(asked).resolves.toEqual({ status: "ok", data: "quiet for two hours" });
  });
});

describe("a read in a lane", () => {
  it("asked after a change in its lane does not share the read asked before the change", async () => {
    const core = aCoreAnsweringWhenTold();
    const before = askRead(READS.personaGrantsHeld("/p", 1));
    await tick();
    const change = commands.allowPersonaGrants("/p", 1);
    const after = askRead(READS.personaGrantsHeld("/p", 1));
    core.release("persona_grants_held", null);
    await tick();
    core.release("allow_persona_grants", true);
    await change;
    await tick();
    expect(core.count("persona_grants_held")).toBe(2);
    core.release("persona_grants_held", { from: 2 });
    expect(await after).toEqual({ status: "ok", data: { from: 2 } });
    // The read before the change is answered by the read after it: newest wins.
    expect(await before).toEqual({ status: "ok", data: { from: 2 } });
  });

  it("asked after a change in the same tick as the read before it is sent behind the change", async () => {
    const core = aCoreAnsweringWhenTold();
    void askRead(READS.sandboxState("/p"));
    void commands.answerSandboxOffer("/p", true);
    const after = askRead(READS.sandboxState("/p"));
    await tick();
    core.release("sandbox_state", { offer: true });
    await tick();
    core.release("answer_sandbox_offer", { offer: false });
    await tick();
    expect(core.count("sandbox_state")).toBe(2);
    core.release("sandbox_state", { offer: false });
    expect(await after).toEqual({ status: "ok", data: { offer: false } });
  });
});

describe("a read shared within one tick", () => {
  // A change outside the lane — the settings changed on disk, a level confirmed, a chat started,
  // another window — can land between two asks a tick apart, and the core's `state_once` answers
  // no ask with a read that started before it (H15).
  it.each([
    ["sandboxState", () => askRead(READS.sandboxState("/p")), "sandbox_state"],
    ["personaGrantsHeld", () => askRead(READS.personaGrantsHeld("/p", 1)), "persona_grants_held"],
    [
      "chatsOnOlderSandbox",
      () => askRead(READS.chatsOnOlderSandbox("/p")),
      "chats_on_older_sandbox",
    ],
  ] as const)(
    "%s asked a tick after one still unanswered is sent again, and both get the newer answer",
    async (_, ask, cmd) => {
      const core = aCoreAnsweringWhenTold();
      const first = ask();
      await tick();
      const second = ask();
      await tick();
      expect(core.count(cmd)).toBe(2);
      core.releaseOldest(cmd, { read: 1 });
      core.releaseOldest(cmd, { read: 2 });
      expect(await second).toEqual({ status: "ok", data: { read: 2 } });
      expect(await first).toEqual({ status: "ok", data: { read: 2 } });
    },
  );

  it("is asked again for a reader that mounts a tick after the read began, and not for one in the same tick", async () => {
    const core = aCoreAnsweringWhenTold();
    render(
      <>
        <Offer />
        <Offer />
        <Offer />
      </>,
    );
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    render(<Offer />);
    await tick();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: true });
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() =>
      expect(screen.getAllByTestId("offer").map((one) => one.textContent)).toEqual([
        "false",
        "false",
        "false",
        "false",
      ]),
    );
  });

  it("is asked again, not joined, by an event that comes while its first read is in flight", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: true });
    await tick();
    // The read before the focus was dropped at the focus: what is drawn waits for the one after.
    expect(screen.getByTestId("offer")).toHaveTextContent("unread");
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("false"));
  });
});

describe("a read of one chat's, asked again by the core's word about it", () => {
  /** A pane's notice of chat `session`: its quiet note and how it is hibernated. */
  function Pane({ plane = "/p", session }: { plane?: string; session: number }) {
    const quiet = useRead(READS.taskQuiet(plane, session));
    const hibernated = useRead(READS.chatHibernated(plane, session));
    return (
      <p data-testid={`${plane}:${session}`}>
        {quiet === undefined ? "unread" : String(quiet)} {hibernated === undefined ? "" : "read"}
      </p>
    );
  }
  const sentFor = (core: ReturnType<typeof aCoreAnsweringWhenTold>, cmd: string) =>
    core.sent
      .filter((one) => one.cmd === cmd)
      .map((one) => {
        const { plane, session } = one.args as { plane: string; session: number };
        return `${plane}:${session}`;
      });

  it("is asked again for the chat it names, and for no other chat's pane", async () => {
    const core = aCoreAnsweringWhenTold({ events: true });
    render(
      <>
        <Pane session={7} />
        <Pane session={8} />
      </>,
    );
    await tick();
    core.release("task_quiet", null);
    await tick();
    await act(() => emit(TASK_QUIET, { plane: "/p", session: 8, said: "quiet for an hour" }));
    await painted();
    expect(sentFor(core, "task_quiet")).toEqual(["/p:7", "/p:8", "/p:8"]);
    // What is drawn is the core's answer to the ask after the word, never what the word carried.
    core.release("task_quiet", "it has been quiet for 2 hours");
    await waitFor(() =>
      expect(screen.getByTestId("/p:8")).toHaveTextContent("it has been quiet for 2 hours"),
    );
    expect(screen.getByTestId("/p:7")).toHaveTextContent("null");
  });

  it("is asked again for every chat of the project a word about the project names, and no other project's", async () => {
    const core = aCoreAnsweringWhenTold({ events: true });
    render(
      <>
        <Pane session={7} />
        <Pane session={8} />
        <Pane plane="/q" session={7} />
      </>,
    );
    await tick();
    core.release("chat_hibernated", null);
    await tick();
    await act(() => emit(HIBERNATION_CHANGED, { plane: "/p", session: 7 }));
    await painted();
    expect(sentFor(core, "chat_hibernated")).toEqual(["/p:7", "/p:8", "/q:7", "/p:7", "/p:8"]);
  });

  it("is asked again for every chat's pane at a word that names no project", async () => {
    // Asking is the safe way to be wrong: a word whose payload was misread asks, never misses.
    const core = aCoreAnsweringWhenTold({ events: true });
    render(
      <>
        <Pane session={7} />
        <Pane plane="/q" session={8} />
      </>,
    );
    await tick();
    core.release("task_quiet", null);
    await tick();
    await act(() => emit(TASK_QUIET, { session: 8 }));
    await painted();
    expect(sentFor(core, "task_quiet")).toEqual(["/p:7", "/q:8", "/p:7", "/q:8"]);
    core.release("task_quiet", null);
    await tick();
    await act(() => emit(TASK_QUIET));
    await painted();
    expect(core.count("task_quiet")).toBe(6);
    // One that names the project and no chat names every chat of that project, and only them.
    core.release("task_quiet", null);
    await tick();
    await act(() => emit(TASK_QUIET, { plane: "/q" }));
    await painted();
    expect(sentFor(core, "task_quiet").slice(6)).toEqual(["/q:8"]);
  });

  /** A chat's pane in a project in front, or `behind` another. */
  const PaneIn = ({ behind = false }: { behind?: boolean }) => (
    <ProjectShownProvider value={!behind}>
      <Pane session={7} />
    </ProjectShownProvider>
  );

  it("is not asked again as its project comes back, with nothing heard while it was behind", async () => {
    const core = aCoreAnsweringWhenTold({ events: true });
    const { rerender } = render(<PaneIn />);
    await tick();
    core.release("task_quiet", "quiet for an hour");
    await waitFor(() => expect(screen.getByTestId("/p:7")).toHaveTextContent("quiet for an hour"));
    rerender(<PaneIn behind />);
    await painted();
    rerender(<PaneIn />);
    await painted();
    expect(core.count("task_quiet")).toBe(1);
    expect(screen.getByTestId("/p:7")).toHaveTextContent("quiet for an hour");
  });

  it("is asked once as its project comes back, where a word about it came while it was behind", async () => {
    const core = aCoreAnsweringWhenTold({ events: true });
    const { rerender } = render(<PaneIn />);
    await tick();
    core.release("task_quiet", null);
    await tick();
    rerender(<PaneIn behind />);
    await painted();
    await act(() => emit(TASK_QUIET, { plane: "/p", session: 7 }));
    await act(() => emit(TASK_QUIET, { plane: "/p", session: 7 }));
    await painted();
    expect(core.count("task_quiet")).toBe(1);
    rerender(<PaneIn />);
    await painted();
    expect(core.count("task_quiet")).toBe(2);
    core.release("task_quiet", "quiet for an hour");
    await waitFor(() => expect(screen.getByTestId("/p:7")).toHaveTextContent("quiet for an hour"));
  });

  it("is asked again as its project comes back, where the core refused the read after the one it holds", async () => {
    const core = aCoreAnsweringWhenTold({ events: true });
    const { rerender } = render(<PaneIn />);
    await tick();
    core.release("task_quiet", "quiet for an hour");
    await waitFor(() => expect(screen.getByTestId("/p:7")).toHaveTextContent("quiet for an hour"));
    await act(() => emit(TASK_QUIET, { plane: "/p", session: 7 }));
    await painted();
    expect(core.count("task_quiet")).toBe(2);
    core.refuseOldest("task_quiet", "The chat is gone.");
    await tick();
    rerender(<PaneIn behind />);
    await painted();
    rerender(<PaneIn />);
    await painted();
    expect(core.count("task_quiet")).toBe(3);
  });

  it("is asked for a reader that first mounted behind, onto an answer another reader holds, as it comes to the front", async () => {
    // It may not draw the answer from before its mount (H15), so it is the one ask it needs.
    const core = aCoreAnsweringWhenTold({ events: true });
    const Two = ({ second }: { second?: boolean }) => (
      <>
        <PaneIn />
        {second !== undefined && (
          <ProjectShownProvider value={second}>
            <p data-testid="second">
              <SecondReader />
            </p>
          </ProjectShownProvider>
        )}
      </>
    );
    function SecondReader() {
      const quiet = useRead(READS.taskQuiet("/p", 7));
      return <>{quiet === undefined ? "unread" : String(quiet)}</>;
    }
    const { rerender } = render(<Two />);
    await tick();
    core.release("task_quiet", "quiet for an hour");
    await waitFor(() => expect(screen.getByTestId("/p:7")).toHaveTextContent("quiet for an hour"));
    rerender(<Two second={false} />);
    await painted();
    expect(core.count("task_quiet")).toBe(1);
    rerender(<Two second />);
    await painted();
    expect(core.count("task_quiet")).toBe(2);
    core.release("task_quiet", "quiet for two hours");
    await waitFor(() =>
      expect(screen.getByTestId("second")).toHaveTextContent("quiet for two hours"),
    );
  });

  it("is asked once for the band and the screen of the same chat", async () => {
    const core = aCoreAnsweringWhenTold();
    render(
      <>
        <Pane session={7} />
        <Pane session={7} />
      </>,
    );
    await tick();
    expect(core.count("chat_hibernated")).toBe(1);
    expect(core.count("task_quiet")).toBe(1);
  });
});

describe("a read in flight at a reason to ask it again", () => {
  it("draws nothing it answers, even when it answers before the next paint", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    await tick();
    act(() => void window.dispatchEvent(new Event("focus")));
    core.releaseOldest("sandbox_state", { offer: "before the focus" });
    await act(() => tick());
    expect(screen.getByTestId("offer")).toHaveTextContent("unread");
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("false"));
  });

  it("hands one waiting for it the answer of the read after the paint", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    const waited = askRead(READS.sandboxState("/p"));
    await tick();
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: "before the focus" });
    core.releaseOldest("sandbox_state", { offer: false });
    expect(await waited).toEqual({ status: "ok", data: { offer: false } });
  });

  it("is never sent once a change in its lane dropped it before the paint (probe H)", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    act(() => void window.dispatchEvent(new Event("focus")));
    // The focus's read waits for the paint; the change drops it and asks again behind itself.
    const answer = commands.answerSandboxOffer("/p", true);
    core.releaseOldest("sandbox_state", { offer: "before the focus" });
    await vi.waitFor(() => expect(core.count("answer_sandbox_offer")).toBe(1));
    core.release("answer_sandbox_offer", { offer: true });
    await answer;
    await painted();
    await painted();
    // The mount's and the one behind the change: the dropped read is not sent after the paint.
    expect(core.count("sandbox_state")).toBe(2);
  });

  it("is never sent once a second reason, in the task after the paint, dropped it", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    await tick();
    act(() => void window.dispatchEvent(new Event("focus")));
    // Run in the same task as the store's own after-paint, behind it: the focus's read, let go
    // by the paint, is dropped before it is sent, and the next paint sends the newer one.
    afterPaint(() => readAgain(READS.sandboxState("/p")));
    await painted();
    expect(core.count("sandbox_state")).toBe(1);
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
  });
});

describe("a reader whose project is behind", () => {
  it("asks nothing until its project is in front and painted", async () => {
    const core = aCoreAnsweringWhenTold();
    const { rerender } = render(
      <ProjectShownProvider value={false}>
        <Offer />
      </ProjectShownProvider>,
    );
    await tick();
    await painted();
    expect(core.count("sandbox_state")).toBe(0);
    rerender(
      <ProjectShownProvider value>
        <Offer />
      </ProjectShownProvider>,
    );
    await painted();
    expect(core.count("sandbox_state")).toBe(1);
  });

  it("brought to the front a tick after a read began elsewhere, asks again and draws only the newer answer", async () => {
    // Settings asks the sandbox of a project behind, whose notices then come to the front.
    const core = aCoreAnsweringWhenTold();
    const { rerender } = render(
      <ProjectShownProvider value={false}>
        <Offer />
      </ProjectShownProvider>,
    );
    const settings = askRead(READS.sandboxState("/p"));
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    rerender(
      <ProjectShownProvider value>
        <Offer />
      </ProjectShownProvider>,
    );
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: "from before" });
    await act(() => tick());
    expect(screen.getByTestId("offer")).toHaveTextContent("unread");
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("false"));
    expect(await settings).toEqual({ status: "ok", data: { offer: false } });
  });
});

describe("a reader that mounts onto a key another reader holds", () => {
  it("draws nothing until its own ask is answered, for a read shared within one tick", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer id="first" />);
    await tick();
    core.releaseOldest("sandbox_state", { offer: "held" });
    await waitFor(() => expect(screen.getByTestId("first")).toHaveTextContent("held"));
    render(<Offer id="late" />);
    await act(() => tick());
    expect(core.count("sandbox_state")).toBe(2);
    expect(screen.getByTestId("late")).toHaveTextContent("unread");
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() => expect(screen.getByTestId("late")).toHaveTextContent("false"));
  });
});

describe("a read held while the wall clock steps back", () => {
  // NTP, a time zone or DST change, or a person setting the clock (#8255): the answer held is then
  // dated ahead of `Date.now()`, which TanStack's staleness measures it by. Only `Date` is faked.
  const HOUR = 60 * 60 * 1000;
  afterEach(() => vi.useRealTimers());
  async function heldThenStepped(core: ReturnType<typeof aCoreAnsweringWhenTold>) {
    vi.useFakeTimers({ toFake: ["Date"], now: Date.parse("2026-11-30T10:00:00Z") });
    const first = render(<Offer id="first" />);
    await tick();
    core.releaseOldest("sandbox_state", { offer: "held" });
    await waitFor(() => expect(screen.getByTestId("first")).toHaveTextContent("held"));
    vi.setSystemTime(Date.now() - HOUR);
    return first;
  }

  it("is asked once for a reader that mounts onto it, which draws the answer to its ask", async () => {
    const core = aCoreAnsweringWhenTold();
    await heldThenStepped(core);
    render(<Offer id="late" />);
    await act(() => tick());
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: false });
    await waitFor(() => expect(screen.getByTestId("late")).toHaveTextContent("false"));
  });

  it("is asked of the core for an ask of the caller's own, never handed what is held", async () => {
    const core = aCoreAnsweringWhenTold();
    await heldThenStepped(core);
    const asked = askRead(READS.sandboxState("/p"));
    await tick();
    expect(core.count("sandbox_state")).toBe(2);
    core.releaseOldest("sandbox_state", { offer: false });
    expect(await asked).toEqual({ status: "ok", data: { offer: false } });
  });

  it("is asked again for a reader whose project comes back to the front", async () => {
    const core = aCoreAnsweringWhenTold();
    vi.useFakeTimers({ toFake: ["Date"], now: Date.parse("2026-11-30T10:00:00Z") });
    const { rerender } = render(
      <ProjectShownProvider value>
        <Offer />
      </ProjectShownProvider>,
    );
    await painted();
    core.releaseOldest("sandbox_state", { offer: "held" });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("held"));
    rerender(
      <ProjectShownProvider value={false}>
        <Offer />
      </ProjectShownProvider>,
    );
    await painted();
    vi.setSystemTime(Date.now() - HOUR);
    rerender(
      <ProjectShownProvider value>
        <Offer />
      </ProjectShownProvider>,
    );
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
  });
});

describe("a read nobody holds any more", () => {
  function Waiting() {
    const waiting = useRead(READS.signingWaiting("/p"));
    return <p data-testid="waiting">{waiting === undefined ? "unread" : waiting.length}</p>;
  }

  it("is gone: a reader that comes later is drawn nothing until the core answers it", async () => {
    const core = aCoreAnsweringWhenTold();
    const { unmount } = render(<Waiting />);
    await tick();
    core.release("signing_waiting", [{ forge: "GitHub" }]);
    await waitFor(() => expect(screen.getByTestId("waiting")).toHaveTextContent("1"));
    unmount();
    await tick();
    render(<Waiting />);
    expect(screen.getByTestId("waiting")).toHaveTextContent("unread");
    await tick();
    expect(core.count("signing_waiting")).toBe(2);
  });
});

describe("an answer of nothing", () => {
  it("is an answer, null, and not an error", async () => {
    mockIPC(() => undefined);
    expect(await askRead(READS.chatSkills("/p", 1))).toEqual({ status: "ok", data: null });
  });
});

describe("a read drawn by several readers", () => {
  it("is asked once for every reader at a focus", async () => {
    const core = aCoreAnsweringWhenTold();
    render(
      <>
        <Offer />
        <Offer />
        <Offer />
        <Offer />
      </>,
    );
    await tick();
    core.release("sandbox_state", { offer: true });
    await waitFor(() => expect(screen.getAllByTestId("offer")[3]).toHaveTextContent("true"));
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
  });

  it("is asked once for reasons heard a tick apart before the window is painted", async () => {
    // As the window comes back: the settings changed on disk while it was away are told after a
    // paint, and a chat started meanwhile reaches a notice a commit later.
    const core = aCoreAnsweringWhenTold();
    const { rerender } = render(
      <>
        <Offer again={0} />
        <Offer />
      </>,
    );
    await tick();
    core.release("sandbox_state", { offer: true });
    await waitFor(() => expect(screen.getAllByTestId("offer")[1]).toHaveTextContent("true"));
    act(() => void window.dispatchEvent(new Event("focus")));
    await tick();
    rerender(
      <>
        <Offer again={1} />
        <Offer />
      </>,
    );
    await tick();
    // Sent after both, as the window is painted: never before the second reason.
    expect(core.count("sandbox_state")).toBe(1);
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
  });

  it("draws nothing for an answer equal to the one it holds", async () => {
    const core = aCoreAnsweringWhenTold();
    const drawn = { count: 0 };
    render(
      <Profiler id="offer" onRender={() => (drawn.count += 1)}>
        <Offer />
      </Profiler>,
    );
    await tick();
    core.release("sandbox_state", { offer: true, never: ["a"] });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("true"));
    const before = drawn.count;
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    core.release("sandbox_state", { offer: true, never: ["a"] });
    await tick();
    await tick();
    expect(drawn.count).toBe(before);
  });

  it("keeps what it held when a read is refused, and asks the core at the next ask", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Offer />);
    await tick();
    core.release("sandbox_state", { offer: true });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("true"));
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    core.refuseOldest("sandbox_state", "no such project");
    await tick();
    expect(screen.getByTestId("offer")).toHaveTextContent("true");
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    expect(core.count("sandbox_state")).toBe(3);
  });

  it("is asked again for a reason of one reader's own, for all of them", async () => {
    const core = aCoreAnsweringWhenTold();
    const { rerender } = render(
      <>
        <Offer again={0} />
        <Offer />
      </>,
    );
    await tick();
    core.release("sandbox_state", { offer: true });
    await tick();
    rerender(
      <>
        <Offer again={1} />
        <Offer />
      </>,
    );
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
    core.release("sandbox_state", { offer: false });
    await waitFor(() =>
      expect(screen.getAllByTestId("offer").map((one) => one.textContent)).toEqual([
        "false",
        "false",
      ]),
    );
  });
});

describe("a change's returned state", () => {
  it("is what every reader draws, over the read asked before the change", async () => {
    const plane = "/p";
    const core = aCoreAnsweringWhenTold();
    render(
      <>
        <Offer plane={plane} />
        <Offer plane={plane} />
      </>,
    );
    await tick();
    core.release("sandbox_state", { offer: true });
    await waitFor(() => expect(screen.getAllByTestId("offer")[1]).toHaveTextContent("true"));
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    const answer = commands.answerSandboxOffer(plane, false);
    await tick();
    // The focus's read, in flight as the change was asked, is dropped and asked again behind
    // the change, in its lane: its late answer draws nothing. The change waits for it to land.
    core.releaseOldest("sandbox_state", { offer: "late" });
    await tick();
    expect(screen.getAllByTestId("offer")[0]).toHaveTextContent("true");
    expect(core.count("sandbox_state")).toBe(2);
    await vi.waitFor(() => expect(core.count("answer_sandbox_offer")).toBe(1));
    core.release("answer_sandbox_offer", { offer: false });
    const said = await answer;
    if (said.status === "ok") act(() => wroteThrough(READS.sandboxState(plane), said.data));
    await vi.waitFor(() => expect(core.count("sandbox_state")).toBe(3));
    await waitFor(() =>
      expect(screen.getAllByTestId("offer").map((one) => one.textContent)).toEqual([
        "false",
        "false",
      ]),
    );
    core.release("sandbox_state", { offer: false });
    await tick();
    expect(screen.getAllByTestId("offer")[0]).toHaveTextContent("false");
  });
});

describe("a change's returned state for a read nobody holds", () => {
  it("is not kept, so the reader that comes later asks and follows what the read follows", async () => {
    const core = aCoreAnsweringWhenTold();
    act(() => wroteThrough(READS.sandboxState("/p"), { offer: "written" } as never));
    expect(reads.getQueryCache().find({ queryKey: READS.sandboxState("/p").queryKey })).toBe(
      undefined,
    );
    render(<Offer />);
    await tick();
    core.releaseOldest("sandbox_state", { offer: true });
    await waitFor(() => expect(screen.getByTestId("offer")).toHaveTextContent("true"));
    act(() => void window.dispatchEvent(new Event("focus")));
    await painted();
    expect(core.count("sandbox_state")).toBe(2);
  });
});

describe("a read asked after another's answer", () => {
  function Whys() {
    const older = useRead(READS.chatsOnOlderSandbox("/p"));
    const whys = useHeld(READS.chatsLevelWhy("/p"));
    return <p data-testid="whys">{older === undefined ? "unread" : `${whys?.length ?? "none"}`}</p>;
  }

  it("is asked once each answer of the one before it lands, and never on its own", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Whys />);
    await tick();
    expect(core.count("chats_on_older_sandbox")).toBe(1);
    expect(core.count("chats_level_why")).toBe(0);
    core.release("chats_on_older_sandbox", null);
    await tick();
    expect(core.count("chats_level_why")).toBe(1);
    core.release("chats_level_why", [{ session: 1, why: "held" }]);
    await waitFor(() => expect(screen.getByTestId("whys")).toHaveTextContent("1"));
  });

  it("is not asked for a change's returned state written over the one before it", async () => {
    const core = aCoreAnsweringWhenTold();
    render(<Whys />);
    await tick();
    core.release("chats_on_older_sandbox", null);
    await tick();
    expect(core.count("chats_level_why")).toBe(1);
    act(() => wroteThrough(READS.chatsOnOlderSandbox("/p"), null));
    await tick();
    expect(core.count("chats_level_why")).toBe(1);
  });
});

describe("a command that is not a read", () => {
  it("is asked of the core every time, however alike: typing is never shared", async () => {
    const core = aCoreAnsweringWhenTold();
    void commands.sendInput("/p", 1, "a");
    void commands.sendInput("/p", 1, "a");
    await tick();
    expect(core.count("send_input")).toBe(2);
  });
});

describe("the reads the store holds", () => {
  it("are each one the bindings have", () => {
    const asks = commands as unknown as Record<string, unknown>;
    for (const name of Object.keys(READS)) expect(typeof asks[name], name).toBe("function");
  });

  it("include none that is a lane's change, writes a lane's file or waits by design", () => {
    const changes = new Set<string>(Object.values(LANES).flatMap((lane) => lane.changes));
    const writers = new Set(Object.values(WRITERS).flatMap((files) => Object.values(files).flat()));
    for (const name of Object.keys(READS)) {
      expect(changes.has(name), name).toBe(false);
      expect(writers.has(name), name).toBe(false);
      expect(WAITS_BY_DESIGN.has(name), name).toBe(false);
    }
  });
});
