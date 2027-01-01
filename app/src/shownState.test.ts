// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import type { OpenChat, OwnWork } from "./bindings";
import { rankOf } from "./chatsList";
import { rowFactsOf, shownState, taskFactsOf, type Facts, type TaskFacts } from "./shownState";
import { taskBucketOf } from "./taskBuckets";
import { TOKENS } from "./theme/theme";

/**
 * **What a chat's row says it is doing** (#1484): one word and one shape, derived in one place
 * from the board's state, the needs-you queue and a task's own record.
 *
 * Every input here is one the core sends: the queue is its word for "the person has the next
 * move", a task's `report` is `owed`, `sent` or `failed` (written in its place), and `outcome`
 * is its dispatch record's word.
 */

const OWED: TaskFacts = { report: "owed", outcome: null, asking: null, request: null };
const sent = (outcome: string | null): TaskFacts => ({
  report: "sent",
  outcome,
  asking: null,
  request: null,
});
/** Purlis wrote the report in the task's place: it died (`failed`), or was stopped. */
const inItsPlace = (outcome: string | null): TaskFacts => ({
  report: "failed",
  outcome,
  asking: null,
  request: null,
});
/** It reported while its request was open, and waits on that request. */
const waitsOn = (request: number): TaskFacts => ({ ...sent(null), request });

/** A chat on Claude Code the person started, unless `more` says otherwise. */
function of(more: Partial<Facts>): Facts {
  return { board: "running", needsYou: false, task: null, harness: "Claude Code", ...more };
}

const said = (more: Partial<Facts>) => {
  const shown = shownState(of(more));
  return shown === undefined ? undefined : `${shown.shape} ${shown.word}`;
};

describe("a chat the person started", () => {
  it("is working while its turn runs", () => {
    expect(said({ board: "running" })).toBe("ring working");
  });

  it("needs you once its turn has ended", () => {
    expect(said({ board: "waiting", needsYou: true })).toBe("hand needs you");
  });

  it("is idle, with no hand, once its turn has ended and it is not asking for the person", () => {
    // Ignored until it asks again, say: the queue is what raises the hand, here as everywhere.
    expect(said({ board: "waiting", needsYou: false })).toBe("pause idle");
  });

  it("needs you when the app raised a need its own state does not say", () => {
    expect(said({ board: "running", needsYou: true })).toBe("hand needs you");
  });

  it("reads hibernated once the person hibernated it, over how its turn ended (#7630)", () => {
    expect(said({ board: "waiting", hibernated: true })).toBe("pause hibernated");
    expect(said({ board: "waiting", hibernated: true, leftWork: false })).toBe("pause hibernated");
    // Idle's mark until Hibernated is a Chat state of its own (SC-4i, #7638).
    expect(shownState(of({ board: "waiting", hibernated: true })).mark).toBe("idle");
    // The person's next move is still above it.
    expect(said({ board: "waiting", hibernated: true, needsYou: true })).toBe("hand needs you");
  });

  it("is done or failed as its program ended", () => {
    expect(said({ board: "done" })).toBe("tick done");
    expect(said({ board: "failed" })).toBe("cross failed");
  });
});

describe("a chat in the needs-you queue", () => {
  it("needs you whatever else is true of it, as the title bar's list says", () => {
    // A reported task the person typed in, whose new turn has ended or stopped on a prompt.
    expect(said({ needsYou: true, board: "waiting", task: sent("done") })).toBe("hand needs you");
    expect(said({ needsYou: true, board: "running", task: sent("failed") })).toBe("hand needs you");
    // A task with a question open that has stopped on a permission prompt: the person is the
    // one it waits on.
    expect(said({ needsYou: true, task: { ...OWED, asking: "steward 4" } })).toBe("hand needs you");
    // One that owes its report, and one purlis reported for.
    expect(said({ needsYou: true, board: "waiting", task: OWED })).toBe("hand needs you");
    expect(said({ needsYou: true, task: inItsPlace("failed") })).toBe("hand needs you");
  });
});

describe("a task", () => {
  it("is working while its turn runs", () => {
    expect(said({ task: OWED })).toBe("ring working");
  });

  it("is asking the chat that dispatched it, by that chat's name, while its question is open", () => {
    expect(said({ task: { ...OWED, asking: "steward 4" } })).toBe("question asking steward 4");
    // Its turn has ended on the question, and the person ignored it: it waits on that chat.
    expect(said({ task: { ...OWED, asking: "steward 4" }, board: "waiting" })).toBe(
      "question asking steward 4",
    );
  });

  it("says how it reported once its turn has ended, however that turn ended", () => {
    for (const board of ["waiting", "done", "failed", "unknown"] as const) {
      expect(said({ board, task: sent("done") })).toBe("tick done");
      expect(said({ board, task: sent("failed") })).toBe("cross failed");
      expect(said({ board, task: sent("cancelled") })).toBe("dash cancelled");
    }
  });

  it("is working again when the person has it run another turn after its report", () => {
    expect(said({ board: "running", task: sent("done") })).toBe("ring working");
    expect(said({ board: "running", task: sent(null) })).toBe("ring working");
  });

  it("says a report purlis made from its last message as that, and counts it as come to nothing", () => {
    // #1981: its turns ended without a report, and purlis sent what it last said.
    expect(said({ board: "waiting", task: sent("last_message") })).toBe(
      "triangle a report purlis made from its last message",
    );
  });

  it("reads failed when it reported that it could not go on", () => {
    expect(said({ board: "waiting", task: sent("blocked") })).toBe("cross failed");
  });

  it("says only that it reported when how is not known, and guesses no outcome", () => {
    expect(said({ board: "waiting", task: sent(null) })).toBe("dot reported");
    expect(said({ board: "waiting", task: sent("a word of later") })).toBe("dot reported");
    expect(said({ board: "waiting", task: sent("constructor") })).toBe("dot reported");
  });

  it("ended without a report: by its record, or by its program ending while it owed one", () => {
    expect(said({ task: inItsPlace("failed") })).toBe("triangle ended without a report");
    // No record says how: still not a guess that it was stopped.
    expect(said({ task: inItsPlace(null) })).toBe("triangle ended without a report");
    expect(said({ task: OWED, board: "done" })).toBe("triangle ended without a report");
    expect(said({ task: OWED, board: "failed" })).toBe("triangle ended without a report");
  });

  it("says in its own word and shape which way the person ended it, and never cancelled", () => {
    // #1488. Who ended it and which way are the core's fact, sent as the record's outcome.
    for (const board of ["done", "failed", "waiting", "unknown", undefined] as const) {
      // Closed: the report was written in its place. Stopped: it sent its one short report.
      expect(said({ board, task: inItsPlace("closed_by_person") })).toBe("octagon closed by you");
      expect(said({ board, task: sent("stopped_by_person") })).toBe("square stopped by you");
      // A record from before the way was kept: the person ended it, read as closed.
      expect(said({ board, task: inItsPlace("stopped") })).toBe("octagon closed by you");
    }
    // A stopped task still in the turn that sent its report is working, as any reported one.
    expect(said({ board: "running", task: sent("stopped_by_person") })).toBe("ring working");
    // What a task reports of itself is never one of these: its outcome is one of four words.
    expect(said({ board: "waiting", task: sent("cancelled") })).toBe("dash cancelled");
    // And both are over: a folded session counts them, and neither is at work.
    const kind = (task: TaskFacts) =>
      shownState({ board: "done", needsYou: false, task, harness: null })?.kind;
    expect(kind(inItsPlace("closed_by_person"))).toBe("closed-by-you");
    expect(kind(sent("stopped_by_person"))).toBe("stopped-by-you");
  });

  it("says a task purlis stopped at a limit the person set in its own words, never as theirs", () => {
    // #1512. The app's fact, sent as the record's outcome, with or without its short report.
    for (const board of ["done", "failed", "waiting", undefined] as const) {
      expect(said({ board, task: sent("stopped_at_limit") })).toBe(
        "square stopped at its time limit",
      );
      expect(said({ board, task: inItsPlace("stopped_at_limit") })).toBe(
        "square stopped at its time limit",
      );
    }
    const kind = (task: TaskFacts) =>
      shownState({ board: "done", needsYou: false, task, harness: null })?.kind;
    expect(kind(sent("stopped_at_limit"))).toBe("stopped-at-limit");
    // A task below one stopped at its time limit says it went with the task above it.
    expect(said({ board: "done", task: sent("stopped_with_above") })).toBe(
      "square stopped with the task above it",
    );
    // #1457: a task stopped because its session reached its token limit says that limit.
    expect(said({ board: "done", task: sent("stopped_at_token_limit") })).toBe(
      "square stopped at its session's token limit",
    );
    expect(kind(sent("stopped_at_token_limit"))).toBe("stopped-at-limit");
  });

  it("is told from a chat waiting on the person by word and by shape, with colour removed", () => {
    const waiting = shownState(of({ board: "waiting", needsYou: true }));
    // Its turn ended after its report: the board says `waiting` of it too, and the core keeps
    // it out of the queue.
    for (const outcome of ["done", "failed", "cancelled"]) {
      const finished = shownState(of({ board: "waiting", task: sent(outcome) }));
      expect(finished?.word).not.toBe(waiting?.word);
      expect(finished?.shape).not.toBe(waiting?.shape);
    }
  });
});

describe("a task that waits on its request (#10654)", () => {
  it("says which request, with Waiting's mark, and never done or idle", () => {
    const shown = shownState(of({ board: "waiting", task: waitsOn(12) }));
    expect(shown).toMatchObject({
      kind: "waiting-on-request",
      word: "waiting on request 12",
      shape: "hourglass",
      token: "state.waiting",
      mark: "waiting",
    });
  });

  it("says so asleep too, and whatever its program was last heard doing", () => {
    for (const board of ["waiting", "done", "failed", "unknown", undefined] as const)
      expect(said({ board, hibernated: true, task: waitsOn(12) }), String(board)).toBe(
        "hourglass waiting on request 12",
      );
  });

  it("says that it asks its asker first, since the answer is what it needs next (#10659)", () => {
    const asks = { ...waitsOn(12), asking: "steward 4" };
    expect(said({ board: "waiting", task: asks })).toBe("question asking steward 4");
  });

  it("is working while a fix it was sent runs, and needs you where it asks the person", () => {
    expect(said({ board: "running", task: waitsOn(12) })).toBe("ring working");
    expect(said({ board: "waiting", needsYou: true, task: waitsOn(12) })).toBe("hand needs you");
  });

  it("is read from its record, and a task that waits on none reads as it did", () => {
    const from = {
      chat: 4,
      name: "steward 4",
      workspace: "alpha",
      task: true,
      tab: false,
      reported: true,
      unreported: false,
    };
    const facts = (more: object) =>
      rowFactsOf({ from: { ...from, ...more }, harness: null, card: null });
    expect(facts({ request: 12 }).request).toBe(12);
    expect(facts({}).request).toBeNull();
    expect(said({ board: "waiting", task: sent("done") })).toBe("tick done");
  });
});

describe("a harness purlis has heard nothing from", () => {
  it("says the program is running and what is not known, by the harness's name", () => {
    expect(said({ board: "unknown", harness: "opencode" })).toBe(
      "unseen running (no detail from opencode)",
    );
    expect(said({ board: "unknown", harness: "opencode", task: OWED })).toBe(
      "unseen running (no detail from opencode)",
    );
  });

  it("names no harness where none is known", () => {
    expect(said({ board: "unknown", harness: null })).toBe("unseen running (no detail)");
  });

  it("still says what the app itself knows", () => {
    expect(said({ board: "unknown", harness: "opencode", needsYou: true })).toBe("hand needs you");
    expect(said({ board: "unknown", harness: "opencode", task: inItsPlace("failed") })).toBe(
      "triangle ended without a report",
    );
  });
});

describe("a shell tab", () => {
  it("says it can't tell until something reports a state for it (#6012)", () => {
    expect(shownState(of({ board: undefined, harness: null })).mark).toBe("cant-tell");
  });
});

describe("every state", () => {
  const each: Partial<Facts>[] = [
    { board: "running" },
    { board: "waiting", needsYou: true },
    { task: { ...OWED, asking: "steward 4" } },
    { board: "waiting", task: sent("done") },
    { board: "waiting", task: sent("failed") },
    { board: "waiting", task: sent("cancelled") },
    { task: inItsPlace("failed") },
    { board: "unknown" },
    { board: "waiting" },
    { board: "waiting", task: sent(null) },
  ];

  it("has a word and a shape of its own", () => {
    const shown = each.map((facts) => shownState(of(facts)));
    expect(new Set(shown.map((one) => one?.shape)).size).toBe(each.length);
    expect(new Set(shown.map((one) => one?.word)).size).toBe(each.length);
    expect(new Set(shown.map((one) => one?.kind)).size).toBe(each.length);
  });

  it("is coloured by a token of the theme, and finished ones are the muted grey", () => {
    for (const facts of each) expect(TOKENS).toContain(shownState(of(facts))?.token);
    expect(shownState(of(each[3]))?.token).toBe("text.muted");
    expect(shownState(of(each[5]))?.token).toBe("text.muted");
  });
});

describe("a chat whose turn has ended while tasks below it work (#1491)", () => {
  it("says it is waiting on them, and how many, in the working colour and a shape of its own", () => {
    const shown = shownState(of({ board: "waiting", tasksAtWork: 2 }));
    expect(shown).toMatchObject({
      kind: "waiting-on-tasks",
      word: "waiting on 2 tasks",
      shape: "hourglass",
      token: "state.running",
    });
    expect(shownState(of({ board: "waiting", tasksAtWork: 1 }))?.word).toBe("waiting on 1 task");
  });

  it("is told from a chat waiting on the person by word and by shape, with colour removed", () => {
    const onTasks = shownState(of({ board: "waiting", tasksAtWork: 2 }));
    const onYou = shownState(of({ board: "waiting", needsYou: true, tasksAtWork: 2 }));
    expect(onYou?.word).toBe("needs you");
    expect(onTasks?.word).not.toBe(onYou?.word);
    expect(onTasks?.shape).not.toBe(onYou?.shape);
  });

  it("sits below needs you and above idle", () => {
    // Needs you wins, whatever its tasks are doing: a prompt, or a task of its that failed.
    expect(said({ board: "waiting", needsYou: true, tasksAtWork: 3 })).toBe("hand needs you");
    expect(said({ board: "running", needsYou: true, tasksAtWork: 3 })).toBe("hand needs you");
    // With none at work it is idle, as before.
    expect(said({ board: "waiting", tasksAtWork: 0 })).toBe("pause idle");
    expect(said({ board: "waiting" })).toBe("pause idle");
  });

  it("is working while its own turn runs, whatever is below it", () => {
    expect(said({ board: "running", tasksAtWork: 2 })).toBe("ring working");
  });

  it("is a task's own state too, below how it reported and whom it is asking", () => {
    expect(said({ board: "waiting", task: OWED, tasksAtWork: 1 })).toBe(
      "hourglass waiting on 1 task",
    );
    // It reported: how it ended is said, though a task it started still works.
    expect(said({ board: "waiting", task: sent("done"), tasksAtWork: 1 })).toBe("tick done");
    // Paused on its asker's answer: that is what it waits on first.
    expect(said({ board: "waiting", task: { ...OWED, asking: "steward 1" }, tasksAtWork: 1 })).toBe(
      "question asking steward 1",
    );
  });

  it("has a shape and a word no other state has", () => {
    const others = [
      of({ board: "running" }),
      of({ board: "waiting", needsYou: true }),
      of({ board: "waiting" }),
      of({ board: "waiting", task: { ...OWED, asking: "steward 1" } }),
      of({ board: "waiting", task: sent("done") }),
      of({ board: "waiting", task: sent("failed") }),
      of({ board: "waiting", task: sent("cancelled") }),
      of({ board: "waiting", task: sent(null) }),
      of({ board: "waiting", task: inItsPlace(null) }),
      of({ board: "unknown" }),
    ].map((facts) => shownState(facts));
    const waiting = shownState(of({ board: "waiting", tasksAtWork: 2 }));
    expect(others.map((one) => one?.shape)).not.toContain(waiting?.shape);
    expect(others.map((one) => one?.kind)).not.toContain(waiting?.kind);
  });
});

describe("what a task's record says of it", () => {
  const chat = (from: OpenChat["from"]): Pick<OpenChat, "from"> => ({ from });
  const from = {
    chat: 4,
    name: "steward 4",
    workspace: "alpha",
    task: true,
    tab: false,
    reported: false,
    unreported: false,
  };

  it("is nothing for a chat the person started, and for a handoff", () => {
    expect(taskFactsOf(chat(null))).toBeNull();
    expect(taskFactsOf(chat({ ...from, task: false, tab: true }))).toBeNull();
  });

  it("is a report owed, sent with its outcome, or written in its place with the record's word", () => {
    expect(taskFactsOf(chat(from))).toEqual(OWED);
    expect(taskFactsOf(chat({ ...from, reported: true, outcome: "cancelled" }))).toEqual(
      sent("cancelled"),
    );
    expect(taskFactsOf(chat({ ...from, unreported: true, outcome: "stopped" }))).toEqual(
      inItsPlace("stopped"),
    );
    expect(taskFactsOf(chat({ ...from, unreported: true }))).toEqual(inItsPlace(null));
  });

  it("says nothing of a question, which the asks registry holds (#4564)", () => {
    // An older core's flag is never read: the list fills the question in from the registry.
    const asking = chat({ ...from, asking: true } as typeof from);
    expect(taskFactsOf(asking)?.asking).toBeNull();
    expect(rowFactsOf({ ...asking, harness: "claude", card: null }).asking).toBeNull();
  });
});

// The count itself is `taskBuckets.taskBucketOf`, the one rule every surface counts by: these
// hold it against the states the one function gives.
describe("the four counts a session's tasks are summed into (#1488)", () => {
  const bucket = (more: Partial<Facts>) => {
    const shown = shownState(of(more));
    return shown === undefined ? undefined : taskBucketOf(shown.kind);
  };

  it("counts a task the person stopped or closed as done with, never as failed", () => {
    expect(bucket({ board: "done", task: sent("stopped_by_person") })).toBe("done");
    // Its record says no report was sent (`failed`), and it is still not a failure.
    expect(bucket({ board: "done", task: inItsPlace("closed_by_person") })).toBe("done");
    expect(bucket({ board: "done", task: inItsPlace("stopped") })).toBe("done");
    expect(bucket({ board: "waiting", task: sent("done") })).toBe("done");
    expect(bucket({ board: "waiting", task: sent("cancelled") })).toBe("done");
  });

  it("counts failed, blocked and ended without a report as failed", () => {
    expect(bucket({ board: "waiting", task: sent("failed") })).toBe("failed");
    expect(bucket({ board: "waiting", task: sent("blocked") })).toBe("failed");
    expect(bucket({ board: "waiting", task: sent("last_message") })).toBe("failed");
    expect(bucket({ board: "done", task: inItsPlace(null) })).toBe("failed");
    expect(bucket({ board: "failed", task: OWED })).toBe("failed");
  });

  it("counts what is at work as working and what waits on the person as waiting", () => {
    expect(bucket({ board: "running", task: OWED })).toBe("working");
    expect(bucket({ board: "unknown", task: OWED })).toBe("working");
    expect(bucket({ board: "waiting", task: { ...OWED, asking: "steward 1" } })).toBe("working");
    expect(bucket({ board: "waiting", needsYou: true, task: OWED })).toBe("waiting");
    expect(bucket({ board: "waiting", task: OWED })).toBe("waiting");
  });
});

describe("a chat whose turn has ended while work of its own is in flight (#3878)", () => {
  const work = (more: Partial<OwnWork>): OwnWork => ({
    helpers: 0,
    workflows: 0,
    monitors: 0,
    shells: 0,
    ...more,
  });

  it("says what it waits on, in the working colour and the hourglass, and raises no hand", () => {
    expect(shownState(of({ board: "waiting", ownWork: work({ monitors: 2 }) }))).toMatchObject({
      kind: "waiting-on-own-work",
      word: "waiting on 2 monitors",
      shape: "hourglass",
      token: "state.running",
    });
    expect(said({ board: "waiting", ownWork: work({ helpers: 1, shells: 2 }) })).toBe(
      "hourglass waiting on 1 helper and 2 background shells",
    );
    expect(
      said({ board: "waiting", ownWork: work({ workflows: 1, monitors: 1, shells: 1 }) }),
    ).toBe("hourglass waiting on 1 workflow, 1 monitor and 1 background shell");
  });

  it("says when its wake-up of its own is due, on the person's clock", () => {
    const at = Date.UTC(2026, 9, 29, 10, 5) / 1000;
    const clock = new Date(at * 1000).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
    });
    expect(said({ board: "waiting", ownWork: work({ wakes_at: at }) })).toBe(
      `hourglass waiting on a wake-up at ${clock}`,
    );
    expect(said({ board: "waiting", ownWork: work({ monitors: 1, wakes_at: at }) })).toBe(
      `hourglass waiting on 1 monitor and a wake-up at ${clock}`,
    );
  });

  it("sits below needs you and waiting on its tasks, and is never idle", () => {
    const own = work({ shells: 1 });
    expect(said({ board: "waiting", needsYou: true, ownWork: own })).toBe("hand needs you");
    expect(said({ board: "waiting", tasksAtWork: 2, ownWork: own })).toBe(
      "hourglass waiting on 2 tasks",
    );
    expect(said({ board: "waiting", ownWork: own })).not.toBe("pause idle");
    // Its next turn runs: working.
    expect(said({ board: "running", ownWork: own })).toBe("ring working");
  });

  it("counts as at work, never as resting or waiting on the person", () => {
    const shown = shownState(of({ board: "waiting", ownWork: work({ monitors: 1 }) }));
    expect(taskBucketOf(shown?.kind)).toBe("working");
    expect(rankOf(shown?.kind)).toBe(1);
  });
});
