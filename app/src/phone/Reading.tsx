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

/** That the home did not answer for `what`, with Try again. */
export const NotAnswered = ({ what, onAgain }: { what: string; onAgain: () => void }) => (
  <EmptyState
    role="status"
    variant="panel"
    headline={`The ${what} couldn't be read`}
    body="Your computer didn't answer."
    action={
      <Button size="touch" onPress={onAgain}>
        Try again
      </Button>
    }
  />
);

/** Why the home keeps a chat's screen and its other reads to itself where the chat began before what
 *  it knows of the chat's secrets, and the way to them. */
export const FROM_BEFORE =
  "This chat began before purlis was updated or restarted, so a secret it showed then may not be masked. To see it here, open Settings on your computer, go to Phones and press Show on phones.";

/** That `what` is read on the computer, and why. */
export function OnTheComputer({
  what,
  tooLarge = false,
  fromBefore = false,
}: {
  what: string;
  tooLarge?: boolean;
  fromBefore?: boolean;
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
      headline={`The ${what} can't be shown on a phone`}
      body={
        fromBefore ? FROM_BEFORE : `${MAY_HOLD_A_SECRET} Open the chat on your computer to read it.`
      }
    />
  );
}

/** Why the home keeps something to itself. */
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
  if (got.read === undefined)
    return <NotAnswered what={what} onAgain={() => setTries((was) => was + 1)} />;
  if (!got.read.masked)
    return (
      <OnTheComputer what={what} tooLarge={got.read.tooLarge} fromBefore={got.read.fromBefore} />
    );
  return children(got.read.shown);
}
