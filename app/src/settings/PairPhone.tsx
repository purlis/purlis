// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import { commands, type PhonePairingEnded, type PhonePairingShown } from "../bindings";
import { everyWhileShown } from "../whileShown";
import { Dialog } from "../ui/dialog/Dialog";
import { TextField } from "../ui/field/Field";
import { QrCode } from "../QrCode";

/** How often the pairing is read while its dialog is open: a phone scans in its own time. */
const READ_EVERY = 1_000;

/** How many digits the phone shows. */
const DIGITS = 6;

type Step =
  | { at: "asking" }
  /** The code is drawn until a phone has used it, and kept no longer: null then. */
  | { at: "code"; text: string | null; now: PhonePairingShown | null }
  | { at: "paired"; name: string }
  | { at: "ended"; why: string };

const ENDED: Record<PhonePairingEnded, string> = {
  paired: "The phone is paired.",
  code_expired: "No phone scanned the code in two minutes, so it no longer works.",
  not_confirmed: "The number was not typed in two minutes, so the phone was not paired.",
  wrong_number: "That was not the number on the phone, so the phone was not paired.",
  cancelled: "Pairing was cancelled, or another window started it again.",
  phone_left: "The phone disconnected before it was paired.",
  refused: "The phone did not prove the keys it brought, or is paired already.",
  other: "Pairing ended.",
};

/**
 * **Pair a phone** (#9760, ADR 0136 §4): a QR code the phone scans, then the six digits the phone
 * shows, typed here.
 *
 * - **The code works once, for two minutes.** It is drawn until a phone has used it and is gone
 *   from the window then. Closing the dialog ends it (`cancel_phone_pairing`).
 * - **The number is asked for, never shown here**, so a person cannot say yes to a phone they do
 *   not hold. A wrong one ends the pairing, and New code starts again.
 * - **The phone is paired only once its record is written**: the dialog says so then.
 */
export function PairPhone({ onClose }: { onClose: () => void }) {
  const [step, setStep] = useState<Step>({ at: "asking" });
  const [number, setNumber] = useState("");
  const [sending, setSending] = useState(false);
  /** Which try this is: New code asks again. */
  const [attempt, setAttempt] = useState(0);
  /** The name of the phone that waited last, for what is said once it is paired. */
  const name = useRef("");
  /** The try before this one, with its code ended: a new code is asked for only then, so ending the
   *  old one never ends the new one. */
  const before = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    let left = false;
    let stop: (() => void) | undefined;
    const refused = (err: unknown) => ({ status: "error" as const, error: String(err) });
    const end = (why: string) => {
      stop?.();
      if (!left) setStep({ at: "ended", why });
    };
    const made = before.current.then(() => commands.pairPhone().catch(refused));
    void made.then((code) => {
      if (code.status === "error") return end(code.error);
      const text = code.data;
      // The step alone holds the code from here, and only while it is drawn.
      code.data = "";
      if (left) return;
      setStep({ at: "code", text, now: null });
      stop = everyWhileShown(READ_EVERY, () => {
        void commands
          .phonesShown()
          .catch(refused)
          .then((said) => {
            if (left) return;
            if (said.status === "error") return end(said.error);
            const now = said.data.pairing;
            if (now === null) return end(ENDED.other);
            if (now.waiting !== null) name.current = now.waiting;
            if (now.ended === "paired") {
              stop?.();
              setStep({ at: "paired", name: name.current });
            } else if (now.ended !== null) end(ENDED[now.ended]);
            // A later answer never undoes the end this try came to.
            else
              setStep((was) =>
                was.at === "code" ? { at: "code", text: now.used ? null : was.text, now } : was,
              );
          });
      });
    });
    return () => {
      left = true;
      stop?.();
      // A window that is going away has nothing left to end.
      before.current = made.then(() => commands.cancelPhonePairing().catch(() => undefined));
    };
  }, [attempt]);

  const again = () => {
    setStep({ at: "asking" });
    setNumber("");
    setAttempt((n) => n + 1);
  };

  const confirm = () => {
    if (number.length !== DIGITS || sending) return;
    setSending(true);
    void commands
      .confirmPhone(number)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }))
      .then((said) => {
        setSending(false);
        setNumber("");
        setStep(
          said.status === "ok"
            ? { at: "paired", name: name.current }
            : { at: "ended", why: said.error },
        );
      });
  };

  const phone = step.at === "code" ? (step.now?.waiting ?? null) : null;
  const readsOnly = step.at === "code" && step.now?.reads_only === true;
  const used = step.at === "code" && step.text === null;
  return (
    <Dialog
      onClose={onClose}
      screen="pair_phone"
      title="Pair a phone"
      subtitle="The phone will read this machine's Inbox and answer its chats' questions"
      cancel={step.at === "paired" ? false : undefined}
      main={
        step.at === "ended"
          ? { children: "New code", onPress: again }
          : step.at === "paired"
            ? { children: "Done", onPress: onClose }
            : {
                children: "Pair phone",
                variant: "grants",
                // eslint-disable-next-line purlis/button-at-work -- `waiting` is the name of a phone that asks: what the press lacks
                isDisabled: phone === null || number.length !== DIGITS,
                "aria-disabled": sending || undefined,
                "aria-busy": sending,
                onPress: confirm,
              }
      }
    >
      {step.at === "asking" && (
        <p className="pending" role="status" aria-busy="true">
          Making a code…
        </p>
      )}

      {step.at === "code" && step.text !== null && (
        <>
          <p>Scan this code with the purlis app on your phone.</p>
          <QrCode text={step.text} label="Pairing code to scan with your phone" />
          <p className="ui-setting-help ui-text-secondary">
            The code works once and expires {expiresSaid(step.now?.seconds_left ?? null)}. Your
            phone must be on the network you chose.
          </p>
          {(step.now?.tried ?? 0) > 0 && (
            <p className="ui-setting-help ui-text-secondary" role="status">
              {triedSaid(step.now?.tried ?? 0)}
            </p>
          )}
        </>
      )}

      {used && phone === null && (
        <p className="pending" role="status" aria-busy="true">
          A phone scanned the code. If it asks for Face ID or Touch ID, use it to go on…
        </p>
      )}

      {phone !== null && (
        <>
          <p role="status">
            <bdi>{phone}</bdi> asks to be paired. Type the six digits it shows.
          </p>
          {readsOnly && <p>This phone can read here, and can't approve.</p>}
          <TextField
            label="Number on the phone"
            inputMode="numeric"
            autoComplete="off"
            columns={DIGITS}
            autoFocus
            value={number}
            isDisabled={sending}
            onChange={(to: string) => setNumber(to.replace(/\D/g, "").slice(0, DIGITS))}
          />
          <p className="ui-setting-help ui-text-secondary">
            If no phone of yours shows a number, cancel.
          </p>
        </>
      )}

      {step.at === "paired" && (
        <p role="status">
          {step.name === "" ? "The phone" : <bdi>{step.name}</bdi>} is paired with this machine.
        </p>
      )}

      {step.at === "ended" && (
        <p className="trouble said-in-full" role="alert">
          {step.why}
        </p>
      )}
    </Dialog>
  );
}

/** When the code stops working, to ten seconds: a line that changed each second would be read
 *  out each second. */
function expiresSaid(seconds: number | null): string {
  if (seconds === null || seconds > 110) return "in two minutes";
  const shown = Math.max(10, Math.ceil(seconds / 10) * 10);
  return shown > 60
    ? `in 1 minute ${shown - 60} seconds`
    : shown === 60
      ? "in 1 minute"
      : `in ${shown} seconds`;
}

const triedSaid = (tried: number): string =>
  tried === 1
    ? "1 connection did not know the code and was refused."
    : `${tried} connections did not know the code and were refused.`;
