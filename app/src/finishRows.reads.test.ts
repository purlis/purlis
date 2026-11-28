// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { commands, type FinishedTurn, type PlaneId } from "./bindings";
import { type ChatStates, type Chats, nothingKnown } from "./chatState";
import { useFinishedTurns } from "./finishRows";

const PLANE = "/plane" as PlaneId;

type Answer = Awaited<ReturnType<typeof commands.finishedTurns>>;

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

afterEach(() => {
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
      newer.answer({ status: "ok", data: [turn(1)] });
      await newer.promise;
    });
    await waitFor(() => expect(result.current).toEqual([turn(1)]));
    await act(async () => {
      older.answer({ status: "ok", data: [turn(0)] });
      await older.promise;
    });
    expect(result.current).toEqual([turn(1)]);
  });

  it("asks again when a turn next ends after a read failed", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValueOnce({ status: "error", error: "the log is busy" })
      .mockResolvedValueOnce({ status: "ok", data: [turn(1)] });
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
      .mockResolvedValueOnce({ status: "ok", data: [turn(1)] });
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
  data: finishesOf(log, sessions),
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
      .mockResolvedValueOnce({ status: "ok", data: [finish(2, 2)] });
    const { chats, move } = chatsOf(statesOf({ 1: 1, 2: undefined }));
    const { result } = renderHook(() => useFinishedTurns(PLANE, chats));
    await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    move(statesOf({ 1: 1, 2: 2 }));
    await waitFor(() => expect(result.current).toEqual([finish(2, 2)]));
    expect(read.mock.calls[1][1]).toEqual([2]);
    await act(async () => {
      older.answer({ status: "ok", data: [finish(1, 1)] });
      await older.promise;
    });
    expect(result.current).toEqual([finish(1, 1), finish(2, 2)]);
  });

  it("asks again for the chats of a failed read when another chat's turn next ends", async () => {
    const read = vi
      .spyOn(commands, "finishedTurns")
      .mockResolvedValueOnce({ status: "error", error: "the log is busy" })
      .mockResolvedValueOnce({ status: "ok", data: [finish(1, 1), finish(2, 2)] });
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
