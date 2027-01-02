// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Pairing this phone with a computer, as the page shows it** (#9911, ADR 0136 §4): scan the
 * computer's code, show the six digits once the computer waits for them, and say whether the
 * phone is paired. The camera, the keys, the unlock and the connection are the native half's: the
 * page asks it (`bridge.ts`) and shows what each step came to. **The same steps add a computer**
 * to those the phone has (#10101), pushed over Settings; removing one is Settings' own.
 */
import { useEffect, useRef, useState } from "react";
import { ONLY_READS, unlockName } from "../../app/src/phone/Approvals";
import { computersSaid } from "../../app/src/phone/Settings";
import { Button } from "../../app/src/ui/button/Button";
import { EmptyState } from "../../app/src/ui/empty-state/EmptyState";
import { WAY_OUT } from "../../app/src/ui/gettingStuck";
import type { PairedHome, Pairing, PairingSaid, UnlockStands } from "./bridge";
import { endedSaid } from "./pairingWords";

type Step =
  | { at: "unpaired"; said?: string }
  | { at: "pairing" }
  | { at: "number"; number: string }
  | { at: "paired"; home: PairedHome };

const HOW_TO_PAIR =
  "On your computer, open Settings, Phones and choose Pair a phone. Then scan the code it shows.";

/** What pairing `added` beside `had` came to, as the person is told it: this version shows one
 *  computer's chats at a time, the first one paired (#10097 shows them all). */
function addedSaid(added: PairedHome, had: readonly PairedHome[]): string {
  if (had.some((one) => one.home === added.home))
    return "This phone was paired with it before, and uses the new pairing from now on.";
  const names = computersSaid(had.map(({ home, name, address }) => ({ id: home, name, address })));
  const shown = (had.length > 0 && names.get(had[0].home)) || "the other computer";
  return `This version shows one computer's chats at a time, and stays on ${shown}. To see the new computer's chats, remove the pairing with ${shown} in Settings.`;
}

/** **How the phone's Face ID or Touch ID stands**, read as the screen opens and each time the app
 *  comes back to the front: the person may have been in the phone's Settings. */
function useStands(native: Pairing): UnlockStands | undefined {
  const [stands, setStands] = useState<UnlockStands>();
  useEffect(() => {
    let gone = false;
    const look = () => {
      if (document.visibilityState === "hidden") return;
      native.stands().then(
        (now) => {
          if (!gone) setStands(now);
        },
        // Outside the app nothing answers, and nothing is said of it.
        () => undefined,
      );
    };
    look();
    document.addEventListener("visibilitychange", look);
    return () => {
      gone = true;
      document.removeEventListener("visibilitychange", look);
    };
  }, [native]);
  return stands;
}

export function PairWithComputer({
  native,
  said,
  beside,
  isAgain = false,
  onUnderWay,
  onPaired,
  onDone,
}: {
  native: Pairing;
  /** What to say first: what removing the last pairing came to. */
  said?: string;
  /** The computers the phone has, where this adds one to them. */
  beside?: readonly PairedHome[];
  /** Whether it is to pair again with a computer the phone has. */
  isAgain?: boolean;
  /** A pairing is under way, from the scan until it ends, or no longer is. */
  onUnderWay?: (underWay: boolean) => void;
  /** The phone is paired with one more now. */
  onPaired?: () => void;
  /** The person has read that the computer was added. */
  onDone?: () => void;
}) {
  const [step, setStep] = useState<Step>({ at: "unpaired", said });
  // Those it had as this opened: the one added joins `beside` once it is paired.
  const [had] = useState(beside);
  const gone = useRef(false);
  const stands = useStands(native);
  // One that is locked, or can't be used now, comes back by itself, and the phone pairs once it has.
  const onlyReads =
    stands !== undefined && !["ready", "locked", "unavailable"].includes(stands.stands);
  const underWay = step.at === "pairing" || step.at === "number";
  useEffect(() => onUnderWay?.(underWay), [underWay, onUnderWay]);

  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);

  /** Shows what a step came to, and asks for the next where there is one. */
  const took = async (said: PairingSaid, afterNumber: boolean) => {
    if (gone.current) return;
    switch (said.says) {
      case "number":
        setStep({ at: "number", number: said.number });
        await took(await native.pairWait(), true);
        return;
      case "paired":
        setStep({ at: "paired", home: said.home });
        onPaired?.();
        return;
      case "waiting":
        // Another wait is under way, and it says how the pairing ends.
        return;
      case "ended":
        setStep({ at: "unpaired", said: endedSaid(said.why, said.said, afterNumber) });
        return;
      case "cancelled":
        setStep({ at: "unpaired" });
    }
  };

  const scan = () => {
    setStep({ at: "pairing" });
    native
      .pair()
      .then((said) => took(said, false))
      .catch((why: unknown) =>
        setStep({ at: "unpaired", said: why instanceof Error ? why.message : String(why) }),
      );
  };

  const cancel = () => {
    // The step under way is answered as cancelled, and the page goes back with it.
    void native.cancel();
  };

  switch (step.at) {
    case "unpaired":
      if (had !== undefined)
        return (
          <>
            <p className="ui-text-body">
              {isAgain
                ? "Pair this phone with your computer again. The new pairing takes the old one's place, here and there."
                : "Pair one more computer. It is paired on its own, and the ones you have stay as they are."}
            </p>
            <ol className="phone-steps ui-text-body">
              <li>{`On ${isAgain ? "your" : "that"} computer, open Settings, then Phones.`}</li>
              <li>Choose Pair a phone.</li>
              <li>Scan the code it shows.</li>
            </ol>
            <p className="ui-text-meta">
              {`Your phone and ${isAgain ? "your" : "that"} computer must be on the same network.`}
            </p>
            {onlyReads && <p className="phone-line ui-text-body">{ONLY_READS}</p>}
            <p role="status" className="phone-line ui-text-secondary">
              {step.said}
            </p>
            <Button variant="primary" size="touch" onPress={scan}>
              Scan the code
            </Button>
          </>
        );
      return (
        <EmptyState
          headline="No computer is paired with this phone"
          body={
            onlyReads ? `${step.said ?? HOW_TO_PAIR} ${ONLY_READS}` : (step.said ?? HOW_TO_PAIR)
          }
          // What a removal came to is said aloud over the screens (`Announced`), and once.
          role={step.said === undefined || step.said === said ? undefined : "status"}
          action={
            <Button variant="primary" size="touch" onPress={scan}>
              Scan pairing code
            </Button>
          }
        />
      );
    case "pairing":
      return (
        <EmptyState
          headline="Pairing with your computer…"
          body={
            onlyReads
              ? ONLY_READS
              : stands === undefined
                ? "Use Face ID or Touch ID when this phone asks."
                : `Use ${unlockName(stands)} when this phone asks.`
          }
          role="status"
          action={
            <Button size="touch" {...WAY_OUT} onPress={cancel}>
              Cancel
            </Button>
          }
        />
      );
    case "number":
      return (
        <section className="phone-pairing" aria-labelledby="phone-number-says">
          <h2 id="phone-number-says">Type this number on your computer</h2>
          <p className="phone-number" aria-label={step.number.split("").join(" ")}>
            {step.number}
          </p>
          <p className="phone-facts">Your computer pairs this phone once the number matches.</p>
          <Button size="touch" {...WAY_OUT} onPress={cancel}>
            Cancel
          </Button>
        </section>
      );
    case "paired":
      // First start goes on to the inbox at once; a computer added is said, then Settings.
      if (had === undefined) return null;
      return (
        <EmptyState
          role="status"
          headline={`This phone is paired with the computer at ${step.home.address}`}
          body={addedSaid(step.home, had)}
          action={
            <Button size="touch" variant="primary" onPress={onDone}>
              Continue
            </Button>
          }
        />
      );
  }
}
