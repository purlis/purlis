// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  commands,
  type FinishedBlock,
  type FinishedTurn,
  type FinishedTurns,
  type LocksStamp,
  type PlaneId,
} from "./bindings";
import { type ChatStates, type Chats, nothingKnown } from "./chatState";
import { READ_AGAIN_MS, useFinishedTurns } from "./finishRows";

const PLANE = "/plane" as PlaneId;

type Answer = Awaited<ReturnType<typeof commands.finishedTurns>>;

/** The stamp of the Locks every answer here is read under, unless a test moves them. */
const LOCKS = "0000000000000001" as LocksStamp;

/** What `finished_turns` answers: `turns`, read under the Locks `locks` stamps (#8066). */
const of = (turns: FinishedTurn[], locks: LocksStamp = LOCKS): FinishedTurns => ({ turns, locks });

const turn = (blocked: number): FinishedTurn => ({
  session: 3,
  key: `turn-${blocked}`,
  at: 1_700_000_000,
  failed: false,
  blocked,
  blocks: [],
});

/** A store of one chat, whose moves the test makes. */
function chatsOf(first: ChatStates) {
  let states = first;
  const listeners = new Set<() => void>();
  const chats: Chats = {
    plane: PLANE,
    store: {
      subscribe: (listener) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      statesFor: () => states,
    },
  };
  const move = (next: ChatStates) => {
    states = next;
    act(() => listeners.forEach((listener) => listener()));
  };
  return { chats, move };
}

const running = (movedAt: number): ChatStates => ({
  ...nothingKnown,
  bySession: { 3: "running" },
  movedAt: { 3: movedAt },
});

const ended = (movedAt: number): ChatStates => ({
  ...nothingKnown,
  bySession: { 3: "done" },
  movedAt: { 3: movedAt },
});

/** A read that answers when the test says. */
function deferred() {
  let answer: (value: Answer) => void = () => undefined;
  const promise = new Promise<Answer>((resolve) => {
    answer = resolve;
  });
  return { promise, answer };
}

// Each test's hook is unmounted, so no read again it armed fires into the next test's mock.
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("the finish rows' reads (Q263)", () => {
  it("keeps the newest answer when an older read answers after it", async () => {
    const older = deferred();
    const newer = deferred();
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockReturnValueOnce(older.promise)
      .mockReturnValueOnce(newer.promise);
    const { chats, move } = chatsOf(ended(1));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(ended(2));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    await act(async () => {
      newer.answer({ status: "ok", data: of([turn(1)]) });
      await newer.promise;
    });
    await waitFor(() => expect(result.current).toEqual([turn(1)]));
    await act(async () => {
      older.answer({ status: "ok", data: of([turn(0)]) });
      await older.promise;
    });
    expect(result.current).toEqual([turn(1)]);
  });

  it("asks again when a turn next ends after a read failed", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValueOnce({ status: "error", error: "the log is busy" })
      .mockResolvedValueOnce({ status: "ok", data: of([turn(1)]) });
    const { chats, move } = chatsOf(ended(1));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    await act(async () => {
      await Promise.resolve();
    });
    move(ended(2));
    await waitFor(() => expect(result.current).toEqual([turn(1)]));
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("asks again when a turn next ends after a read threw", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockRejectedValueOnce(new Error("gone"))
      .mockResolvedValueOnce({ status: "ok", data: of([turn(1)]) });
    const { chats, move } = chatsOf(ended(1));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    await act(async () => {
      await Promise.resolve();
    });
    move(ended(2));
    await waitFor(() => expect(result.current).toEqual([turn(1)]));
  });

  it("asks nothing when a chat moves within its turn, nor again at the end it is already at", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValue({ status: "error", error: "the log is busy" });
    const { chats, move } = chatsOf(running(1));
    renderHook(() => useFinishedTurns(PLANE, chats));
    for (let at = 2; at < 10; at++) move(running(at));
    move(ended(10));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(ended(10));
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(read).toHaveBeenCalledTimes(1);
  });
});

/** Chats `sessions` at the ends `movedAt` says, or working where it says `undefined`. */
const statesOf = (movedAt: Record<number, number | undefined>): ChatStates => ({
  ...nothingKnown,
  bySession: Object.fromEntries(
    Object.entries(movedAt).map(([session, at]) => [
      session,
      at === undefined ? "running" : "done",
    ]),
  ),
  movedAt: Object.fromEntries(Object.entries(movedAt).map(([session, at]) => [session, at ?? 0])),
});

const finish = (session: number, at: number): FinishedTurn => ({
  session,
  key: `turn-${session}-${at}`,
  at,
  failed: false,
  blocked: 0,
  blocks: [],
});

/** What one read of chats `sessions` answers of `log`, as `finished_turns` does: each named
 *  chat's finishes, in the order named. */
const finishesOf = (log: readonly FinishedTurn[], sessions: readonly number[]) =>
  sessions.flatMap((session) => log.filter((turn) => turn.session === session));

const answerOf = (log: readonly FinishedTurn[], sessions: readonly number[]): Answer => ({
  status: "ok",
  data: of(finishesOf(log, sessions)),
});

describe("the finish rows' reads name only the chats that ended (C3, #7903)", () => {
  it("asks for every chat once, then only for the chat whose turn ended", async () => {
    const log: FinishedTurn[] = [finish(1, 1), finish(2, 1), finish(3, 1)];
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1, 3: undefined }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2, 3]]);
    log.push(finish(2, 2));
    move(statesOf({ 1: 1, 2: 2, 3: undefined }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    expect(read.mock.calls[1][1]).toEqual([2]);
    log.push(finish(3, 3));
    move(statesOf({ 1: 1, 2: 2, 3: 3 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    expect(read.mock.calls[2][1]).toEqual([3]);
    // A chat that starts its turn again is not asked: its finishes change only as it ends.
    move(statesOf({ 1: undefined, 2: 2, 3: 3 }));
    log.push(finish(1, 4));
    move(statesOf({ 1: 4, 2: 2, 3: 3 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(4));
    expect(read.mock.calls[3][1]).toEqual([1]);
    await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2, 3])));
  });

  it("shows what one read of every chat answers, after each turn's end", async () => {
    const log: FinishedTurn[] = [finish(1, 1), finish(4, 1)];
    vi.spyOn(commands, "finishedTurns").mockImplementation(async (_plane, sessions) =>
      answerOf(log, sessions),
    );
    const ends: Record<number, number | undefined> = { 1: 1, 2: undefined, 3: undefined, 4: 1 };
    const { chats, move } = chatsOf(statesOf(ends));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    const all = () => finishesOf(log, [1, 2, 3, 4]);
    await waitFor(() => expect(result.current).toEqual(all()));
    for (const [session, at] of [
      [2, 2],
      [3, 3],
      [2, 4],
      [1, 5],
      [4, 6],
      [3, 7],
    ]) {
      log.push(finish(session, at));
      ends[session] = at;
      move(statesOf(ends));
      await waitFor(() => expect(result.current).toEqual(all()));
    }
  });

  it("keeps a chat's answer from an older read when a newer read named another chat", async () => {
    const older = deferred();
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockReturnValueOnce(older.promise)
      .mockResolvedValueOnce({ status: "ok", data: of([finish(2, 2)]) });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: undefined }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(statesOf({ 1: 1, 2: 2 }));
    await waitFor(() => expect(result.current).toEqual([finish(2, 2)]));
    expect(read.mock.calls[1][1]).toEqual([2]);
    await act(async () => {
      older.answer({ status: "ok", data: of([finish(1, 1)]) });
      await older.promise;
    });
    expect(result.current).toEqual([finish(1, 1), finish(2, 2)]);
  });

  it("asks again for the chats of a failed read when another chat's turn next ends", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValueOnce({ status: "error", error: "the log is busy" })
      .mockResolvedValueOnce({ status: "ok", data: of([finish(1, 1), finish(2, 2)]) });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: undefined }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    await act(async () => {
      await Promise.resolve();
    });
    move(statesOf({ 1: 1, 2: 2 }));
    await waitFor(() => expect(result.current).toEqual([finish(1, 1), finish(2, 2)]));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([
      [1, 2],
      [1, 2],
    ]);
  });
});

describe("a read that comes before the log has the chat's end (C3 review, B1)", () => {
  it("asks the chat again a moment later, and shows its finish then", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesOf({ 1: 1 }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(result.current).toEqual(log));
      // The chat ends, and the read answers before the host has written the line that ended it.
      move(statesOf({ 1: 2 }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      log.push(finish(1, 2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      await waitFor(() => expect(result.current).toEqual(log));
      expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1], [1], [1]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("names the chat again at the next read, whichever chat's turn ends, until its finish shows", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1 }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(result.current).toEqual(log));
      move(statesOf({ 1: 2, 2: 1 }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      // Its read again comes before the line too.
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
      log.push(finish(1, 2), finish(2, 3));
      move(statesOf({ 1: 2, 2: 3 }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(4));
      expect(read.mock.calls[3][1]).toEqual([1, 2]);
      await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2])));
      // Read through, it is not named again.
      move(statesOf({ 1: 2, 2: 4 }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(5));
      expect(read.mock.calls[4][1]).toEqual([2]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks a chat again only once at one end", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf([finish(1, 1)], sessions));
      const { chats, move } = chatsOf(statesOf({ 1: 1 }));
      renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      move(statesOf({ 1: 2 }));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 5);
      });
      expect(read).toHaveBeenCalledTimes(3);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("the finish rows' reads, at their edges (C3 review, SF4)", () => {
  it("lets go of a chat the window no longer knows, and asks it again once known again", async () => {
    const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    move(statesOf({ 1: 1 }));
    log.push(finish(1, 2));
    move(statesOf({ 1: 2 }));
    await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1])));
    move(statesOf({ 1: 2, 2: 1 }));
    log.push(finish(1, 3));
    move(statesOf({ 1: 3, 2: 1 }));
    await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2])));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [1], [1, 2]]);
  });

  it("keeps no answer that comes for a chat let go of while it was read", async () => {
    const first = deferred();
    const again = deferred();
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(again.promise)
      .mockResolvedValueOnce({ status: "ok", data: of([finish(1, 2)]) });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(statesOf({ 1: 1 }));
    await act(async () => {
      first.answer({ status: "ok", data: of([finish(1, 1), finish(2, 1)]) });
      await first.promise;
    });
    await waitFor(() => expect(result.current).toEqual([finish(1, 1)]));
    // Known again, it is asked; before that answers, another chat's answer shows nothing of it.
    move(statesOf({ 1: 1, 2: 1 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    move(statesOf({ 1: 2, 2: 1 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [2], [1]]);
    await waitFor(() => expect(result.current).toEqual([finish(1, 2)]));
  });

  it("counts an answer that is no list as none, and asks it no more", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockResolvedValueOnce({ status: "ok", data: of([finish(1, 1)]) })
        .mockResolvedValue({ status: "ok", data: null as unknown as FinishedTurns });
      const { chats, move } = chatsOf(statesOf({ 1: 1, 2: undefined }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(result.current).toEqual([finish(1, 1)]));
      move(statesOf({ 1: 2, 2: undefined }));
      await waitFor(() => expect(result.current).toEqual([]));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 2);
      });
      move(statesOf({ 1: 2, 2: 3 }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
      expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [1], [2]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks every chat of a read that threw again when a turn next ends", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValueOnce({ status: "ok", data: of([finish(1, 1)]) })
      .mockRejectedValueOnce(new Error("gone"))
      .mockResolvedValue({ status: "ok", data: of([finish(1, 2), finish(2, 2), finish(3, 3)]) });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: undefined, 3: undefined }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(statesOf({ 1: 2, 2: 2, 3: undefined }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    await act(async () => {
      await Promise.resolve();
    });
    move(statesOf({ 1: 2, 2: 2, 3: 3 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([
      [1, 2, 3],
      [1, 2],
      [1, 2, 3],
    ]);
    await waitFor(() => expect(result.current).toEqual([finish(1, 2), finish(2, 2), finish(3, 3)]));
  });
});

/** Chats `sessions`, each in the state at the time `moves` says. */
const statesIn = (moves: Record<number, [string, number]>): ChatStates => ({
  ...nothingKnown,
  bySession: Object.fromEntries(
    Object.entries(moves).map(([session, [state]]) => [session, state]),
  ) as ChatStates["bySession"],
  movedAt: Object.fromEntries(Object.entries(moves).map(([session, [, at]]) => [session, at])),
});

/** The reads of `read` that named chat `session`. */
const naming = (read: { mock: { calls: [unknown, readonly number[]][] } }, session: number) =>
  read.mock.calls.filter(([, sessions]) => sessions.includes(session)).length;

/** Lets chat 2 end at `at`, logging its finish, chat 1 at `one`, and waits for its read. */
const otherEnds = async (
  read: { mock: { calls: unknown[] } },
  log: FinishedTurn[],
  move: (next: ChatStates) => void,
  one: [string, number],
  at: number,
) => {
  const calls = read.mock.calls.length;
  move(statesIn({ 1: one, 2: ["running", at - 1] }));
  log.push(finish(2, at));
  move(statesIn({ 1: one, 2: ["done", at] }));
  await waitFor(() => expect(read.mock.calls.length).toBe(calls + 1));
};

describe("an end that logs no finish costs a bounded number of reads (C3 review 2, B1)", () => {
  it("names a chat that exits cleanly once, never at a later read", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["waiting", 1], 2: ["done", 1] }));
      renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // It exits cleanly: waiting to done, a new end the log writes no finish for.
      move(statesIn({ 1: ["done", 2], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 3);
      });
      for (const at of [10, 20, 30]) await otherEnds(read, log, move, ["done", 2], at);
      expect(naming(read, 1)).toBe(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("names a chat that asks mid-turn at most twice more, then never again", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["done", 1], 2: ["done", 1] }));
      renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // Its turn runs, and it asks the person mid-turn: an end the log writes no finish for.
      move(statesIn({ 1: ["running", 2], 2: ["done", 1] }));
      move(statesIn({ 1: ["waiting", 3], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 3);
      });
      expect(read).toHaveBeenCalledTimes(3);
      for (const at of [10, 20, 30]) await otherEnds(read, log, move, ["waiting", 3], at);
      // At its end, the timed read again, and the next read; none after.
      expect(naming(read, 1)).toBe(1 + 3);
      expect(read.mock.calls.slice(-2).map(([, sessions]) => sessions)).toEqual([[2], [2]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks a chat again a moment later though another chat's read came first (SF2)", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["done", 1], 2: ["done", 1] }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // Chat 1 ends, and its read comes before the line that ended its turn.
      move(statesIn({ 1: ["running", 2], 2: ["done", 1] }));
      move(statesIn({ 1: ["done", 3], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      // Before its read again is due, chat 2 ends, and that read comes before the line too.
      await otherEnds(read, log, move, ["done", 3], 10);
      expect(read.mock.calls[2][1]).toEqual([1, 2]);
      log.push(finish(1, 3));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2])));
      expect(read.mock.calls[3][1]).toEqual([1]);
    } finally {
      vi.useRealTimers();
    }
  });
});

/** A sandbox block of `api.example.com`, whose Allow next time offers `levels`. */
const hostBlock = (levels: FinishedBlock["allow_levels"]): FinishedBlock => ({
  source: "sandbox",
  qualifier: null,
  target_kind: "host",
  target: "api.example.com",
  harness: "claude",
  allow_levels: levels,
});

describe("a finish row's levels follow a Locks change (#8066)", () => {
  const OPEN: FinishedBlock["allow_levels"] = ["once", "you", "chat", "project"];
  const LOCKED: FinishedBlock["allow_levels"] = ["once", "you", "chat"];
  const MOVED = "0000000000000002" as LocksStamp;
  /** Chat 1 idle at a blocked finish, chat 2 at a finish with no block, read under `locks`. */
  const logUnder = (levels: FinishedBlock["allow_levels"]): FinishedTurn[] => [
    { ...finish(1, 1), blocked: 1, blocks: [hostBlock(levels)] },
    finish(2, 1),
  ];

  it("asks a blocked chat again once a read says the Locks moved, and its levels follow", async () => {
    let locks = LOCKS;
    let log = logUnder(OPEN);
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions) => ({
        status: "ok",
        data: of(finishesOf(log, sessions), locks),
      }));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1, 3: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    // The Locks change while chat 1 is idle: nothing is asked until a read.
    locks = MOVED;
    log = [...logUnder(LOCKED), finish(3, 2)];
    move(statesOf({ 1: 1, 2: 1, 3: 2 }));
    await waitFor(() => expect(result.current).toEqual(log));
    // Chat 3's end names chat 3; its answer's stamp moved, so the one chat holding a block is
    // asked again, and chat 2, whose finishes offer no level, is not.
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2, 3], [3], [1]]);
  });

  it("asks no chat again while the Locks stay as they were", async () => {
    const log = logUnder(OPEN);
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1, 3: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    log.push(finish(3, 2));
    move(statesOf({ 1: 1, 2: 1, 3: 2 }));
    await waitFor(() => expect(result.current).toEqual(log));
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2, 3], [3]]);
  });

  it("asks a blocked chat again once, not at every read, after the Locks moved", async () => {
    let locks = LOCKS;
    let log = logUnder(OPEN);
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions) => ({
        status: "ok",
        data: of(finishesOf(log, sessions), locks),
      }));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1, 3: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    locks = MOVED;
    log = [...logUnder(LOCKED), finish(3, 2)];
    move(statesOf({ 1: 1, 2: 1, 3: 2 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    log.push(finish(3, 3));
    move(statesOf({ 1: 1, 2: 1, 3: 3 }));
    await waitFor(() => expect(result.current).toEqual(log));
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2, 3], [3], [1], [3]]);
  });

  it("goes by the newest read's stamp, never an older read's that answers after it", async () => {
    /** Chats 1 and 2, each idle at a blocked finish, read under `levels`. */
    const bothUnder = (levels: FinishedBlock["allow_levels"]): FinishedTurn[] => [
      { ...finish(1, 1), blocked: 1, blocks: [hostBlock(levels)] },
      { ...finish(2, 1), blocked: 1, blocks: [hostBlock(levels)] },
    ];
    const older = deferred();
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockReturnValueOnce(older.promise)
      .mockImplementation(async (_plane, sessions) => ({
        status: "ok",
        data: of(finishesOf(bothUnder(LOCKED), sessions), MOVED),
      }));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(statesOf({ 1: 2, 2: 1 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    // The first read, sent before the Locks moved, answers last: chat 2's answer is under the
    // older Locks, so chat 2 is asked again, and chat 1, held under the newest, is not.
    await act(async () => {
      older.answer({ status: "ok", data: of(bothUnder(OPEN), LOCKS) });
      await older.promise;
    });
    await waitFor(() => expect(result.current).toEqual(bothUnder(LOCKED)));
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [1], [2]]);
  });

  it("does not ask again a chat a later read is already asking", async () => {
    const log = [{ ...finish(1, 1), blocked: 1, blocks: [hostBlock(OPEN)] }, finish(2, 1)];
    const second = deferred();
    const third = deferred();
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementationOnce(async (_plane, sessions) => answerOf(log, sessions))
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(third.promise)
      .mockImplementation(async (_plane, sessions) => ({
        status: "ok",
        data: of(finishesOf(log, sessions), MOVED),
      }));
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    move(statesOf({ 1: 1, 2: 2 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
    move(statesOf({ 1: 2, 2: 2 }));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    // Chat 2's read says the Locks moved while chat 1's own end is still being read.
    await act(async () => {
      second.answer({ status: "ok", data: of(finishesOf(log, [2]), MOVED) });
      await second.promise;
    });
    await act(async () => {
      third.answer({ status: "ok", data: of(finishesOf(log, [1]), MOVED) });
      await third.promise;
    });
    await act(async () => {
      await new Promise((done) => setTimeout(done, 20));
    });
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [2], [1]]);
  });

  it("asks a blocked chat again at the next end when its read after a Locks change fails", async () => {
    let locks = LOCKS;
    let log = logUnder(OPEN);
    let failOnce = true;
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockImplementation(async (_plane, sessions): Promise<Answer> => {
        if (locks === MOVED && failOnce && sessions.length === 1 && sessions[0] === 1) {
          failOnce = false;
          return { status: "error", error: "the log is busy" };
        }
        return { status: "ok", data: of(finishesOf(log, sessions), locks) };
      });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: 1, 3: 1 }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(result.current).toEqual(log));
    locks = MOVED;
    log = [...logUnder(LOCKED), finish(3, 2)];
    move(statesOf({ 1: 1, 2: 1, 3: 2 }));
    // Chat 3's answer says the Locks moved; chat 1's read again fails.
    await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
    log.push(finish(3, 3));
    move(statesOf({ 1: 1, 2: 1, 3: 3 }));
    // The next end names chat 1 again, and its levels follow.
    await waitFor(() => expect(result.current).toEqual(log));
    expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2, 3], [3], [1], [1, 3]]);
  });

  it("leaves a held chat to its timed read when another chat's answer says the Locks moved", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      let locks = LOCKS;
      const log: FinishedTurn[] = [
        { ...finish(1, 1), blocked: 1, blocks: [hostBlock(OPEN)] },
        finish(2, 1),
        finish(3, 1),
      ];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => ({
          status: "ok",
          data: of(finishesOf(log, sessions), locks),
        }));
      const at = (one: [string, number], two: [string, number], three: [string, number]) =>
        statesIn({ 1: one, 2: two, 3: three });
      const { chats, move } = chatsOf(at(["done", 1], ["done", 1], ["done", 1]));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // Chat 1 ends, and its read comes before the line that ended its turn: the timed read
      // again is armed.
      move(at(["running", 2], ["done", 1], ["done", 1]));
      move(at(["done", 3], ["done", 1], ["done", 1]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      // Chat 2 ends; its read names chat 1 too, short again, so chat 1 is held.
      move(at(["done", 3], ["running", 9], ["done", 1]));
      log.push(finish(2, 10));
      move(at(["done", 3], ["done", 10], ["done", 1]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
      expect(read.mock.calls[2][1]).toEqual([1, 2]);
      // Chat 3 ends under moved Locks: chat 1 holds a block under the older ones, but is held.
      locks = MOVED;
      move(at(["done", 3], ["done", 10], ["running", 19]));
      log.push(finish(3, 20));
      move(at(["done", 3], ["done", 10], ["done", 20]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(4));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS / 4);
      });
      // Not named before its timed read.
      expect(read).toHaveBeenCalledTimes(4);
      log[0] = { ...finish(1, 1), blocked: 1, blocks: [hostBlock(LOCKED)] };
      log.push(finish(1, 3));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      // The timed read names it last, reads its line, and its levels follow the Locks.
      await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2, 3])));
      expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([
        [1, 2, 3],
        [1],
        [1, 2],
        [3],
        [1],
      ]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("the bound on a short end holds strictly (#8092)", () => {
  it("names a chat waiting mid-turn at most twice more though other chats end 500 ms apart", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["done", 1], 2: ["done", 1] }));
      renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      move(statesIn({ 1: ["running", 2], 2: ["done", 1] }));
      move(statesIn({ 1: ["waiting", 3], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      // Chat 2 ends every 500 ms; the timed read again of chat 1 fires during the second wait.
      for (const at of [10, 20, 30, 40, 50, 60]) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(READ_AGAIN_MS / 2);
        });
        await otherEnds(read, log, move, ["waiting", 3], at);
      }
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 3);
      });
      // At its end, and at two more reads, whichever came first; none after.
      expect(naming(read, 1)).toBe(1 + 3);
      expect(read.mock.calls.slice(-3).map(([, sessions]) => sessions)).toEqual([[2], [2], [2]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks a chat again whose first read lost the race to the log", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      // Seen working before any read: its end is the first time it is asked.
      const { chats, move } = chatsOf(statesIn({ 1: ["running", 1] }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      move(statesIn({ 1: ["done", 2] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      log.push(finish(1, 2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      await waitFor(() => expect(result.current).toEqual(log));
      expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1], [1]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("names a chat that moves from not known to waiting once, for its move alone", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["unknown", 1], 2: ["done", 1] }));
      renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // A chat starting: the window learns its state, and nothing ended a turn.
      move(statesIn({ 1: ["waiting", 2], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS * 3);
      });
      for (const at of [10, 20]) await otherEnds(read, log, move, ["waiting", 2], at);
      // At the first read of every chat and at its move; none after.
      expect(naming(read, 1)).toBe(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks again a chat that moves from not known straight to failed", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(2, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const { chats, move } = chatsOf(statesIn({ 1: ["unknown", 1], 2: ["done", 1] }));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // A harness with no state hook exits non-zero: its failed run is logged after the move.
      move(statesIn({ 1: ["failed", 2], 2: ["done", 1] }));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      log.push(finish(1, 2));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2])));
      expect(read.mock.calls.map(([, sessions]) => sessions)).toEqual([[1, 2], [1], [1]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("names a chat for the last time no earlier than its timed read, however fast others end", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const log: FinishedTurn[] = [finish(1, 1), finish(2, 1), finish(3, 1)];
      const read = vi
        .spyOn(commands, "finishedTurns")
        .mockImplementation(async (_plane, sessions) => answerOf(log, sessions));
      const at = (one: [string, number], two: [string, number], three: [string, number]) =>
        statesIn({ 1: one, 2: two, 3: three });
      const { chats, move } = chatsOf(at(["done", 1], ["done", 1], ["done", 1]));
      const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
      // Chat 1 ends, and its read comes before the line that ended its turn.
      move(at(["running", 2], ["done", 1], ["done", 1]));
      move(at(["done", 3], ["done", 1], ["done", 1]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
      // Chats 2 and 3 end in the next frames, each read short of chat 1's line too.
      move(at(["done", 3], ["running", 9], ["done", 1]));
      log.push(finish(2, 10));
      move(at(["done", 3], ["done", 10], ["done", 1]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(3));
      move(at(["done", 3], ["done", 10], ["running", 19]));
      log.push(finish(3, 20));
      move(at(["done", 3], ["done", 10], ["done", 20]));
      await waitFor(() => expect(read).toHaveBeenCalledTimes(4));
      // Chat 1's line is written 240 ms after its end.
      await act(async () => {
        await vi.advanceTimersByTimeAsync(240);
      });
      log.push(finish(1, 3));
      await act(async () => {
        await vi.advanceTimersByTimeAsync(READ_AGAIN_MS);
      });
      // The timed read again names it last, and reads its line.
      await waitFor(() => expect(result.current).toEqual(finishesOf(log, [1, 2, 3])));
      expect(read.mock.calls.at(-1)?.[1]).toEqual([1]);
    } finally {
      vi.useRealTimers();
    }
  });
});
