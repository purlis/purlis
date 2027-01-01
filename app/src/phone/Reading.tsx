// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a screen read from the home draws** (#9763): that it is being read, that the home did
 * not answer, with Try again, **that a value in it could not be masked, so it is read on the
 * computer**, or the thing itself. Every read screen of the phone layout stands on it, so none
 * can draw what the home did not mask.
 */
import { useEffect, useState, type ReactNode } from "react";
import { Button } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import type { Read } from "./home";

/** That `what` is being read. */
export const BeingRead = ({ what }: { what: string }) => (
  <EmptyState role="status" variant="panel" headline={`Reading the ${what}`} />
);

const TryAgain = ({ onAgain }: { onAgain: () => void }) => (
  <Button size="touch" onPress={onAgain}>
    Try again
  </Button>
);

/** That the home did not answer for `what`, with Try again. */
export const NotAnswered = ({ what, onAgain }: { what: string; onAgain: () => void }) => (
  <EmptyState
    role="status"
    variant="panel"
    headline={`The ${what} couldn't be read`}
    body="Your computer didn't answer."
    action={<TryAgain onAgain={onAgain} />}
  />
);

/** Why the home keeps a chat's screen and its other reads to itself where the chat may have shown what
 *  the home does not know, and the way to them. **It says no time**: the chat may be one from before an
 *  update or a restart, one resumed from such a chat, or one open as the home let go of what it knew. */
export const FROM_BEFORE =
  "purlis may not know every secret this chat has shown, so it keeps this on your computer. To see it here, open Settings › You › This machine › Phones › Older chats on your computer and press Show on phones.";

/** What is said of something that may be shown by itself soon. It says no reason. */
const NOT_YET = "It may be shown in a moment.";

/** That `what` can't be shown yet, with Try again. */
export const NotShownYet = ({ what, onAgain }: { what: string; onAgain: () => void }) => (
  <EmptyState
    role="status"
    variant="panel"
    headline={`The ${what} can't be shown yet`}
    body={NOT_YET}
    action={<TryAgain onAgain={onAgain} />}
  />
);

/** That `what` is read on the computer. It says why only for a chat the person can let phones be shown,
 *  as the phone is told no other reason. With Try again for that one, as a read is made once: `onAgain`
 *  makes it again after they have. */
export function OnTheComputer({
  what,
  tooLarge = false,
  fromBefore = false,
  onAgain,
}: {
  what: string;
  tooLarge?: boolean;
  fromBefore?: boolean;
  onAgain?: () => void;
}) {
  if (tooLarge)
    return (
      <EmptyState
        role="status"
        variant="panel"
        headline={`The ${what} is too large to show on a phone`}
        body="Open the chat on your computer to read it."
      />
    );
  return (
    <EmptyState
      role="status"
      variant="panel"
      headline={`The ${what} can't be shown ${fromBefore ? "here" : "on a phone"}`}
      body={fromBefore ? FROM_BEFORE : "Open the chat on your computer to read it."}
      action={fromBefore && onAgain !== undefined ? <TryAgain onAgain={onAgain} /> : undefined}
    />
  );
}

/** Why the home keeps one message to itself. */
export const MAY_HOLD_A_SECRET = "It may hold a secret that purlis can't mask.";

type Got<T> = { from: () => Promise<Read<T>>; tries: number; read?: Read<T> };

export function Reading<T>({
  read,
  what,
  children,
}: {
  /** Reads it. Held by the caller (`useCallback`), since a new one is a new read. */
  read: () => Promise<Read<T>>;
  /** What it is, in a sentence: "report". */
  what: string;
  children: (shown: T) => ReactNode;
}) {
  const [tries, setTries] = useState(0);
  const [got, setGot] = useState<Got<T>>();
  useEffect(() => {
    let left = false;
    const take = (one?: Read<T>) => {
      if (!left) setGot({ from: read, tries, read: one });
    };
    read().then(take, () => take());
    return () => {
      left = true;
    };
  }, [read, tries]);
  if (got?.from !== read || got.tries !== tries) return <BeingRead what={what} />;
  const again = () => setTries((was) => was + 1);
  if (got.read === undefined) return <NotAnswered what={what} onAgain={again} />;
  if (!got.read.masked && got.read.waits) return <NotShownYet what={what} onAgain={again} />;
  if (!got.read.masked)
    return (
      <OnTheComputer
        what={what}
        tooLarge={got.read.tooLarge}
        fromBefore={got.read.fromBefore}
        onAgain={again}
      />
    );
  return children(got.read.shown);
}
