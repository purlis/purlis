// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A locked home, on a phone** (part of #10610): what the phone shows in place of its tabs while a
 * server home answers only *locked*, as `docs/server-home-seal.md` ("What the person sees") words it.
 * **Nothing draws it yet but its stories**: no home is sealed today, and no phone can unlock one.
 *
 * - **It is not out of reach**: the home answered. Nothing it sent before is drawn here.
 * - **Whether this phone may unlock it is given** (`onUnlock`), never worked out here. Where it may
 *   not there is no Unlock button, not even one that is off, and the words say what can: purlis on
 *   the person's computer, or the recovery code. **The code is typed at the server**, never here.
 * - **An unlock is always a press**, and takes the phone's own Face ID or Touch ID.
 * - **Check {home} again is on every one of them**, since a locked home sends no notice.
 * - **No answer claims nothing**: the home may have unlocked, so the headline does not say locked.
 * - **The keyboard is never lost**: where the Unlock button it was on goes, it is on Check again.
 */
import { useEffect, useRef, type ReactNode } from "react";
import { Button } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { oneLine } from "./said";

/** Why an unlock did not open the home: the home's answer, or what the phone found by itself. */
export type NotUnlocked =
  /** The home's list says this phone may not. */
  | "not_allowed"
  /** The key was wrong, or the phone no longer has it. */
  | "wrong_key"
  /** A signature does not check. */
  | "not_this_home"
  /** The home is behind what this phone remembers. */
  | "older"
  /** The server's proof does not hold. */
  | "not_this_server"
  /** A store or the seal's record cannot be read. */
  | "cannot_be_read";

/** Where the phone is with a locked home. */
export type LockedAt =
  | { is: "locked" }
  /** The phone is asking for its own unlock. */
  | { is: "asking" }
  /** The phone's own unlock did not go through, so nothing was sent. */
  | { is: "declined" }
  | { is: "unlocking" }
  | { is: "refused"; why: NotUnlocked }
  /** Nothing came back, so it may have unlocked. */
  | { is: "no_answer" };

const COMMAND = <code className="ui-text-code">purlis home unlock</code>;

/** What unlocks a home where this phone does not. */
const ELSEWHERE = (
  <>
    Unlock it in purlis on your computer, or run {COMMAND} on the server and type your recovery
    code.
  </>
);

/** Why the home is still locked, and what to do. */
function refusedSaid(why: NotUnlocked, home: string): ReactNode {
  switch (why) {
    case "not_allowed":
      return (
        <>
          {home} is still locked: this phone may not unlock it. {ELSEWHERE}
        </>
      );
    case "wrong_key":
      return `This phone's key does not open ${home}. Unlock it in purlis on your computer, then pair this phone again.`;
    case "not_this_home":
      return `purlis did not unlock ${home}: it could not confirm that this is the home this phone paired with. Check that it is the right server.`;
    case "older":
      return (
        <>
          {home} went back to an older state after this phone last opened it, as after a restore.{" "}
          {ELSEWHERE}
        </>
      );
    case "not_this_server":
      return `purlis did not unlock ${home}: it could not confirm that this is the same server. Check that it is the right one.`;
    case "cannot_be_read":
      return `purlis could not unlock ${home}: some of what it keeps cannot be read. Open purlis on your computer to see what.`;
  }
}

function bodyOf(at: LockedAt, home: string, unlockName: string, mayUnlock: boolean): ReactNode {
  switch (at.is) {
    case "asking":
      return `Use ${unlockName} to unlock ${home}.`;
    case "declined":
      return `${unlockName} didn't go through, so ${home} is still locked.`;
    case "refused":
      return refusedSaid(at.why, home);
    case "no_answer":
      return "purlis can't tell whether it is unlocked. Check it again to see.";
    case "locked":
    case "unlocking":
      return (
        <>
          Its chats start again once it is unlocked.{" "}
          {mayUnlock ? null : "This phone cannot unlock it. "}
          {ELSEWHERE}
        </>
      );
  }
}

export function LockedHome({
  home: named,
  at,
  unlockName,
  onUnlock,
  onCheck,
}: {
  /** The name this phone already knows: a locked home gives none. */
  home: string;
  at: LockedAt;
  /** What the phone's own unlock is called: "Face ID". */
  unlockName: string;
  /** Unlocks it, after the phone's own unlock. Left out where this phone may not. */
  onUnlock?: () => void;
  /** Asks the home again how it stands. */
  onCheck: () => void | Promise<void>;
}) {
  const home = oneLine(named);
  const check = useRef<HTMLButtonElement>(null);
  const isAtWork = at.is === "asking" || at.is === "unlocking";
  const offersUnlock = onUnlock !== undefined && at.is !== "refused" && at.is !== "no_answer";
  const offered = useRef(offersUnlock);
  useEffect(() => {
    const went = offered.current && !offersUnlock;
    offered.current = offersUnlock;
    if (went && document.activeElement === document.body) check.current?.focus();
  }, [offersUnlock]);
  return (
    <main className="phone">
      <div className="phone-locked">
        <EmptyState
          role="status"
          headline={at.is === "no_answer" ? `${home} didn't answer` : `${home} is locked`}
          body={bodyOf(at, home, unlockName, onUnlock !== undefined)}
          action={
            <>
              {offersUnlock && (
                <Button
                  size="touch"
                  variant="primary"
                  pending={isAtWork}
                  pendingSays={`Unlocking ${home}…`}
                  onPress={onUnlock}
                >
                  {`Unlock ${home}`}
                </Button>
              )}
              <Button ref={check} size="touch" unavailable={isAtWork} onPress={onCheck}>
                {`Check ${home} again`}
              </Button>
            </>
          }
        />
      </div>
    </main>
  );
}
