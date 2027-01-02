// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The window's half of the asks' system notifications** (#1694, spec #1688, I-7; #1989).
 *
 * The core decides what is sent (`asknotify.rs`): a Blocking ask raises a notification, and of
 * the updates only a task of the person's that failed, or finished after a long while with them
 * away (#6005), whose click opens its line in Updates; a chat has one, updated in place; a burst
 * of chats shares one; and nothing is sent while the person is looking, at the chat itself or at
 * Asks in the window in front. Two things only the window knows, and it says them here:
 *
 * - **whether a project's Inbox is open** ({@link useInboxOpenTold}), which the core reads with
 *   whether that window is focused and has the project in front;
 * - **what a click on a notification lands on** ({@link useNotificationLanding}): the first chat
 *   it counted that still waits ({@link landsOn}), brought forward beside its row in Asks.
 *
 * **A click is read as the window coming to the front.** On the desktop the system brings the
 * app forward when its notification is clicked, and tells it nothing more, so the window holds
 * the last notification sent while it was behind and lands on it the next time it gets the
 * focus, once. A window already in front when one was sent holds nothing: no click can bring it
 * forward, and a later return to it is not that click.
 */
import { useEffect, useRef } from "react";
import { commands } from "./bindings";
import { listen } from "./here";

/** The event the core sends the window holding a project when it notified about a chat's asks. */
export const ASKS_NOTIFIED = "asks-notified";

/** Where a notification lands: a project's Inbox, at the group of `session`, the first chat
 *  it counted, or of the first of `sessions` (every chat it counted, in order) still waiting.
 *  One about a task that ended (#6005) names its line in Updates, `update`, which opens there
 *  read in place (#5651). One about a key a save held back (#10580) opens the Saving view. */
export type Landing = {
  plane: string;
  session: number;
  sessions?: number[];
  update?: string;
  saving?: boolean;
};

const isLanding = (said: unknown): said is Landing => {
  if (typeof said !== "object" || said === null) return false;
  const { plane, session, sessions, update } = said as Record<string, unknown>;
  return (
    typeof plane === "string" &&
    (update === undefined || typeof update === "string") &&
    Number.isInteger(session) &&
    (sessions === undefined ||
      (Array.isArray(sessions) && sessions.every((one) => Number.isInteger(one))))
  );
};

/** **The chat a landing opens the Inbox at**: the first it counted that still `waits`, since
 *  one may have been answered elsewhere meanwhile; none when none does. */
export function landsOn(to: Landing, waits: (session: number) => boolean): number | undefined {
  return (to.sessions ?? [to.session]).find(waits);
}

/**
 * Tells the core whether `plane`'s Inbox is open in this window, each time that changes, and
 * that it is closed once the project's view goes. Best effort: a core that does not hear it
 * reads the Inbox as closed, so a notification is sent rather than held back.
 */
export function useInboxOpenTold(plane: string, open: boolean): void {
  useEffect(() => {
    void commands.inboxShown(plane, open).catch(() => undefined);
    return () => {
      if (open) void commands.inboxShown(plane, false).catch(() => undefined);
    };
  }, [plane, open]);
}

/**
 * Lands on the Inbox at a notification's group (`land`) when the window comes to the front
 * after the core sent one while it was behind: the latest one, once.
 */
export function useNotificationLanding(land: (to: Landing) => void): void {
  const landing = useRef(land);
  useEffect(() => {
    landing.current = land;
  }, [land]);
  useEffect(() => {
    let waiting: Landing | undefined;
    let gone = false;
    const stop = listen<unknown>(ASKS_NOTIFIED, (said) => {
      if (!isLanding(said.payload)) return;
      waiting = document.hasFocus() ? undefined : said.payload;
    }).catch(() => undefined);
    const focused = () => {
      if (gone || waiting === undefined) return;
      const to = waiting;
      waiting = undefined;
      landing.current(to);
    };
    window.addEventListener("focus", focused);
    return () => {
      gone = true;
      window.removeEventListener("focus", focused);
      void stop.then((off) => off?.()).catch(() => undefined);
    };
  }, []);
}
