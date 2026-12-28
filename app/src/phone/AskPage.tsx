// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **One ask on a phone, and its answers** (#9763, ADR 0134, ADR 0135).
 *
 * - **Its whole words, never cut**, each character a reader would not see drawn as its mark.
 * - **Allow is drawn only where the home sent one**, which it does for a command it can show
 *   whole. Where it sent none, the card says to answer on the computer.
 * - **Every answer waits for the ask to have stood** ({@link SETTLE_MS}), as the window's does, so
 *   a second tap on the row that opened it answers nothing. An Allow then waits
 *   for the phone's own unlock. An unlock that answers after Cancel, after the ask changed or
 *   after the card has gone sends nothing. A Deny needs no unlock.
 * - **While the phone is reading only, Allow is off and a line says why** (`Approvals.tsx`), with the
 *   way out. A Deny stays.
 * - **An answer is bound to what was read**: it names the ask's digest, and an ask that changes
 *   while it is open says so and starts its answers again.
 * - **While the computer is not reached, only what allows nothing is offered** (#9765): a Deny
 *   is kept on the phone and sent when the computer can be reached, within 24 hours, and lands
 *   only on the ask as it was read. An Allow is never kept, so it waits for the computer.
 * - **An answer kept for this ask and still waiting is said in place of the answers**, so the ask
 *   is never answered twice from this phone. Once it has what it came to, that is said above the
 *   answers, which come back while the ask still waits.
 */
import { useEffect, useRef, useState } from "react";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow } from "../ui/button/Button";
import { Card } from "../ui/card/Card";
import { Fact, Facts } from "../ui/card/Facts";
import { SETTLE_MS } from "../noticeSettle";
import { ReadsOnly, unlockName } from "./Approvals";
import {
  mayAllow,
  type Approval,
  type ApprovalWays,
  type Ask,
  type Choice,
  type Doing,
  type Home,
  type KeptAnswer,
  type Proof,
  type Unlock,
} from "./home";
import { PhonePage, type Back } from "./Page";
import { askerSaid, keptSaid, NOT_KNOWN, oneLine, outcomeSaid, waitSaid, whole } from "./said";
import { UnlockStep, type UnlockAt } from "./UnlockStep";

/** What a press on an answer drawn just now says. */
export const DRAWN_JUST_NOW =
  "This was drawn just now, so nothing was done. Read it and press again.";

/** How long ago `when` was, on the clock that only goes forward (`noticeSettle.ts`). */
const stoodFor = (when: number): number => performance.now() - when;

/** Where answering is: to be chosen, at the unlock, on its way, or over. */
type At =
  | { is: "choosing"; said?: string }
  | { is: "unlocking"; choice: Choice; at: UnlockAt }
  | { is: "sending"; choice: Choice }
  | { is: "over"; said: string };

function Answers({
  ask,
  reached,
  gone,
  kept,
  act,
  unlock,
  approval,
  ways,
  settleMs,
}: {
  ask: Ask;
  reached: boolean;
  approval?: Approval;
  ways?: ApprovalWays;
  gone: boolean;
  /** The answer this phone keeps for the ask as it is shown, where there is one. */
  kept?: KeptAnswer;
  act: Home["act"];
  unlock: Unlock;
  settleMs: number;
}) {
  const [at, setAt] = useState<At>({ is: "choosing" });
  const box = useRef<HTMLDivElement>(null);
  // Which unlock is being waited on. Cancel, another try and leaving all move it on, so an
  // answer to an earlier one finds itself late.
  const turn = useRef(0);
  const offered = ask.choices ?? [];
  // With no computer reached, only what allows nothing is offered: it is kept and sent later.
  const choices = reached ? offered : offered.filter((choice) => !choice.allows);
  // Only an answer still waiting holds the answers back: one that came to something is told.
  const waiting = kept?.acted === undefined ? kept : undefined;
  const settled = kept?.acted !== undefined ? kept : undefined;
  // Whether the answers are drawn, so when they were is when they can first be pressed.
  const answerable = !gone && waiting === undefined && choices.length > 0;
  // An unlock waited on as the answers went, or as the computer was lost, is not waited on when
  // they come back: the answers drawn then are others.
  const drawnAs = `${answerable}:${reached}`;
  const [were, setWere] = useState(drawnAs);
  if (were !== drawnAs) {
    setWere(drawnAs);
    if (at.is === "unlocking") setAt({ is: "choosing" });
  }
  const drawnAt = useRef(Infinity);
  useEffect(() => {
    drawnAt.current = answerable ? performance.now() : Infinity;
    // Answers drawn again are not the ones an unlock was asked for: it must not answer for them.
    turn.current += 1;
  }, [answerable, reached]);
  useEffect(
    () => () => {
      turn.current += 1;
    },
    [],
  );
  // The button pressed goes with each step, so the step's own box takes the keyboard.
  const step = at.is;
  const was = useRef(step);
  useEffect(() => {
    if (was.current !== step) box.current?.focus();
    was.current = step;
  }, [step]);

  const doing = (choice: Choice): Doing => ({
    answer: {
      project: ask.project,
      chat: ask.chat,
      ask: ask.ask,
      digest: ask.digest,
      answer: choice.id,
    },
  });
  const send = (choice: Choice, proof?: Proof) => {
    setAt({ is: "sending", choice });
    act(doing(choice), proof).then(
      (acted) => setAt({ is: "over", said: outcomeSaid(acted.outcome, oneLine(choice.label)) }),
      () => setAt({ is: "over", said: NOT_KNOWN }),
    );
  };
  const askToUnlock = (choice: Choice) => {
    turn.current += 1;
    const mine = turn.current;
    setAt({ is: "unlocking", choice, at: { is: "asking" } });
    unlock(doing(choice)).then(
      (unlocked) => {
        if (turn.current !== mine) return;
        if (unlocked.is === "unlocked") send(choice, unlocked.proof);
        else setAt({ is: "unlocking", choice, at: unlocked });
      },
      () => {
        if (turn.current !== mine) return;
        const why = "the phone gave no reason";
        setAt({ is: "unlocking", choice, at: { is: "failed", why } });
      },
    );
  };
  const choose = (choice: Choice) => {
    // Every answer waits, a Deny too: the tap that opened the card may land again where it is.
    if (stoodFor(drawnAt.current) < settleMs)
      return setAt({ is: "choosing", said: DRAWN_JUST_NOW });
    if (!choice.allows) return send(choice);
    askToUnlock(choice);
  };

  let drawn;
  if (at.is === "over") {
    drawn = (
      <p role="status" className="ui-text-body">
        {at.said}
      </p>
    );
  } else if (waiting !== undefined) {
    drawn = (
      <p role="status" className="ui-text-body">
        {keptSaid(waiting, reached)}
      </p>
    );
  } else if (at.is === "sending") {
    drawn = (
      <p role="status" className="ui-text-body">
        {`Sending your answer: ${oneLine(at.choice.label)}.`}
      </p>
    );
  } else if (gone) {
    drawn = (
      <p role="status" className="ui-text-body">
        The chat no longer waits for an answer to this.
      </p>
    );
  } else if (!reached && choices.length === 0) {
    drawn = (
      <p role="status" className="ui-text-body">
        Your computer can't be reached, so this can't be answered now.
      </p>
    );
  } else if (at.is === "unlocking") {
    const { choice } = at;
    drawn = (
      <UnlockStep
        at={at.at}
        name={unlockName(approval)}
        label={oneLine(choice.label)}
        onAgain={() => askToUnlock(choice)}
        onCancel={() => {
          turn.current += 1;
          setAt({ is: "choosing" });
        }}
      />
    );
  } else {
    drawn = (
      <>
        {!reached && (
          <p className="ui-text-body">
            {mayAllow(ask)
              ? "Your computer can't be reached. An answer that allows nothing is sent when it can be, if that's within 24 hours. To allow this, wait until it can be reached."
              : "Your computer can't be reached. Your answer is sent when it can be, if that's within 24 hours."}
          </p>
        )}
        {reached && !mayAllow(ask) && (
          <p className="ui-text-body">
            {choices.length === 0
              ? "Open this on your computer to answer it."
              : "This can't be allowed from a phone. Open it on your computer to read it whole."}
          </p>
        )}
        {reached && mayAllow(ask) && <ReadsOnly approval={approval} ways={ways} />}
        {choices.length > 0 && (
          <ButtonRow size="touch" role="group" aria-label="Answers">
            {choices.map((choice) => (
              <Button
                key={choice.id}
                variant={choice.allows ? "grants" : "secondary"}
                isDisabled={choice.allows && approval?.reads_only !== undefined}
                onPress={() => choose(choice)}
              >
                {oneLine(choice.label)}
              </Button>
            ))}
          </ButtonRow>
        )}
        {reached && mayAllow(ask) && ask.answer_on_your_computer === true && (
          <p className="ui-text-secondary">Your computer offers more answers to this.</p>
        )}
        <p role="status" className="ui-text-secondary phone-said">
          {at.said}
        </p>
      </>
    );
  }
  return (
    <div
      ref={box}
      tabIndex={-1}
      role="group"
      aria-label="Your answer"
      aria-busy={at.is === "sending" || undefined}
      className="phone-answers"
    >
      {settled !== undefined && at.is !== "over" && (
        <p className="ui-text-body">{keptSaid(settled, reached)}</p>
      )}
      {drawn}
    </div>
  );
}

export function AskPage({
  ask,
  now,
  project,
  reached,
  gone = false,
  kept,
  back,
  act,
  unlock,
  approval,
  ways,
  onChat,
  settleMs = SETTLE_MS,
}: {
  ask: Ask;
  /** The home's clock, in seconds. */
  now: number;
  /** Its project's name, where the home reports one. */
  project?: string;
  reached: boolean;
  /** The home no longer holds it: `ask` is as it last stood. */
  gone?: boolean;
  /** The answer this phone keeps for it as it is shown, where there is one (#9765). */
  kept?: KeptAnswer;
  back: Back;
  act: Home["act"];
  unlock: Unlock;
  /** What this phone approves with, or why it is reading only. */
  approval?: Approval;
  ways?: ApprovalWays;
  /** Opens the chat that asks, where the home holds it. */
  onChat?: () => void;
  /** How long an Allow waits after it is drawn. */
  settleMs?: number;
}) {
  const [first] = useState(ask.digest);
  const waited = waitSaid(ask, now);
  return (
    <PhonePage title={askerSaid(ask)} back={back}>
      <Card as="section" variant="ask" aria-label="What it asks" className="phone-ask">
        {ask.digest !== first && (
          <p role="status" className="ui-text-strong">
            This changed while you had it open. Read it again.
          </p>
        )}
        <p className="phone-says ui-text-body">{whole(ask.says)}</p>
        {ask.risk !== undefined && (
          <p className="ui-text-secondary">
            <Badge variant="waiting">High risk</Badge> {oneLine(ask.risk)}
          </p>
        )}
        <Facts aria-label="About this ask">
          {project !== undefined && <Fact label="Project">{project}</Fact>}
          {waited !== "" && <Fact label="Time">{waited}</Fact>}
        </Facts>
        <Answers
          // An ask that changed is another one to read, so its answers start again.
          key={ask.digest}
          ask={ask}
          reached={reached}
          gone={gone}
          kept={kept}
          act={act}
          unlock={unlock}
          approval={approval}
          ways={ways}
          settleMs={settleMs}
        />
      </Card>
      {onChat !== undefined && (
        <Button size="touch" variant="ghost" onPress={onChat}>
          See the chat
        </Button>
      )}
    </PhonePage>
  );
}
