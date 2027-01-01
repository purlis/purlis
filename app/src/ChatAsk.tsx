// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, type ReactNode } from "react";
import { AlertDialog } from "./ui/dialog/Dialog";
import type { UsageDataScreen } from "./ui/gettingStuck";

/**
 * **The question a chat Notice asks before it does what cannot be taken back** (NO-3): Forget
 * this chat… (its record is dropped) and Start fresh (its program ends, and it starts again).
 *
 * The family's `AlertDialog`, for `EndingChat`'s reasons: an answer that loses something is a
 * question that must be answered, Escape is Cancel, and a click outside answers nothing. Cancel
 * leads and has the focus, so a stray Return loses nothing. **A refusal stays in the
 * question** (`trouble`), in the core's words, so the operator reads why next to what they
 * asked, and the thing it was about is left as it was.
 */
export function ChatAsk({
  title,
  says,
  answer,
  warns,
  trouble,
  reread,
  busy,
  onAnswer,
  onCancel,
  afterClose,
  screen,
  children,
}: {
  title: string;
  /** What happens, said plainly. */
  says: string;
  /** What the answer is about, drawn under `says` as part of the description: the profile
   *  approval's own sentence and line (`ProfileApproval.tsx`, #1246), so the question shows
   *  exactly what the picker shows. */
  children?: ReactNode;
  /** The button that does it: its verb. */
  answer: string;
  /** What the answer would interrupt (`oneChatInterrupted`), said as part of the description, so it
   *  is announced with it. */
  warns?: string;
  /** The core's refusal of the last answer. */
  trouble?: string;
  /** Counts the times what is asked about has changed under the question: each puts the keyboard
   *  back on Cancel, so the next yes is a deliberate one. */
  reread?: number;
  /** Whether the answer is being carried out, so it cannot be given twice. */
  busy: boolean;
  onAnswer: () => void;
  onCancel: () => void;
  /** Where the focus goes once the question has closed; back to what had it when not given. */
  afterClose?: () => void;
  /** Its place on Usage data's list of screens (`ui/gettingStuck.ts`): none tells nothing. */
  screen?: UsageDataScreen;
}) {
  const refusal = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    if (!reread) return;
    refusal.current
      ?.closest('[data-scope="dialog"][data-part="root"]')
      ?.querySelector<HTMLElement>('[data-dialog-action="cancel"]')
      ?.focus();
  }, [reread]);
  return (
    <AlertDialog
      onClose={() => {
        if (!busy) onCancel();
      }}
      title={title}
      // One description holding both, so a screen reader announces the warning with what the
      // answer does (#1246 review).
      description={
        <>
          <p className="honest">{says}</p>
          {warns && <p className="honest mid-turn">{warns}</p>}
          {children}
        </>
      }
      afterClose={afterClose}
      screen={screen}
      cancel={{ unavailable: busy }}
      main={{
        children: answer,
        variant: "danger",
        // Unavailable while it is carried out, never disabled: the keyboard stays on it, for a
        // refusal.
        "aria-disabled": busy || undefined,
        "aria-busy": busy,
        onPress: () => {
          if (!busy) onAnswer();
        },
      }}
    >
      {trouble && (
        <p ref={refusal} className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </AlertDialog>
  );
}

/**
 * **Where the keyboard goes once a question has made its own Notice go** (#1246): Forget this
 * chat… drops the Notice it was asked from, so the dialog's return to it would land on the page.
 * The next Notice standing in the same band, at its first button; with none, the strip's tab in
 * front.
 *
 * `band` is the band the Notice stood in, found when the question was asked: by then the Notice
 * is gone, and WebKit does not focus a pressed button, so the focus cannot say where it was.
 */
export function focusAfterNoticeGone(band: Element | null, strip: Element | null): void {
  const next =
    // A Notice's box, or its row in the Notices view (#5649).
    band?.querySelector<HTMLElement>(
      ':is([data-scope="notice"], [data-scope="message"])[data-part="root"] button',
    ) ??
    strip?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
    strip?.querySelector<HTMLElement>('[role="tab"]');
  next?.focus();
}
