// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useContext, useEffect, useState, useSyncExternalStore } from "react";
import { commands, type ChatHibernation, type PlaneId, type Why } from "./bindings";
import { listen } from "./here";
import { Notice, NoticeOf } from "./Notice";
import { HIBERNATION_CHANGED } from "./chatState";
import { NOT_HIBERNATED } from "./hibernationWords";

/** The event the core sends when a chat is hibernated or woken (`chatState.ts` names it). */
export { HIBERNATION_CHANGED };

/**
 * **A chat the person hibernated, on its pane** (SC-4a, #7630, spec #1391): its program ended at
 * a turn boundary and its engine was dropped, and its conversation is the harness's, kept.
 * A plain band, as {@link EndedBand} is, until Hibernated is a chat state of its own (SC-4i,
 * #7638). It offers **Resume**: the chat's restart on its conversation (`onResume`), one press,
 * which begins a new `wake` run. What it showed is drawn read-only under the band where it was
 * kept (SC-4b, #7631; `HibernatedScreen`), and the pane says so where it was not.
 */
export function HibernatedNotice({
  plane,
  session,
  onResume,
}: {
  plane: PlaneId;
  session: number;
  /** Asks for this chat's restart on its conversation: the pane's Restart chat. */
  onResume: () => void;
}) {
  const hibernated = useHibernated(plane, session);
  if (hibernated === null) return null;
  return (
    <HibernatedBand session={session} onResume={onResume} unsent={hibernated.unsent ?? undefined} />
  );
}

/**
 * The band itself, for a chat known to be hibernated: what its story draws. `unsent` is what
 * its pane typed once its program was ending, which no program read (SC-4d, #7633): shown
 * here, and handed back to the pane when it is resumed ({@link UnsentNotice}).
 */
export function HibernatedBand({
  session,
  onResume,
  unsent,
}: {
  session: number;
  onResume: () => void;
  unsent?: string;
}) {
  const offScreen = useContext(NoticeOf) !== null;
  const chat = offScreen ? "That chat" : "This chat";
  const typed = unsent === undefined ? "" : shown(unsent);
  return (
    <Notice
      cause={`chat-hibernated:${session}`}
      at="pane"
      label="Hibernated"
      fixes={[{ label: "Resume", onPress: onResume }]}
    >
      {chat} is hibernated: its program ended and its conversation is kept. Resume starts it again
      on its conversation.
      {typed !== "" && (
        <>
          {" "}
          What you typed since was not sent, and is kept until you resume it:{" "}
          <span className="whitespace-pre-wrap">{typed}</span>
        </>
      )}
    </Notice>
  );
}

/**
 * What a pane typed, as the window shows it: each control character (an Enter, a Tab) a space,
 * so it reads as the words typed, and nothing drawn as a terminal would draw it.
 */
function shown(typed: string): string {
  // eslint-disable-next-line no-control-regex
  return typed.replace(/[\u0000-\u001f\u007f]/g, " ").trim();
}

/** What the panes of chats woken typed while they were hibernated, by plane and session. */
const handedBack = new Map<string, string>();

/**
 * **The core handed back what chat `session`'s pane typed while it was hibernated** (SC-4d,
 * #7633), with its woken run: said on that run's pane, unsent, until put away. It is never
 * typed into the woken program: when and how it is delivered is SC-4j's (#7639).
 */
export function unsentHandedBack(plane: PlaneId, session: number, unsent: string) {
  if (shown(unsent) === "") return;
  handedBack.set(keyOf(plane, session), unsent);
  for (const tell of listeners) tell();
}

/**
 * **What the person typed into a chat while it was hibernated, on its woken pane** (SC-4d,
 * #7633): not sent, and said so, with the words, until put away with Dismiss.
 */
export function UnsentNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const key = keyOf(plane, session);
  const unsent = useSyncExternalStore(
    subscribe,
    () => handedBack.get(key),
    () => undefined,
  );
  const offScreen = useContext(NoticeOf) !== null;
  if (unsent === undefined) return null;
  const chat = offScreen ? "That chat" : "This chat";
  return (
    <Notice
      cause={`chat-unsent:${session}`}
      at="pane"
      label="Not sent"
      onDismiss={() => {
        handedBack.delete(key);
        for (const tell of listeners) tell();
      }}
    >
      {chat} was hibernated when you typed this, so it was not sent:{" "}
      <span className="whitespace-pre-wrap">{shown(unsent)}</span> Type it again if you still want
      it.
    </Notice>
  );
}

/**
 * How chat `session` is hibernated, read when the pane mounts and each time the core says a
 * chat's hibernation moved. What cannot be read shows nothing. **A chat read hibernated has no
 * refusal left to say** (#7677): one said for an earlier Hibernate goes, however it was then
 * hibernated, by the person or by purlis.
 */
export function useHibernated(plane: PlaneId, session: number): ChatHibernation | null {
  const [hibernated, setHibernated] = useState<ChatHibernation | null>(null);
  const read = useCallback(() => {
    void commands
      .chatHibernated(plane, session)
      .then((answer) => {
        if (answer.status !== "ok") return;
        setHibernated(answer.data);
        if (answer.data !== null) refusalGone(plane, session);
      })
      .catch(() => {});
  }, [plane, session]);
  useEffect(() => {
    read();
    const again = (on: PlaneId, chat: number) => {
      if (on === plane && chat === session) read();
    };
    readsAgain.add(again);
    let gone = false;
    let stop: (() => void) | undefined;
    void (async () => {
      try {
        const unlisten = await listen<{ plane: PlaneId; session: number }>(
          HIBERNATION_CHANGED,
          (event) => {
            if (event.payload.plane !== plane) return;
            read();
          },
        );
        if (gone) unlisten();
        else stop = unlisten;
      } catch {
        // No window to listen in: a unit test, or a webview being torn down.
      }
    })();
    return () => {
      gone = true;
      readsAgain.delete(again);
      stop?.();
    };
  }, [plane, session, read]);
  return hibernated;
}

/** Why a chat was not hibernated, by plane and session: what the core said when it refused. */
const refusals = new Map<string, string>();
const listeners = new Set<() => void>();

const keyOf = (plane: PlaneId, session: number) => `${plane}:${session}`;

/** The core refused to hibernate chat `session`, saying `why`: said on its pane until put away. */
export function hibernateRefused(plane: PlaneId, session: number, why: string) {
  refusals.set(keyOf(plane, session), why);
  for (const tell of listeners) tell();
}

/** The panes that read their chat's hibernation again when told: see {@link hibernateRefusedFor}. */
const readsAgain = new Set<(plane: PlaneId, session: number) => void>();

/**
 * The core refused to hibernate chat `session` for reason `why`: said on its pane in the
 * window's words, **unless the chat is already hibernated** (#8235). No hibernation moved, so
 * the core sends no {@link HIBERNATION_CHANGED}: the pane reads it again instead, and shows its
 * band, never a refusal beside it.
 */
export function hibernateRefusedFor(plane: PlaneId, session: number, why: Why) {
  if (why === "hibernated") {
    for (const read of readsAgain) read(plane, session);
    return;
  }
  hibernateRefused(plane, session, NOT_HIBERNATED[why]);
}

/** Chat `session` has no refusal to say any more: it was Dismissed, or it is hibernated now. */
function refusalGone(plane: PlaneId, session: number) {
  if (!refusals.delete(keyOf(plane, session))) return;
  for (const tell of listeners) tell();
}

function subscribe(tell: () => void) {
  listeners.add(tell);
  return () => {
    listeners.delete(tell);
  };
}

/**
 * **Why a chat was not hibernated, on its pane** (SC-4a, #7630): the core's sentence, which says
 * what happened and what to do. Put away with Dismiss.
 */
export function HibernateRefusedNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const key = keyOf(plane, session);
  const why = useSyncExternalStore(
    subscribe,
    () => refusals.get(key),
    () => undefined,
  );
  if (why === undefined) return null;
  return (
    <Notice
      cause={`chat-not-hibernated:${session}`}
      at="pane"
      tone="trouble"
      label="Not hibernated"
      onDismiss={() => refusalGone(plane, session)}
    >
      {why}
    </Notice>
  );
}
