// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useContext } from "react";
import { commands, type LostChat, type PlaneId } from "./bindings";
import { Notice, NoticeOf } from "./Notice";
import { LOST } from "./paneEvents";
import { READS, readAgain, useRead } from "./reads";

/** The event the core sends when a chat's program ended with its session host. */
export { LOST };

/**
 * **A chat whose program ended with its session host, on its pane** (#2007, ADR 0068 §3).
 *
 * The session host the chat ran in ended unexpectedly, and the chat's program ended with it.
 * The core keeps how that left the chat's run (`chat-lost-with-the-host`), and this says it:
 * **failed**, in the middle of a turn that is lost, or **hibernated**, idle at a turn's end
 * with nothing lost, unless it was waiting on work of its own, which ended with the host and is
 * named (#5752). A chat whose host was a pool's runner, gone for good, says that instead:
 * its conversation went with the runner's home, so nothing can be resumed (#4350). It offers
 *
 * - **Resume**: the chat's restart on its conversation (`onRestart`), one click, where it has a
 *   conversation to resume;
 * - **Dismiss**: puts it away.
 */
export function HostLostNotice({
  plane,
  session,
  onRestart,
}: {
  plane: PlaneId;
  session: number;
  /** Asks for this chat's restart on its conversation: the pane's Restart chat. */
  onRestart: () => void;
}) {
  const { lost, read } = useLost(plane, session);
  const offScreen = useContext(NoticeOf) !== null;
  if (lost === null) return null;
  const chat = offScreen ? "that chat" : "this chat";

  const putAway = () => {
    void commands
      .putAwayLostChat(plane, session)
      .catch(() => {})
      .finally(read);
  };

  // What it had running of its own ended with the host (#5752): named, never "nothing was lost".
  // A chat on a gone runner says only that, since nothing of it can be resumed.
  const ended = lost.with_the_runner || lost.pool_forgotten ? null : lost.ended;
  const said = lost.pool_forgotten
    ? `${offScreen ? "That chat" : "This chat"} ended because its pool was forgotten on this machine. Its runner may still be there, but purlis no longer reaches it from here.`
    : lost.with_the_runner
      ? `${offScreen ? "That chat" : "This chat"} ended with its pool's runner, which this machine no longer keeps, and its conversation was on that runner.`
      : lost.left_in === "hibernated"
        ? ended
          ? `purlis's session host stopped unexpectedly while ${chat} was waiting on work of its own.`
          : `purlis's session host stopped unexpectedly while ${chat} was waiting for you, so nothing was lost.`
        : `purlis's session host stopped unexpectedly in the middle of ${chat}'s turn, so that turn was lost.`;
  const what = ended ? ` What it had running of its own ended with the host: ${ended}.` : "";
  const next = lost.resumable
    ? ended
      ? " Resume starts it again on its conversation and tells it what ended."
      : " Resume starts it again on its conversation."
    : lost.with_the_runner || lost.pool_forgotten
      ? " Start a new chat to go on."
      : " It named no conversation to resume, so start a new chat to go on.";

  return (
    <Notice
      cause={`chat-lost-with-the-host:${session}`}
      at="pane"
      tone="trouble"
      label={
        lost.pool_forgotten
          ? "Pool forgotten"
          : lost.with_the_runner
            ? "Ended with its runner"
            : "Session host stopped"
      }
      fixes={
        lost.resumable
          ? [
              {
                label: "Resume",
                onPress: () => {
                  onRestart();
                  putAway();
                },
              },
            ]
          : undefined
      }
      onDismiss={putAway}
    >
      {said}
      {what}
      {next}
    </Notice>
  );
}

/**
 * Whether chat `session`'s program ended with its session host, read through the window's store
 * (`reads.ts`) when the pane is given the chat and each time the core says it did, and `read` to
 * read it again after a press. What cannot be read shows nothing.
 */
function useLost(plane: PlaneId, session: number): { lost: LostChat | null; read: () => void } {
  const said = useRead(READS.chatLostWithTheHost(plane, session));
  const read = useCallback(
    () => readAgain(READS.chatLostWithTheHost(plane, session)),
    [plane, session],
  );
  const lost = said?.left_in === "failed" || said?.left_in === "hibernated" ? said : null;
  return { lost, read };
}
