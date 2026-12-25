// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useContext, useState } from "react";
import type { MemoryEndedShown, PlaneId } from "./bindings";
import { memoryEndedOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice, NoticeOf } from "./Notice";

/**
 * **What Dismiss put away, for as long as this window runs**: how many of each chat's processes
 * had been ended by then, by its project and chat. Kept outside the pane so moving to another tab
 * and back does not bring it back. Another process ended is shown.
 */
const dismissedReports = new Map<string, number>();

/** Forgets every dismissal: for a test. */
export function forgetMemoryEndedDismissals(): void {
  dismissedReports.clear();
}

/**
 * **A process of this chat's its runner ended for want of memory, on its pane** (#10429): which,
 * what it used, what the chat used in all, its share and what the runner has. The chat is told the
 * same at its next command. It goes on Dismiss, until another is ended.
 */
export function MemoryEndedNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const ended = useChatsSelect(useChatsHere(), (states) => memoryEndedOf(states, session));
  if (ended === undefined) return null;
  return <MemoryEndedLine plane={plane} session={session} ended={ended} />;
}

/** The Notice for `ended`, as {@link MemoryEndedNotice} draws it. */
export function MemoryEndedLine({
  plane,
  session,
  ended,
}: {
  plane: PlaneId;
  session: number;
  ended: MemoryEndedShown;
}) {
  /** "this chat" on its own pane; "it" where its path is said first (#1538). */
  const offScreen = useContext(NoticeOf) !== null;
  const chat = `${plane}\u0000${session}`;
  const [dismissed, setDismissed] = useState(() => dismissedReports.get(chat));
  if (dismissed === ended.times) return null;
  const { program, by_the_kernel, used, chat_used, share, total, chats } = ended;
  const its = offScreen ? "its" : "this chat's";
  const process =
    program === null ? (
      <>one of {its} processes</>
    ) : (
      <>
        {its} <code className="ui-text-code">{program}</code>
      </>
    );
  return (
    <Notice
      cause={`memory-ended:${session}`}
      at="pane"
      tone="trouble"
      label="Process ended for memory"
      onDismiss={() => {
        dismissedReports.set(chat, ended.times);
        setDismissed(ended.times);
      }}
    >
      {by_the_kernel ? (
        <>The kernel ended {process}, because the runner was out of memory.</>
      ) : (
        <>purlis ended {process}, because the runner was running out of memory.</>
      )}{" "}
      It used {used}. {offScreen ? "The chat" : "This chat"} used {chat_used} in all, and its share
      is {share}: the runner has {total} for {chats} {chats === 1 ? "chat" : "chats"}. The chat is
      told at its next command.
    </Notice>
  );
}
