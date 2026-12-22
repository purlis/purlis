// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useContext, useId, useMemo, useRef, useState } from "react";
import { commands, type PassOnShown, type PlaneId, type WaitingShown } from "./bindings";
import { Notice, type NoticeAction } from "./Notice";
import { inertly } from "./sandboxBlocks";
import { NoticeWayGuard, SETTLE_MS } from "./noticeSettle";
import { Button, ButtonRow } from "./ui/button/Button";
import { READS, useHeld } from "./reads";

/** How long a waiting task waits for the person, in minutes (`sandbox::passon::WAITS_FOR`). */
export const WAITS_MINUTES = 10;

/** The time a list is drawn at, read in the render that draws a changed list. */
const drawnAt = () => performance.now();
/** The time a press lands at. */
const pressedAt = () => performance.now();

/** Whether root `one` has a question for the person to answer: asked, or asked and lapsed. */
export function asksThePerson(one: PassOnShown): boolean {
  return one.held === null && (one.state === "asked" || one.state === "lapsed");
}

/**
 * **What root `one`'s tab says of what it passes on** (#7612 part 2), after its level: nothing
 * until it is answered, and nothing under a policy that keeps every task sandboxed.
 */
export function passOnSaid(one: PassOnShown | undefined): string | undefined {
  if (one === undefined || one.held !== null) return undefined;
  const persona = inertly(one.persona);
  if (one.state === "run") return `its ${persona} tasks run without the sandbox too`;
  if (one.state === "kept") return "its tasks run sandboxed";
  return undefined;
}

/**
 * **What root `one`'s row in a chat's menu offers** (#7612 part 2): the answer to change, while
 * no task waits on its question. While one does, the row offers nothing: the question's Notice,
 * which lists the tasks and answers for those it showed, is the one place to answer, so no press
 * answers for a task the person was never shown.
 */
export function passOnRow(
  one: PassOnShown | undefined,
): { persona: string; runs: boolean } | undefined {
  if (one === undefined || one.held !== null || one.waiting.length > 0) return undefined;
  return { persona: one.persona, runs: one.state === "run" };
}

/** **Every root of the project, by session** (#7612 part 2), as the core says them. */
export function usePassOn(plane: PlaneId): ReadonlyMap<number, PassOnShown> {
  const said = useHeld(READS.chatsPassOn(plane));
  // Kept while the answer is: a read that answers the same draws nothing again.
  return useMemo(() => new Map((said ?? []).map((one) => [one.session, one])), [said]);
}

/**
 * **Which of the tasks `ids` joined since the list's first draw `first`** (#9842, #9960), by
 * their numbers: every one not drawn then, so a later change, a Cancel included, never takes a
 * mark away. A task that left is not listed, so it carries none.
 */
export function joinedSince(first: readonly number[], ids: readonly number[]): number[] {
  return ids.filter((one) => !first.includes(one));
}

/**
 * **Which of `waiting` joined after the list was first drawn here** (#9842), by their numbers: a
 * task joining under a name already listed is new too. Empty at the first draw, and kept until
 * the row goes, which it does once the person answers.
 */
function useJoined(waiting: readonly WaitingShown[]): readonly number[] {
  const ids = waiting.map((one) => one.id);
  const listing = ids.join(",");
  const [drawn, setDrawn] = useState(() => ({ listing, first: ids, joined: [] as number[] }));
  if (drawn.listing !== listing) {
    const joined = joinedSince(drawn.first, ids);
    setDrawn({ listing, first: drawn.first, joined });
    return joined;
  }
  return drawn.joined;
}

/**
 * **The tasks waiting on root `root`'s question, each with its own Cancel** (#9842): the list on
 * its pane and in Asks. A task's name and brief are a chat's words, drawn as text in a list of
 * their own, never in purlis's question. A task that joined after the list was first drawn is
 * marked new. **Cancel task** lets that one task go unstarted, and its asking chat is told on
 * its next turn: nothing else is answered, and it runs nothing.
 */
export function PassOnTasks({
  plane,
  root,
  waiting,
  joined,
  onSaid,
}: {
  plane: PlaneId;
  root: number;
  waiting: readonly WaitingShown[];
  /** The tasks to mark new, by their numbers. */
  joined: readonly number[];
  /** The core's word on a Cancel: done, or why not. */
  onSaid: (said: string) => void;
}) {
  const mayAct = useContext(NoticeWayGuard);
  const [busy, setBusy] = useState(false);
  if (waiting.length === 0) return null;
  const cancel = (id: number) => {
    if (busy) return;
    setBusy(true);
    void commands
      .cancelPassOnTask(plane, root, id)
      .then((done) => onSaid(done.status === "error" ? done.error : done.data))
      .catch((err: unknown) => onSaid(`purlis could not cancel it: ${String(err)}`))
      .finally(() => setBusy(false));
  };
  return (
    <ul aria-label="Tasks this answers" className="pass-on-tasks">
      {waiting.map((one) => (
        // A chat may name two tasks alike: the start of each brief tells them apart.
        <li key={one.id}>
          {inertly(one.name)}
          {one.brief !== "" && ` (${inertly(one.brief)})`}
          {joined.includes(one.id) && " (new)"}{" "}
          <Button
            size="sm"
            aria-label={`Cancel task ${inertly(one.name)}`}
            // Unavailable while the core answers, never disabled: a disabled button loses the
            // keyboard in WebKit when a frame is drawn before it is enabled again (#9850).
            aria-disabled={busy || undefined}
            aria-busy={busy}
            onPress={(press) => {
              if (mayAct(press.target)) cancel(one.id);
            }}
          >
            Cancel task
          </Button>
        </li>
      ))}
    </ul>
  );
}

/**
 * **The tasks an Asks row of root `root`'s question answers for** (#9842): {@link PassOnTasks},
 * with the new ones marked from the row's first draw, and what a Cancel answered said under them.
 */
export function PassOnRowTasks({
  plane,
  root,
  waiting,
}: {
  plane: PlaneId;
  root: number;
  waiting: readonly WaitingShown[];
}) {
  const joined = useJoined(waiting);
  const [said, setSaid] = useState<string>();
  return (
    <>
      <PassOnTasks plane={plane} root={root} waiting={waiting} joined={joined} onSaid={setSaid} />
      {said !== undefined && <p className="inbox-said ui-text-secondary">{said}</p>}
    </>
  );
}

/**
 * **One question for the tasks a chat started without the sandbox asks for, as its own persona**
 * (#7612 part 2; ADR 0067 §7 as amended 2026-12-18), on that chat's pane and in Asks:
 * "steward 3 runs without the sandbox and started 3 tasks as steward. Run its steward tasks
 * without the sandbox too, until steward 3 restarts or closes?", each waiting task named.
 *
 * - **Run asks twice.** Its first press opens a confirm under the answers, which says what the
 *   tasks can then do; only the confirm's press answers. **Keep them sandboxed** is one press.
 * - **An answer is to what was shown.** Each press sends the tasks it listed, and the core refuses
 *   it unless those are the tasks waiting now. A task that joins redraws the list, says so, and
 *   a press does nothing for {@link SETTLE_MS} after.
 * - **Unanswered for ten minutes**, its tasks start sandboxed and the question stays, for the
 *   tasks started after an answer.
 * - **Task names are a chat's words**, drawn inertly.
 */
export function PassOnNotice({
  plane,
  root,
  at = "pane",
  onAnswered,
}: {
  plane: PlaneId;
  root: PassOnShown;
  /** Where it stands: the root's own pane, or Asks. */
  at?: "pane" | "inbox";
  /** The core took the answer, and said `said`. */
  onAnswered?: (said: string) => void;
}) {
  const id = useId();
  const mayAct = useContext(NoticeWayGuard);
  const [confirming, setConfirming] = useState(false);
  const [said, setSaid] = useState<string>();
  const [busy, setBusy] = useState(false);
  const confirmButton = useRef<HTMLButtonElement>(null);
  // The tasks by their numbers (#9842): a task joining under a name already listed is new too.
  const ids = root.waiting.map((one) => one.id);
  const listing = ids.join(",");
  // Marked new against the first draw until the person answers (#9960), never against the
  // listing just before, so a Cancel or a later join keeps the earlier marks.
  const [drawn, setDrawn] = useState(() => ({
    listing,
    at: drawnAt(),
    first: ids,
    joined: [] as number[],
  }));
  if (drawn.listing !== listing) {
    setDrawn({
      listing,
      at: drawnAt(),
      first: drawn.first,
      joined: joinedSince(drawn.first, ids),
    });
    setSaid(undefined);
  }
  if (!asksThePerson(root)) return null;
  const tooSoon = () => {
    if (pressedAt() - drawn.at < SETTLE_MS) {
      setSaid(
        "This question was drawn or changed just now, so nothing was answered. Read the tasks " +
          "it lists and answer again.",
      );
      return true;
    }
    return false;
  };
  const answer = (run: boolean) => {
    if (busy || tooSoon()) return;
    setBusy(true);
    setSaid(undefined);
    void commands
      .answerPassOn(plane, root.session, run, ids)
      .then((done) => {
        if (done.status === "error") setSaid(done.error);
        else {
          setConfirming(false);
          // Answered: the list now drawn is the one the person read, so marks start over.
          setDrawn((was) => ({ ...was, first: ids, joined: [] }));
          onAnswered?.(done.data);
        }
      })
      .catch((err: unknown) => setSaid(`purlis could not answer it: ${String(err)}`))
      .finally(() => setBusy(false));
  };
  const name = inertly(root.name);
  const persona = inertly(root.persona);
  const count = root.waiting.length;
  const joined = drawn.joined.length;
  const confirmId = `${id}-confirm`;
  const under = (
    <div className="pass-on" id={id}>
      {confirming && (
        <div id={confirmId} className="pass-on-confirm">
          <p>
            Run them without the sandbox? Each can read and write what you can, and so can the{" "}
            {persona} tasks they start.
          </p>
          <ButtonRow size="sm">
            <Button
              size="sm"
              variant="grants"
              isDisabled={busy}
              onPress={(press) => {
                if (mayAct(press.target)) answer(true);
              }}
            >
              Run them without the sandbox
            </Button>
            {/* The keyboard starts on the safe answer (#2980): Run is pressed on purpose. */}
            <Button
              size="sm"
              autoFocus
              isDisabled={busy}
              onPress={() => {
                setConfirming(false);
                confirmButton.current?.focus();
              }}
            >
              Cancel
            </Button>
          </ButtonRow>
        </div>
      )}
      <PassOnTasks
        plane={plane}
        root={root.session}
        waiting={root.waiting}
        joined={drawn.joined}
        onSaid={setSaid}
      />
    </div>
  );
  const run: NoticeAction = {
    label: `Run its ${persona} tasks without it…`,
    onPress: () => setConfirming((was) => !was),
    opens: { id: confirmId, open: confirming },
    button: confirmButton,
    allows: true,
  };
  const keep: NoticeAction = { label: "Keep them sandboxed", onPress: () => answer(false) };
  return (
    <Notice
      cause={`pass-on:${root.session}`}
      at={at}
      tone="attention"
      label={`Sandbox for ${name}'s tasks`}
      fixes={[run, keep]}
      under={under}
    >
      {root.state === "lapsed" ? (
        <>
          {name} runs without the sandbox. Nobody answered within {WAITS_MINUTES} minutes, so its{" "}
          {persona} tasks started sandboxed. Run its {persona} tasks started from now without the
          sandbox too, until {name} restarts or closes?
        </>
      ) : (
        <>
          {name} runs without the sandbox and started {count} {count === 1 ? "task" : "tasks"} as{" "}
          {persona}. Run its {persona} tasks without the sandbox too, until {name} restarts or
          closes? Tasks as other personas, and tasks on a pool, stay sandboxed.
          {count === 1 ? " It waits" : " They wait"} for your answer for {WAITS_MINUTES} minutes,
          then {count === 1 ? "starts" : "start"} sandboxed.
        </>
      )}
      {/* A task's name is a chat's words: never part of this sentence, only of the list. */}
      {joined > 0 &&
        ` ${joined} ${joined === 1 ? "task" : "tasks"} joined this question after it was first shown, marked new in the list.`}
      {said !== undefined && ` ${said}`}
    </Notice>
  );
}
