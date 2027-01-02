// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What this phone approves with, as its screens say it** (ADR 0136 as amended 2026-12-26).
 *
 * - **While Face ID or Touch ID can't be used the phone is reading only**: {@link ReadsOnly} says
 *   why, with the way out, on every screen that would ask for it. What needs neither (Deny, Stop, a
 *   mark) stays.
 * - **A phone paired before approval keys changes its key once**: {@link KeyStep} offers that on
 *   the Inbox and in Settings, says the last day of the old key, and then that the computer waits
 *   for its press. It is never done unasked.
 *
 * It decides nothing: the app says how things stand (`Approval` in `home.ts`).
 */
import { useEffect, useRef, useState } from "react";
import { daySaid } from "../daySaid";
import { Button } from "../ui/button/Button";
import { NEVER_TOLD } from "../ui/gettingStuck";
import type { Approval, ApprovalWays } from "./home";
import { asASentence } from "./said";

/** What the phone's own unlock is called. */
export const unlockName = (approval?: Pick<Approval, "unlock">): string =>
  approval?.unlock === "touch" ? "Touch ID" : "Face ID";

/** What a phone that can't approve is told before it pairs, as the computer says it too. */
export const ONLY_READS = "This phone can read here, and can't approve.";

const WAITING = "Waiting for your computer. Open the list of phones there and press Use this key.";

/** Why the phone is reading only, and what to do about it. */
export function readsOnlySaid({ unlock, reads_only, pairs_again }: Approval): string | undefined {
  const name = unlockName({ unlock });
  switch (reads_only) {
    case undefined:
      return undefined;
    case "locked":
      return `${name} is locked, so this phone is reading only. Lock your iPhone and unlock it with its passcode, then try again.`;
    case "not_set_up":
      return `${name} isn't set up, so this phone is reading only. Set it up in Settings, ${name} & Passcode${pairs_again === true ? ", then pair again" : ""}.`;
    case "off_for_purlis":
      return `purlis may not use ${name}, so this phone is reading only. Allow it in Settings, purlis.`;
    case "none_here":
      return "This iPhone has no Face ID or Touch ID, so it is reading only. Answer on your computer.";
    case "unavailable":
      return `${name} can't be used right now, so this phone is reading only. Leave purlis and open it again, then try again.`;
    case "key_gone":
      return `${unlock === "touch" ? "Your fingerprints" : name} changed on this iPhone, so it is reading only. Pair it again to answer from it.`;
    case "no_key":
      return "This phone has no key for approvals, so it is reading only. Pair it again to answer from it.";
    case "waiting":
      return WAITING;
  }
}

/** **Why the phone is reading only**, with the way out where the phone has one. Nothing while it
 *  approves. */
export function ReadsOnly({ approval, ways }: { approval?: Approval; ways?: ApprovalWays }) {
  const said = approval === undefined ? undefined : readsOnlySaid(approval);
  if (said === undefined) return null;
  const why = approval?.reads_only;
  return (
    <div className="phone-approval" {...NEVER_TOLD}>
      <p role="status" className="ui-text-secondary">
        {said}
      </p>
      {ways !== undefined && why === "off_for_purlis" && (
        <Button size="touch" onPress={ways.openSettings}>
          Open Settings
        </Button>
      )}
      {ways !== undefined && (why === "key_gone" || why === "no_key") && (
        <Button size="touch" onPress={ways.pairAgain}>
          Pair again
        </Button>
      )}
    </div>
  );
}

/** Whether {@link KeyStep} has anything to say. */
export const hasKeyStep = (approval?: Approval): approval is Approval =>
  approval !== undefined &&
  approval.reads_only === undefined &&
  (approval.step !== undefined || approval.until !== undefined);

/** **The change of an old key for an approval key**: offered, on its way, or waiting for the press
 *  at the computer. Nothing for a phone that has one, or that is reading only. */
export function KeyStep({ approval, ways }: { approval?: Approval; ways?: ApprovalWays }) {
  const [isMaking, setMaking] = useState(false);
  const [said, setSaid] = useState<string>();
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);
  if (!hasKeyStep(approval)) return null;
  const { step, until } = approval;
  const name = unlockName(approval);
  const now = (words?: string) => {
    if (gone.current) return;
    setMaking(false);
    setSaid(words);
  };
  const make = () => {
    if (isMaking || ways === undefined) return;
    setMaking(true);
    setSaid(undefined);
    ways.changeKey().then(
      (given) => {
        if (given.is === "given") return now();
        if (given.is === "declined")
          return now(`${name} didn't go through, so the key wasn't changed.`);
        now(`The key wasn't changed. ${asASentence(given.why)}`);
      },
      () => now("The key wasn't changed. Try again."),
    );
  };
  return (
    <div className="phone-approval" {...NEVER_TOLD}>
      {step === "waiting" ? (
        <p role="status" className="ui-text-body">
          {WAITING}
        </p>
      ) : (
        step === "offered" && (
          <p className="ui-text-body">
            {`Approve with ${name} only. This phone makes a new key for approvals.`}
          </p>
        )
      )}
      {until !== undefined && (
        <p className="ui-text-secondary">
          {`The key it has now works until ${daySaid(until)}. After that, this phone is reading only.`}
        </p>
      )}
      {step === "offered" && (
        <>
          <p role="status" className="phone-line ui-text-secondary">
            {isMaking ? `Use ${name} to make the new key.` : said}
          </p>
          <Button size="touch" variant="primary" pending={isMaking} onPress={make}>
            Continue
          </Button>
        </>
      )}
    </div>
  );
}
