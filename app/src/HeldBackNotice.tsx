// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type HeldBack } from "./bindings";
import { Notice } from "./Notice";
import { heldBackSaid } from "./settings/heldBackWords";
import { everyWhileShown } from "./whileShown";

/** How often it is looked at again. */
export const LOOKED_AT_EVERY_MS = 60_000;

/**
 * **That paired phones are shown less until the person says otherwise, and why** (#10619): one Notice,
 * which opens the list of phones, where the press is. Only where a phone is paired. It goes once the
 * person has pressed.
 */
export function HeldBackNotice({ onOpenPhones }: { onOpenPhones: () => void }) {
  const [held, setHeld] = useState<HeldBack>();
  useEffect(() => {
    let gone = false;
    const look = async () => {
      let now: HeldBack | undefined;
      try {
        const said = await commands.phonesHeldBack();
        if (said.status === "ok" && said.data) {
          const phones = await commands.phonesShown();
          if (phones.status === "ok" && phones.data?.phones.length > 0) now = said.data;
        }
      } catch {
        // What cannot be read shows nothing.
      }
      if (!gone) setHeld(now);
    };
    void look();
    const stop = everyWhileShown(LOOKED_AT_EVERY_MS, () => void look());
    return () => {
      gone = true;
      stop();
    };
  }, []);
  if (held === undefined) return null;
  return (
    <Notice
      cause={`phones-held-back:${held.read}`}
      tone="attention"
      label="Phones are shown less"
      link={{ label: "Open paired phones", onPress: onOpenPhones }}
    >
      {heldBackSaid(held)}
    </Notice>
  );
}
