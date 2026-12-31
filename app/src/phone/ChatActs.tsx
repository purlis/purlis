// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a phone may do to a running chat** (#9912, ADR 0135 §4), as the composer under its
 * conversation (#10104): send it a message, after the phone's own unlock, and stop it, once the
 * person says so twice. Over the box, while the chat runs, one line says what it does and how many
 * of your messages wait for it, with Stop at its end.
 *
 * - **Each names what it was made against**: a stop the chat's run, a message that run and the
 *   last turn the phone read. A chat that has moved on is told *changed*, and nothing lands.
 * - **A message sent is queued**, not yet read by the chat: the home gives it to the chat when the
 *   chat can take one, so the words say so.
 * - **Nothing while the computer is not reached**, since nothing would arrive, or once the chat has
 *   ended: a line says so in the box's place, and the words written are kept.
 * - **While the phone is reading only, Send is off and a line says why** (`Approvals.tsx`). The words
 *   stay in the box, and Stop stays.
 * - **It never types into the chat's terminal**: a message is a queued entry (ADR 0139).
 */
import { useEffect, useRef, useState } from "react";
import { ArrowUp, CircleStop } from "lucide-react";
import { Button, IconButton } from "../ui/button/Button";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { AlertDialog } from "../ui/dialog/Dialog";
import { TextArea } from "../ui/field/Field";
import { ReadsOnly, unlockName } from "./Approvals";
import { useDraft, type Drafts } from "./drafts";
import { stateOf, stateSaid } from "./grouped";
import type { Approval, ApprovalWays, Chat, Doing, Home, Outcome, Unlock } from "./home";
import { asASentence, NOT_KNOWN } from "./said";

/** Where sending or stopping is. */
type At =
  { is: "ready"; said?: string } | { is: "unlocking" } | { is: "sending" } | { is: "stopping" };

/** What came of a message. */
export function sentSaid(outcome: Outcome): string {
  if ("done" in outcome)
    return "Sent. Your computer gives it to the chat when the chat can take a message.";
  if ("changed" in outcome)
    return "The chat moved on since you read it, so nothing was sent. Read it again, then send.";
  if ("gone" in outcome) return "This chat has stopped, so nothing was sent.";
  if ("too_old" in outcome)
    return "This waited too long to go, so nothing was sent. Send it again.";
  if ("refused" in outcome)
    // The reason says what to do: more advice here could contradict it.
    return `Your computer didn't send it: ${outcome.refused.why}.`;
  if ("no_approval_key" in outcome)
    return `Nothing was sent. ${asASentence(outcome.no_approval_key.why)}`;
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
  drafts,
  reached,
  waiting,
  act,
  unlock,
  approval,
  ways,
}: {
  chat: Chat;
  /** The words written to each chat and not sent, kept while another chat is open. */
  drafts: Drafts;
  /** Whether the computer is reached now. */
  reached: boolean;
  /** How many of your messages wait for the chat. */
  waiting: number;
  act: Home["act"];
  unlock: Unlock;
  /** What this phone approves with, or why it is reading only. */
  approval?: Approval;
  ways?: ApprovalWays;
}) {
  const [words, setWords] = useDraft(drafts, chat.chat);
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
  const closed =
    chat.state !== "running" || run === undefined
      ? "This chat has ended. Start it again on your computer."
      : !reached
        ? "You can send a message when your computer is back in reach."
        : undefined;
  if (closed !== undefined || run === undefined)
    return <p className="phone-closed ui-text-secondary">{closed}</p>;
  const busy = at.is !== "ready";
  const readsOnly = approval?.reads_only !== undefined;
  const name = unlockName(approval);
  const lastTurn = chat.turn;
  const state = stateOf(chat);

  const send = () => {
    const text = words.trim();
    if (text === "" || lastTurn === undefined || busy || readsOnly) return;
    const doing: Doing = { send: { chat: chat.chat, run, last_turn: lastTurn, words: text } };
    turn.current += 1;
    const mine = turn.current;
    const ready = (said: string) => turn.current === mine && setAt({ is: "ready", said });
    setAt({ is: "unlocking" });
    unlock(doing).then(
      (unlocked) => {
        if (turn.current !== mine) return;
        if (unlocked.is === "declined")
          return ready(`${name} didn't go through, so nothing was sent.`);
        if (unlocked.is === "failed")
          return ready(`Nothing was sent. ${asASentence(unlocked.why)}`);
        setAt({ is: "sending" });
        act(doing, unlocked.proof).then(
          (acted) => {
            // Also once another chat is open, so no words that were sent are found here again.
            if (acted.class === "done" && drafts.of(chat.chat).trim() === text) setWords("");
            ready(sentSaid(acted.outcome));
          },
          () => ready(NOT_KNOWN),
        );
      },
      () => ready(`Nothing was sent. ${name} couldn't be asked for.`),
    );
  };

  const stop = () => {
    setAsking(false);
    turn.current += 1;
    const mine = turn.current;
    const ready = (said: string) => turn.current === mine && setAt({ is: "ready", said });
    setAt({ is: "stopping" });
    act({ stop: { chat: chat.chat, run } }).then(
      (acted) => ready(stoppedSaid(acted.outcome)),
      () => ready(NOT_KNOWN),
    );
  };

  return (
    <section aria-label="Send a message" aria-busy={busy || undefined}>
      <div className="phone-doing">
        {state !== undefined && <ChatMark state={state} />}
        <span className="phone-doing-said ui-text-secondary">
          {[stateSaid(chat), waiting === 0 ? undefined : `${waiting} queued`]
            .filter((part) => part !== undefined && part !== "")
            .join(" · ")}
        </span>
        <Button
          size="touch"
          variant="ghost"
          icon={<CircleStop />}
          pending={at.is === "stopping"}
          unavailable={busy}
          onPress={() => setAsking(true)}
        >
          Stop…
        </Button>
      </div>
      {lastTurn === undefined ? (
        <p className="phone-closed ui-text-secondary">
          This chat takes messages on your computer only.
        </p>
      ) : (
        <TextArea
          composer
          aria-label="Message"
          placeholder="Message"
          value={words}
          onChange={setWords}
          enterKeyHint="enter"
          isReadOnly={busy}
          end={
            <IconButton
              aria-label="Send"
              size="touch"
              // Quiet until there is something to send, and in the same place.
              variant={readsOnly || words.trim() === "" ? "ghost" : "primary"}
              icon={<ArrowUp />}
              isDisabled={readsOnly || words.trim() === ""}
              pending={at.is === "unlocking" || at.is === "sending"}
              unavailable={busy}
              onPress={send}
            />
          }
        />
      )}
      {lastTurn !== undefined && <ReadsOnly approval={approval} ways={ways} />}
      <p role="status" className="phone-line ui-text-secondary">
        {at.is === "unlocking"
          ? `Use ${name} to send this message.`
          : at.is === "sending" || at.is === "stopping"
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
