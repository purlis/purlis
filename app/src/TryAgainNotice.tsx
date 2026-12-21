// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import { commands, type PlaneId } from "./bindings";
import { stateOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice } from "./Notice";
import {
  dropRetry,
  retryAfterRestart,
  retryTypingFailed,
  TRY_AGAIN,
  useRetry,
} from "./settings/retry";

/** The words, as one bracketed paste with no Return: typed into the prompt, never sent. */
const TYPED = `\x1b[200~${TRY_AGAIN}\x1b[201~`;

/**
 * **Try again, on the pane of the chat Back returned to** (#10002, spec #9987 § Back to the
 * chat). One press types "Try again" into the chat's input, unsent, as the theme chat's prompt
 * is typed (ADR 0061): the person reads what the chat will be told and sends it. After a change
 * only a chat's next start takes, the press reads **Restart chat and try again**: it asks for
 * the chat's restart on its conversation (`onRestart`, the pane's Restart chat), and the words
 * go into the new run once it waits for the person. Dismiss puts it away; nothing is retried by
 * itself.
 */
export function TryAgainNotice({
  plane,
  session,
  onRestart,
}: {
  plane: PlaneId;
  session: number;
  /** Asks for this chat's restart on its conversation: the pane's Restart chat. */
  onRestart: () => void;
}) {
  const retry = useRetry(plane, session);
  const waiting = useChatsSelect(
    useChatsHere(),
    (states) => stateOf(states, session) === "waiting",
  );
  const [said, setSaid] = useState<string>();
  const typing = useRef(false);

  const type = () => {
    if (typing.current) return;
    typing.current = true;
    setSaid(undefined);
    void commands
      .sendInput(plane, session, TYPED)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }))
      .then((done) => {
        if (done.status === "ok") return dropRetry(plane, session);
        setSaid(`purlis could not type it in: ${done.error}`);
        retryTypingFailed(plane, session);
      })
      .finally(() => {
        typing.current = false;
      });
  };

  // Owed to the run a restart started, never the one it ended: typed once it waits for the person.
  const owed = retry?.kind === "owed";
  useEffect(() => {
    if (owed && waiting) type();
    // `type` is drawn afresh each time; what moves the typing is the run's state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [owed, waiting]);

  if (retry === undefined || (retry.kind !== "offer" && said === undefined)) return null;
  const restart = retry.kind === "offer" && retry.restart;
  return (
    <Notice
      cause={`try-again:${session}`}
      at="pane"
      label="Try again"
      fixes={
        retry.kind === "offer"
          ? [
              restart
                ? {
                    label: "Restart chat and try again",
                    onPress: () => {
                      retryAfterRestart(plane, session);
                      onRestart();
                    },
                  }
                : { label: TRY_AGAIN, onPress: type },
            ]
          : undefined
      }
      onDismiss={() => {
        setSaid(undefined);
        dropRetry(plane, session);
      }}
    >
      {said ??
        (restart
          ? "What you changed reaches this chat when it starts again. Restart chat and try again restarts it on its conversation, then puts “Try again” in its prompt for you to send."
          : "Try again puts “Try again” in this chat's prompt for you to send.")}
    </Notice>
  );
}
