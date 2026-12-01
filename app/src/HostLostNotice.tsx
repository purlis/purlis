// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useContext } from "react";
import { commands, type LostChat, type PlaneId } from "./bindings";
import { Notice, NoticeOf } from "./Notice";
import { READS, readAgain, useRead } from "./reads";

/**
 * **A chat whose program ended with its session host, on its pane** (#2007, ADR 0068 §3).
 *
 * The session host the chat ran in ended unexpectedly, and the chat's program ended with it.
 * The core keeps how that left the chat's run (`chat-lost-with-the-host`), and this says it:
 * **failed**, in the middle of a turn that is lost, or **hibernated**, idle at a turn's end
 * with nothing lost, unless it was waiting on work of its own, which ended with the host and is
 * named (#5752). A chat whose host was a pool's runner, gone for good, says that instead:
 * its conversation went with the runner's home, so nothing can be resumed (#4350). One whose
 * runner purlis left behind on another Docker engine says that (#8473): its conversation is still
 * in that runner's home volume there, which it names, and removing that volume deletes it. It
 * offers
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

  // A chat that ended off its runner says only where that runner is, since nothing of it can be
  // resumed from here (#4350, #7187, #8473).
  const That = offScreen ? "That chat" : "This chat";
  const off = offItsRunner(lost, That);
  // What it had running of its own ended with the host (#5752): named, never "nothing was lost".
  const ended = off ? null : lost.ended;
  const said =
    off?.said ??
    (lost.left_in === "hibernated"
      ? ended
        ? `purlis's session host stopped unexpectedly while ${chat} was waiting on work of its own.`
        : `purlis's session host stopped unexpectedly while ${chat} was waiting for you, so nothing was lost.`
      : `purlis's session host stopped unexpectedly in the middle of ${chat}'s turn, so that turn was lost.`);
  const what = ended ? ` What it had running of its own ended with the host: ${ended}.` : "";
  const next = lost.resumable
    ? ended
      ? " Resume starts it again on its conversation and tells it what ended."
      : " Resume starts it again on its conversation."
    : off
      ? " Start a new chat to go on."
      : " It named no conversation to resume, so start a new chat to go on.";

  return (
    <Notice
      cause={`chat-lost-with-the-host:${session}`}
      at="pane"
      tone="trouble"
      label={off?.label ?? "Session host stopped"}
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
 * **Where the runner of a chat that ended off it is** (#4350, #7187, #8473): its Notice's label and
 * sentence, or null for a chat that ended only with its host. `That` names the chat.
 */
function offItsRunner(lost: LostChat, That: string): { label: string; said: string } | null {
  if (lost.pool_forgotten)
    return {
      label: "Pool forgotten",
      said: `${That} ended because its pool was forgotten on this machine. Its runner may still be there, but purlis no longer reaches it from here.`,
    };
  if (lost.left_behind_in !== null)
    return {
      label: "Runner left behind",
      said: `${That} ended because purlis left its pool's runner behind on another Docker engine. Its conversation is still there, in that runner's home, the volume ${lost.left_behind_in}, which purlis no longer reaches. Removing that volume deletes the conversation; \`purlis pool left-behind\` lists it.`,
    };
  if (lost.with_the_runner)
    return {
      label: "Ended with its runner",
      said: `${That} ended with its pool's runner, which this machine no longer keeps, and its conversation was on that runner.`,
    };
  return null;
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
