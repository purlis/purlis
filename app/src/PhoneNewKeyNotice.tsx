// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, PHONES_CHANGED, type PhoneShown } from "./bindings";
import { listen } from "./here";
import { Notice } from "./Notice";
import { newKeySaid } from "./settings/phoneKeyWords";
import { everyWhileShown } from "./whileShown";

/** How often the phones are read again after a read that failed, until one is answered. */
const TRY_AGAIN_EVERY = 10_000;

/**
 * **A paired phone's new key waits for a press** (ADR 0136 as amended 2026-12-26, §4): one Notice
 * for each phone, which opens the list of phones, where the press is. The session host keeps the
 * key, so a window opened later still says it, and the Notice goes once the person has pressed or
 * the key's wait is over. A read that fails, as while the host starts, is tried again.
 */
export function PhoneNewKeyNotice({ onOpenPhones }: { onOpenPhones: () => void }) {
  const [phones, setPhones] = useState<readonly PhoneShown[]>([]);

  useEffect(() => {
    let gone = false;
    let stopTrying: (() => void) | undefined;
    const tryAgain = () => {
      if (!gone) stopTrying ??= everyWhileShown(TRY_AGAIN_EVERY, read);
    };
    const read = () =>
      void commands
        .phonesShown()
        .then((answer) => {
          if (gone) return;
          if (answer.status === "error") return tryAgain();
          stopTrying?.();
          stopTrying = undefined;
          // A core that answers nothing has no Notice to draw.
          setPhones(answer.data?.phones ?? []);
        })
        .catch(tryAgain);
    read();
    const listening = listen(PHONES_CHANGED, () => {
      if (!gone) read();
    }).catch(() => undefined);
    return () => {
      gone = true;
      stopTrying?.();
      void listening.then((stop) => stop?.()).catch(() => undefined);
    };
  }, []);

  return (
    <>
      {phones.map(
        (phone) =>
          // A session host from before approval keys says nothing of one.
          phone.waiting_key != null && (
            <Notice
              key={phone.device}
              cause={`phone-new-key:${phone.device}`}
              tone="attention"
              label={`New key from ${phone.name}`}
              link={{ label: "Open paired phones", onPress: onOpenPhones }}
            >
              {newKeySaid(phone.name, phone.waiting_key, new Date())}
            </Notice>
          ),
      )}
    </>
  );
}
