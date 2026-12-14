// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type PlaneId, type QueuedMergesUnread, type QueuedUnread } from "./bindings";
import { listen } from "./here";
import { Notice } from "./Notice";

/** The event the core sends each time a project's unread queued requests change. */
export const QUEUED_MERGES_UNREAD = "queued-merges-unread";

/** What the core said, as a list: a window test's stand-in may answer nothing. */
function listed(said: unknown): readonly QueuedUnread[] {
  return Array.isArray(said) ? (said as QueuedUnread[]) : [];
}

/** One request, told from every other. */
const nameOf = (one: QueuedUnread) => `${one.host}/${one.repo}#${one.number}`;

/**
 * **A request last seen in a merge queue, which the forge no longer says of** (#9491).
 *
 * While a request waits in its merge queue, purlis refuses a chat that would change its base.
 * Where the forge can't be read for a while (a sign-in that ended, a repo that went), that would
 * hold for good with nothing said, so this names the request, with **Stop waiting**, which lets
 * it go. It goes by itself once the forge answers. **One put away comes back** when a chat is
 * refused for its request (#9548, #9592): the refusal tells the chat to ask the person for Stop
 * waiting, and the core names that request as it says the list again. Others put away stay away.
 */
export function QueuedMergeUnreadNotice({ plane }: { plane: PlaneId }) {
  const [held, setHeld] = useState<{ plane: PlaneId; unread: readonly QueuedUnread[] }>();
  // What a press was refused with, and the requests put away, each by the request's name.
  const [said, setSaid] = useState<Readonly<Record<string, string>>>({});
  const [putAway, setPutAway] = useState<ReadonlySet<string>>(new Set());
  useEffect(() => {
    let gone = false;
    let stop: (() => void) | undefined;
    // A word heard before the read answered is newer than the read, and wins.
    let heard = false;
    void (async () => {
      try {
        const unlisten = await listen<QueuedMergesUnread>(QUEUED_MERGES_UNREAD, (event) => {
          if (event.payload.plane !== plane) return;
          heard = true;
          const unread = listed(event.payload.unread);
          setHeld({ plane, unread });
          // One no longer listed is forgotten, so it is said again once it is unread once more;
          // the one a chat was refused for comes back now (#9592).
          const names = new Set(unread.map(nameOf));
          const refused = event.payload.refused ? nameOf(event.payload.refused) : undefined;
          setPutAway((was) => new Set([...was].filter((one) => names.has(one) && one !== refused)));
        });
        if (gone) unlisten();
        else stop = unlisten;
      } catch {
        // No window to listen in: a unit test, or a webview being torn down.
      }
      try {
        const now = await commands.queuedMergesUnread(plane);
        if (!gone && !heard && now.status === "ok") setHeld({ plane, unread: listed(now.data) });
      } catch {
        // What cannot be read shows nothing.
      }
    })();
    return () => {
      gone = true;
      stop?.();
    };
  }, [plane]);
  const unread = held?.plane === plane ? held.unread : [];
  const stopWaiting = (one: QueuedUnread) =>
    void commands.stopWaitingForQueuedMerge(plane, one.host, one.repo, one.number).then((done) => {
      if (done.status === "error")
        setSaid((was) => ({
          ...was,
          [nameOf(one)]: `purlis could not stop waiting: ${done.error}`,
        }));
    });
  return unread
    .filter((one) => !putAway.has(nameOf(one)))
    .map((one) => (
      <Notice
        key={nameOf(one)}
        cause={`queued-merge-unread:${plane}:${nameOf(one)}`}
        tone="attention"
        label="Merge queue not read"
        fixes={[{ label: "Stop waiting", onPress: () => stopWaiting(one) }]}
        onDismiss={() => setPutAway((was) => new Set([...was, nameOf(one)]))}
      >
        purlis can't read from {one.host} whether request {one.number} of {one.repo} is still in its
        merge queue, so no chat may change its base. Look at it on the forge. If it has merged or
        left the queue, press Stop waiting.
        {said[nameOf(one)] !== undefined && <> {said[nameOf(one)]}</>}
      </Notice>
    ));
}
