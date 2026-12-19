// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a phone may do to a running chat** (#9912, ADR 0135 §4): send it a message, after the
 * phone's own unlock, and stop it, once the person says so twice.
 *
 * - **Each names what it was made against**: a stop the chat's run, a message that run and the
 *   last turn the phone read. A chat that has moved on is told *changed*, and nothing lands.
 * - **A message sent is queued**, not yet read by the chat: the home gives it to the chat when the
 *   chat can take one, so the words say so.
 * - **Nothing while the computer is not reached**, since nothing would arrive.
 */
import { useEffect, useRef, useState } from "react";
import { Button, ButtonRow } from "../ui/button/Button";
import { AlertDialog } from "../ui/dialog/Dialog";
import { TextArea } from "../ui/field/Field";
import type { Chat, Doing, Home, Outcome, Unlock } from "./home";
import { NOT_KNOWN } from "./said";

/** Where sending or stopping is. */
type At = { is: "ready"; said?: string } | { is: "unlocking" } | { is: "sending" };

/** What came of a message. */
export function sentSaid(outcome: Outcome): string {
  if ("done" in outcome)
    return "Sent. Your computer gives it to the chat when the chat can take a message.";
  if ("changed" in outcome)
    return "The chat moved on since you read it, so nothing was sent. Read it again, then send.";
  if ("gone" in outcome) return "This chat has stopped, so nothing was sent.";
  if ("too_old" in outcome) return "This waited too long to go, so nothing was sent. Send it again.";
  if ("refused" in outcome)
    return `Your computer didn't send it: ${outcome.refused.why}. Send it from your computer.`;
  return NOT_KNOWN;
}

/** What came of a stop. */
export function stoppedSaid(outcome: Outcome): string {
  if ("done" in outcome) return "Stopped. Start it again on your computer when you want it.";
  if ("gone" in outcome) return "This chat had already stopped.";
  if ("refused" in outcome)
    return `Your computer didn't stop it: ${outcome.refused.why}. Stop it on your computer.`;
  if ("not_known" in outcome) return NOT_KNOWN;
  return "Nothing was stopped. Read the chat again, then stop it.";
}

export function ChatActs({
  chat,
  reached,
  act,
  unlock,
}: {
  chat: Chat;
  /** Whether the computer is reached now. */
  reached: boolean;
  act: Home["act"];
  unlock: Unlock;
}) {
  const [words, setWords] = useState("");
  const [at, setAt] = useState<At>({ is: "ready" });
  const [asking, setAsking] = useState(false);
  // Which act is waited on: leaving the chat moves it on, so a late answer finds itself late.
  const turn = useRef(0);
  useEffect(
    () => () => {
      turn.current += 1;
    },
    [],
  );
  const { run } = chat;
  if (chat.state !== "running" || run === undefined) return null;
  if (!reached)
    return (
      <p className="ui-text-secondary">
        Your computer can&apos;t be reached, so this chat can&apos;t be sent a message or stopped
        now.
      </p>
    );
  const busy = at.is !== "ready";
  const lastTurn = chat.turn;

  const send = () => {
    const text = words.trim();
    if (text === "" || lastTurn === undefined || busy) return;
    const doing: Doing = { send: { chat: chat.chat, run, last_turn: lastTurn, words: text } };
    turn.current += 1;
    const mine = turn.current;
    const ready = (said: string) => turn.current === mine && setAt({ is: "ready", said });
    setAt({ is: "unlocking" });
    unlock(doing).then(
      (unlocked) => {
        if (turn.current !== mine) return;
        if (unlocked.is === "declined")
          return ready("Your phone wasn't unlocked, so nothing was sent.");
        if (unlocked.is === "failed")
          return ready(`Your phone couldn't ask you to unlock it, so nothing was sent: ${unlocked.why}`);
        setAt({ is: "sending" });
        act(doing, unlocked.proof).then(
          (acted) => {
            if (turn.current === mine && acted.class === "done") setWords("");
            ready(sentSaid(acted.outcome));
          },
          () => ready(NOT_KNOWN),
        );
      },
      () => ready("Your phone couldn't ask you to unlock it, so nothing was sent."),
    );
  };

  const stop = () => {
    setAsking(false);
    turn.current += 1;
    const mine = turn.current;
    const ready = (said: string) => turn.current === mine && setAt({ is: "ready", said });
    setAt({ is: "sending" });
    act({ stop: { chat: chat.chat, run } }).then(
      (acted) => ready(stoppedSaid(acted.outcome)),
      () => ready(NOT_KNOWN),
    );
  };

  return (
    <section aria-labelledby="phone-chat-acts" aria-busy={busy || undefined}>
      <h3 id="phone-chat-acts" className="ui-text-heading">
        Send this chat a message
      </h3>
      {lastTurn === undefined ? (
        <p className="ui-text-secondary">This chat takes messages on your computer only.</p>
      ) : (
        <>
          <TextArea
            label="Message"
            value={words}
            onChange={setWords}
            rows={3}
            enterKeyHint="send"
            isDisabled={busy}
            help="Your phone asks for its unlock before it sends."
          />
          <ButtonRow size="touch" role="group" aria-label="Message">
            <Button
              variant="primary"
              isDisabled={busy || words.trim() === ""}
              onPress={send}
            >
              Send
            </Button>
          </ButtonRow>
        </>
      )}
      <ButtonRow size="touch" role="group" aria-label="Stop">
        <Button variant="danger" isDisabled={busy} onPress={() => setAsking(true)}>
          Stop chat…
        </Button>
      </ButtonRow>
      <p role="status" className="ui-text-secondary phone-said">
        {at.is === "unlocking"
          ? "Unlock your phone to send this message."
          : at.is === "sending"
            ? "Sending to your computer…"
            : at.said}
      </p>
      <AlertDialog
        isOpen={asking}
        onClose={() => setAsking(false)}
        title="Stop this chat?"
        initialFocus="cancel"
        description="The chat ends its run now. You can start it again on your computer."
        main={{ children: "Stop chat", variant: "danger", onPress: stop }}
      />
    </section>
  );
}
