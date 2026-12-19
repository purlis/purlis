// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Pairing this phone with a computer, as the page shows it** (#9911, ADR 0136 §4): scan the
 * computer's code, show the six digits once the computer waits for them, and say whether the
 * phone is paired. The camera, the keys, the unlock and the connection are the native half's: the
 * page asks it (`bridge.ts`) and shows what each step came to.
 */
import { useEffect, useRef, useState } from "react";
import { Button } from "../../app/src/ui/button/Button";
import { AlertDialog } from "../../app/src/ui/dialog/Dialog";
import { EmptyState } from "../../app/src/ui/empty-state/EmptyState";
import type { PairedHome, Pairing, PairingSaid, Removed } from "./bridge";
import { endedSaid } from "./pairingWords";

type Step =
  | { at: "reading" }
  | { at: "unpaired"; said?: string }
  | { at: "pairing" }
  | { at: "number"; number: string }
  | { at: "paired"; home: PairedHome; said?: string };

const HOW_TO_PAIR =
  "On your computer, open Settings, Phones and choose Pair a phone. Then scan the code it shows.";

/** What removing the pairing did, as the person is told it. */
const REMOVED: Record<Exclude<Removed, "declined">, string> = {
  removed: "This phone is no longer paired, and your computer removed it too.",
  not_reached:
    "This phone forgot its pairing, but couldn't reach your computer. Remove the phone there too, under Settings, Phones, Paired phones.",
  unconfirmed:
    "This phone forgot its pairing, but your computer didn't confirm it removed the phone. Remove the phone there too, under Settings, Phones, Paired phones.",
};

export function PairWithComputer({
  native,
  onPaired,
  onUnpaired,
}: {
  native: Pairing;
  /** The phone is paired now. */
  onPaired?: (home: PairedHome) => void;
  /** The phone is paired with nothing now. */
  onUnpaired?: () => void;
}) {
  const [step, setStep] = useState<Step>({ at: "reading" });
  const [asking, setAsking] = useState(false);
  // A removal under way: Remove pairing is busy, so a second press removes nothing twice.
  const [removing, setRemoving] = useState(false);
  const gone = useRef(false);

  useEffect(() => {
    gone.current = false;
    native.paired().then(
      (homes) => {
        if (gone.current) return;
        const home = homes[0];
        setStep(home === undefined ? { at: "unpaired" } : { at: "paired", home });
      },
      // Outside the app nothing answers: there is nothing to pair from.
      () => !gone.current && setStep({ at: "unpaired" }),
    );
    return () => {
      gone.current = true;
    };
  }, [native]);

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
        onPaired?.(said.home);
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

  const remove = (home: PairedHome) => {
    setAsking(false);
    if (removing) return;
    setRemoving(true);
    native
      .unpair(home.home)
      .finally(() => setRemoving(false))
      .then(
        (removed) => {
          if (removed === "declined")
            return setStep({
              at: "paired",
              home,
              said: "Your phone wasn't unlocked, so the pairing stays.",
            });
          setStep({ at: "unpaired", said: REMOVED[removed] });
          onUnpaired?.();
        },
        () => setStep({ at: "paired", home }),
      );
  };

  switch (step.at) {
    case "reading":
      return null;
    case "unpaired":
      return (
        <EmptyState
          headline="No computer is paired with this phone"
          body={step.said ?? HOW_TO_PAIR}
          role={step.said === undefined ? undefined : "status"}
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
          body="Unlock this phone when it asks."
          role="status"
          action={
            <Button size="touch" onPress={cancel}>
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
          <Button size="touch" onPress={cancel}>
            Cancel
          </Button>
        </section>
      );
    case "paired":
      return (
        <>
          <EmptyState
            headline="Paired with your computer"
            body={step.said ?? `This phone is paired with the computer at ${step.home.address}.`}
            role={step.said === undefined ? undefined : "status"}
            action={
              <Button
                size="touch"
                aria-disabled={removing || undefined}
                aria-busy={removing || undefined}
                onPress={() => setAsking(true)}
              >
                {removing ? "Removing…" : "Remove pairing…"}
              </Button>
            }
          />
          <AlertDialog
            isOpen={asking}
            onClose={() => setAsking(false)}
            title="Remove this pairing?"
            initialFocus="cancel"
            description={`Your computer removes this phone, after you unlock it, and this phone forgets its keys for the computer at ${step.home.address}. It pairs again only from a new code.`}
            main={{
              children: "Remove pairing",
              variant: "danger",
              onPress: () => remove(step.home),
            }}
          />
        </>
      );
  }
}
