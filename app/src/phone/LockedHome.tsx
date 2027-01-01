// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A locked home, on a phone** (part of #10610): what the phone shows in place of its tabs while a
 * server home answers only *locked*, as `docs/server-home-seal.md` ("What the person sees") words it.
 * **Nothing draws it yet but its stories**: no home is sealed today, and no phone can unlock one.
 *
 * - **It is not out of reach**: the home answered. Nothing it sent before is drawn here. The
 *   computer button stays, since the list of computers is the phone's own (`settings`).
 * - **Whether this phone may unlock it is given** (`onUnlock`), never worked out here. Where it may
 *   not there is no Unlock button, not even one that is off, and the words say what can: purlis on
 *   the person's computer, or the recovery code. **The code is typed at the server**, never here.
 * - **An unlock is always a press**, and takes the phone's own Face ID or Touch ID.
 * - **Unlock is offered by reason.** It is there where trying again can help: locked, the phone's
 *   unlock declined, and no answer, which is also what a link that broke comes to. It goes at
 *   every refusal.
 * - **Check {home} again is on every one of them**, since a locked home sends no notice.
 * - **No answer claims nothing**: the home may have unlocked, so the headline does not say locked.
 *   Where purlis could not confirm the home or the server, the headline says it cannot tell.
 * - **Where the keyboard was on Unlock and Unlock goes, it is put on Check again.**
 *
 * For #10610, when this is wired:
 *
 * - **The caller ends `unlocking` with a timeout** to `no_answer`: Check is off while it lasts.
 * - **After `not_this_home` or `not_this_server`, a Check that answers `locked`** must come with a
 *   fresh proof of which server answered before `onUnlock` is given again.
 * - **`Phone` draws the only `main`.** This one draws its own while nothing else holds it.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Laptop } from "lucide-react";
import { Button, IconButton } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { PhonePage } from "./Page";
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

/** Why the home did not open, and what to do. */
function refusedSaid(why: NotUnlocked, home: string): ReactNode {
  switch (why) {
    case "not_allowed":
      return <>This phone may not unlock it. {ELSEWHERE}</>;
    case "wrong_key":
      return `This phone's key does not open ${home}. Unlock it in purlis on your computer, then pair this phone again.`;
    case "not_this_home":
      return (
        <>
          purlis did not unlock {home}: it could not confirm that this is the home this phone paired
          with. Check that it is the right server. {ELSEWHERE}
        </>
      );
    case "older":
      return (
        <>
          {home} went back to an older state after this phone last opened it, as after a restore.{" "}
          {ELSEWHERE}
        </>
      );
    case "not_this_server":
      return (
        <>
          purlis did not unlock {home}: it could not confirm that this is the same server. Check
          that it is the right one. {ELSEWHERE}
        </>
      );
    case "cannot_be_read":
      return (
        <>
          purlis could not unlock {home}: some of what it keeps cannot be read. {ELSEWHERE}
        </>
      );
  }
}

function headlineOf(at: LockedAt, home: string): string {
  if (at.is === "no_answer") return `${home} did not answer`;
  if (at.is === "refused" && (at.why === "not_this_home" || at.why === "not_this_server"))
    return `This phone cannot tell whether this is ${home}`;
  return `${home} is locked`;
}

function bodyOf(at: LockedAt, home: string, unlockName: string, mayUnlock: boolean): ReactNode {
  switch (at.is) {
    case "asking":
      return `Use ${unlockName} to unlock ${home}.`;
    case "declined":
      return `${unlockName} did not go through, so ${home} is still locked.`;
    case "refused":
      return refusedSaid(at.why, home);
    case "no_answer":
      return `purlis cannot tell whether it is unlocked. Check ${home} again to see.`;
    case "locked":
    case "unlocking":
      // Where this phone may, it is named first, and the other ways are under the buttons.
      return mayUnlock ? (
        `Unlock it from this phone with Unlock ${home}. Its chats start again once it is unlocked.`
      ) : (
        <>Its chats start again once it is unlocked. This phone cannot unlock it. {ELSEWHERE}</>
      );
  }
}

export function LockedHome({
  home: named,
  at,
  unlockName,
  checked = false,
  settings,
  onUnlock,
  onCheck,
}: {
  /** The name this phone already knows: a locked home gives none. */
  home: string;
  at: LockedAt;
  /** What the phone's own unlock is called: "Face ID". */
  unlockName: string;
  /** The last Check has just answered, and the home was still locked. */
  checked?: boolean;
  /** What Settings holds, opened from the computer button; no button where it is left out. */
  settings?: ReactNode;
  /** Unlocks it, after the phone's own unlock. Left out where this phone may not. */
  onUnlock?: () => void;
  /** Asks the home again how it stands. */
  onCheck: () => void | Promise<void>;
}) {
  const home = oneLine(named);
  const check = useRef<HTMLButtonElement>(null);
  const computer = useRef<HTMLButtonElement>(null);
  const [isChecking, setChecking] = useState(false);
  const [inSettings, setInSettings] = useState(false);
  const offersUnlock = onUnlock !== undefined && at.is !== "refused";
  const offered = useRef(offersUnlock);
  // Left set when the button is taken away: React says no blur for a node it removes.
  const onUnlockButton = useRef(false);
  useEffect(() => {
    const went = offered.current && !offersUnlock;
    offered.current = offersUnlock;
    if (went && onUnlockButton.current && document.activeElement === document.body)
      check.current?.focus();
    if (!offersUnlock) onUnlockButton.current = false;
  }, [offersUnlock]);
  const wasInSettings = useRef(false);
  useEffect(() => {
    if (wasInSettings.current && !inSettings) computer.current?.focus();
    wasInSettings.current = inSettings;
  }, [inSettings]);

  const checks = () => {
    const asked = onCheck();
    if (asked === undefined) return;
    setChecking(true);
    return asked.finally(() => setChecking(false));
  };

  if (inSettings)
    return (
      <main className="phone">
        <PhonePage title="Settings" back={{ to: home, go: () => setInSettings(false) }}>
          {settings}
        </PhonePage>
      </main>
    );
  return (
    <main className="phone">
      <div className="phone-locked">
        <div className="phone-locked-end">
          {settings !== undefined && (
            <IconButton
              ref={computer}
              size="touch"
              variant="ghost"
              aria-label="Your computer and settings"
              icon={<Laptop aria-hidden size={22} />}
              onPress={() => setInSettings(true)}
            />
          )}
        </div>
        {/* The family takes `role` on its root only, so a change is said with the buttons'
            names after it. */}
        <EmptyState
          role="status"
          headline={headlineOf(at, home)}
          body={bodyOf(at, home, unlockName, onUnlock !== undefined)}
          action={
            <>
              {offersUnlock && (
                <Button
                  size="touch"
                  variant="primary"
                  pending={at.is === "unlocking"}
                  pendingSays={`Unlocking ${home}…`}
                  unavailable={at.is === "asking" || isChecking}
                  onPress={onUnlock}
                  onFocus={() => {
                    onUnlockButton.current = true;
                  }}
                  onBlur={() => {
                    onUnlockButton.current = false;
                  }}
                >
                  {`Unlock ${home}`}
                </Button>
              )}
              <Button
                ref={check}
                size="touch"
                unavailable={at.is === "asking" || at.is === "unlocking"}
                onPress={checks}
              >
                {`Check ${home} again`}
              </Button>
            </>
          }
        />
        <div className="phone-locked-after">
          {/* Always here, so that the words are heard as they arrive. */}
          <p role="status" className="ui-text-meta">
            {checked && !isChecking ? "Checked just now" : ""}
          </p>
          {offersUnlock && (
            <p className="ui-text-secondary">
              You can also unlock it in purlis on your computer, or run {COMMAND} on the server and
              type your recovery code.
            </p>
          )}
        </div>
      </div>
    </main>
  );
}
