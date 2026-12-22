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
  if (got?.from !== read || got.tries !== tries)
    return <EmptyState role="status" variant="panel" headline={`Reading the ${what}`} />;
  if (got.read === undefined)
    return (
      <EmptyState
        role="status"
        variant="panel"
        headline={`The ${what} couldn't be read`}
        body="Your computer didn't answer."
        action={
          <Button size="touch" onPress={() => setTries((was) => was + 1)}>
            Try again
          </Button>
        }
      />
    );
  if (!got.read.masked && got.read.tooLarge)
    return (
      <EmptyState
        role="status"
        variant="panel"
        headline={`The ${what} is too large to show on a phone`}
        body="Open the chat on your computer to read it."
      />
    );
  if (!got.read.masked)
    return (
      <EmptyState
        role="status"
        variant="panel"
        headline={`The ${what} can't be shown on a phone`}
        body="It may hold a secret that purlis can't mask. Open the chat on your computer to read it."
      />
    );
  return children(got.read.shown);
}
