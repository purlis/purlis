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
 * - **An answer is bound to what was read**: it names the ask's digest, and an ask that changes
 *   while it is open says so and starts its answers again.
 * - **No answers while the computer is not reached**, since none would arrive.
 */
import { useEffect, useRef, useState } from "react";
import { Badge } from "../ui/badge/Badge";
import { Button, ButtonRow } from "../ui/button/Button";
import { Card } from "../ui/card/Card";
import { Fact, Facts } from "../ui/card/Facts";
import { SETTLE_MS } from "../noticeSettle";
import {
  mayAllow,
  type Ask,
  type Choice,
  type Doing,
  type Home,
  type Proof,
  type Unlock,
} from "./home";
import { PhonePage, type Back } from "./Page";
import { askerSaid, NOT_KNOWN, oneLine, outcomeSaid, waitSaid, whole } from "./said";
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
  act,
  unlock,
  settleMs,
}: {
  ask: Ask;
  reached: boolean;
  gone: boolean;
  act: Home["act"];
  unlock: Unlock;
  settleMs: number;
}) {
  const [at, setAt] = useState<At>({ is: "choosing" });
  const box = useRef<HTMLDivElement>(null);
  // Which unlock is being waited on. Cancel, another try and leaving all move it on, so an
  // answer to an earlier one finds itself late.
  const turn = useRef(0);
  const choices = ask.choices ?? [];
  // Whether the answers are drawn, so when they were is when they can first be pressed.
  const answerable = reached && !gone;
  // An unlock waited on as the answers went is not waited on when they come back.
  const [were, setWere] = useState(answerable);
  if (were !== answerable) {
    setWere(answerable);
    if (at.is === "unlocking") setAt({ is: "choosing" });
  }
  const drawnAt = useRef(Infinity);
  useEffect(() => {
    drawnAt.current = answerable ? performance.now() : Infinity;
    // Answers that went are no longer waited on: an unlock must not answer for them.
    if (!answerable) turn.current += 1;
  }, [answerable]);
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
        const why = "the phone gave no reason.";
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
  if (at.is === "over" || at.is === "sending") {
    drawn = (
      <p role="status" className="ui-text-body">
        {at.is === "over" ? at.said : `Sending your answer: ${oneLine(at.choice.label)}.`}
      </p>
    );
  } else if (gone) {
    drawn = (
      <p role="status" className="ui-text-body">
        The chat no longer waits for an answer to this.
      </p>
    );
  } else if (!reached) {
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
        {!mayAllow(ask) && (
          <p className="ui-text-body">
            {choices.length === 0
              ? "Open this on your computer to answer it."
              : "This can't be allowed from a phone. Open it on your computer to read it whole."}
          </p>
        )}
        {choices.length > 0 && (
          <ButtonRow size="touch" role="group" aria-label="Answers">
            {choices.map((choice) => (
              <Button
                key={choice.id}
                variant={choice.allows ? "grants" : "secondary"}
                onPress={() => choose(choice)}
              >
                {oneLine(choice.label)}
              </Button>
            ))}
          </ButtonRow>
        )}
        {mayAllow(ask) && ask.answer_on_your_computer === true && (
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
  back,
  act,
  unlock,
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
  back: Back;
  act: Home["act"];
  unlock: Unlock;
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
          act={act}
          unlock={unlock}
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
