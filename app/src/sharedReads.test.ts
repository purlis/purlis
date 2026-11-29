// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { commands } from "./bindings";
import { LANES, WRITERS, keepTheirOrder } from "./commandOrder";
import { WAITS_BY_DESIGN, watchTheAnswers } from "./answerWatch";
import { SHARED_READS, shareTheReads } from "./sharedReads";

/** Every answer the window times, so a test can count how many asks were timed. */
const timings = vi.hoisted(() => [] as string[]);
vi.mock("./slowLog", async (original) => ({
  ...(await original<typeof import("./slowLog")>()),
  answered: (command: string) => timings.push(command),
}));

/**
 * **Identical reads asked while one is in flight share its answer** (`sharedReads.ts`, felt
 * speed round 2, H6): every command enters the core through one queue on its main thread, so
 * each extra ask of the same read delays every other command, typing included.
 */

beforeAll(() => {
  // As `main.tsx` wires them: the lanes, the timing, then the sharing outermost.
  keepTheirOrder();
  watchTheAnswers();
  shareTheReads();
});
afterEach(() => {
  clearMocks();
  timings.length = 0;
});

const tick = () => new Promise((settled) => setTimeout(settled, 0));

/** A core that answers each command only when the test says, and says what was sent. */
function aCoreAnsweringWhenTold() {
  const sent: { cmd: string; args: unknown }[] = [];
  const waiting: { cmd: string; answer: (said: unknown) => void }[] = [];
  mockIPC(
    (cmd, args) =>
      new Promise((answer) => {
        sent.push({ cmd, args });
        waiting.push({ cmd, answer });
      }),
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
  const count = (cmd: string) => sent.filter((one) => one.cmd === cmd).length;
  return { sent, release, releaseOldest, count };
}

describe("an identical read already in flight", () => {
  it("is asked of the core once for seventeen asks in one tick, and all seventeen get its answer", async () => {
    const core = aCoreAnsweringWhenTold();
    const asks = Array.from({ length: 17 }, () => commands.signingWaiting("/p"));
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
    const asks = Array.from({ length: 17 }, () => commands.signingWaiting("/p"));
    await tick();
    core.release("signing_waiting", []);
    await Promise.all(asks);
    expect(timings.filter((one) => one === "signingWaiting")).toHaveLength(1);
  });

  it("is not shared with the same read of another project or another chat", async () => {
    const core = aCoreAnsweringWhenTold();
    void commands.chatSkills("/p", 1);
    void commands.chatSkills("/p", 2);
    void commands.chatSkills("/q", 1);
    void commands.chatSkills("/p", 1);
    await tick();
    expect(core.sent.filter((one) => one.cmd === "chat_skills").map((one) => one.args)).toEqual([
      { plane: "/p", session: 1 },
      { plane: "/p", session: 2 },
      { plane: "/q", session: 1 },
    ]);
  });

  it("shares its error too, and the next ask after it asks again", async () => {
    mockIPC(() => Promise.reject("the plane is gone"));
    const answers = await Promise.all([commands.skillDrafts("/p"), commands.skillDrafts("/p")]);
    for (const one of answers) expect(one).toEqual({ status: "error", error: "the plane is gone" });
  });
});

describe("a read asked after the one in flight answered", () => {
  it("asks the core afresh: nothing is kept past the answer", async () => {
    const core = aCoreAnsweringWhenTold();
    const first = commands.signingWaiting("/p");
    await tick();
    core.release("signing_waiting", []);
    await first;
    void commands.signingWaiting("/p");
    await tick();
    expect(core.count("signing_waiting")).toBe(2);
  });
});

describe("a read in a lane", () => {
  it("asked after a change in its lane does not share the read asked before the change", async () => {
    const core = aCoreAnsweringWhenTold();
    const before = commands.personaGrantsHeld("/p", 1);
    await tick();
    const change = commands.allowPersonaGrants("/p", 1);
    const after = commands.personaGrantsHeld("/p", 1);
    core.release("persona_grants_held", null);
    await before;
    await tick();
    core.release("allow_persona_grants", true);
    await change;
    await tick();
    expect(core.count("persona_grants_held")).toBe(2);
    core.release("persona_grants_held", { from: 2 });
    expect(await after).toEqual({ status: "ok", data: { from: 2 } });
  });

  it("is the sandbox's state, asked once by every notice at once, and afresh after an offer's answer", async () => {
    const core = aCoreAnsweringWhenTold();
    const atFocus = Array.from({ length: 4 }, () => commands.sandboxState("/p"));
    await tick();
    expect(core.count("sandbox_state")).toBe(1);

    const answer = commands.answerSandboxOffer("/p", true);
    const afterAnswer = commands.sandboxState("/p");
    core.release("sandbox_state", { offer: true });
    for (const one of await Promise.all(atFocus))
      expect(one).toEqual({ status: "ok", data: { offer: true } });
    await tick();
    core.release("answer_sandbox_offer", { offer: false });
    expect(await answer).toEqual({ status: "ok", data: { offer: false } });
    await tick();
    expect(core.count("sandbox_state")).toBe(2);
    core.release("sandbox_state", { offer: false });
    expect(await afterAnswer).toEqual({ status: "ok", data: { offer: false } });
  });

  // In one tick, so the tick-end drop (`withinOneTick`) cannot tell the two reads apart: only
  // the count of the lane's changes in the share key does.
  it("asked after a change in the same tick waits for the change and is sent afresh", async () => {
    const core = aCoreAnsweringWhenTold();
    const before = commands.sandboxState("/p");
    const change = commands.answerSandboxOffer("/p", true);
    const after = commands.sandboxState("/p");
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    core.release("sandbox_state", { offer: true });
    expect(await before).toEqual({ status: "ok", data: { offer: true } });
    await tick();
    expect(core.count("sandbox_state")).toBe(1);
    core.release("answer_sandbox_offer", { offer: false });
    await change;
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
    ["sandboxState", () => commands.sandboxState("/p"), "sandbox_state"],
    ["personaGrantsHeld", () => commands.personaGrantsHeld("/p", 1), "persona_grants_held"],
  ] as const)(
    "%s asked a tick after one still unanswered is sent again, and gets its own answer",
    async (_, ask, cmd) => {
      const core = aCoreAnsweringWhenTold();
      const first = ask();
      await tick();
      const second = ask();
      await tick();
      expect(core.count(cmd)).toBe(2);
      core.releaseOldest(cmd, { read: 1 });
      expect(await first).toEqual({ status: "ok", data: { read: 1 } });
      core.releaseOldest(cmd, { read: 2 });
      expect(await second).toEqual({ status: "ok", data: { read: 2 } });
    },
  );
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

describe("the reads that are shared", () => {
  it("are each one the bindings have", () => {
    const asks = commands as unknown as Record<string, unknown>;
    for (const name of SHARED_READS.keys()) expect(typeof asks[name], name).toBe("function");
  });

  it("include none that is a lane's change, writes a lane's file or waits by design", () => {
    const changes = new Set<string>(Object.values(LANES).flatMap((lane) => lane.changes));
    const writers = new Set(Object.values(WRITERS).flatMap((files) => Object.values(files).flat()));
    for (const name of SHARED_READS.keys()) {
      expect(changes.has(name), name).toBe(false);
      expect(writers.has(name), name).toBe(false);
      expect(WAITS_BY_DESIGN.has(name), name).toBe(false);
    }
  });
});
