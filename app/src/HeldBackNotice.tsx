// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { commands, type HeldBack } from "./bindings";
import { Notice } from "./Notice";
import { onHeldBackMoved } from "./settings/heldBackMoved";
import { heldBackSaid } from "./settings/heldBackWords";
import { everyWhileShown } from "./whileShown";

/** How often it is looked at again. */
export const LOOKED_AT_EVERY_MS = 60_000;

/**
 * **That paired phones are shown less until the person says otherwise, and why** (#10619): one Notice,
 * which opens the list of phones, where the press is. Only where a phone is paired. It goes as the
 * person presses. Which chats are open is no part of its cause, so one more makes it no new Notice.
 */
export function HeldBackNotice({ onOpenPhones }: { onOpenPhones: () => void }) {
  const [held, setHeld] = useState<HeldBack>();
  useEffect(() => {
    let gone = false;
    /** The newest look: what an older one finds is dropped. */
    let newest = 0;
    const look = async () => {
      const mine = ++newest;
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
      if (!gone && mine === newest) setHeld(now);
    };
    void look();
    const stop = everyWhileShown(LOOKED_AT_EVERY_MS, () => void look());
    const unhear = onHeldBackMoved(() => void look());
    return () => {
      gone = true;
      unhear();
      stop();
    };
  }, []);
  if (held === undefined) return null;
  return (
    <Notice
      cause={`phones-held-back:${held.cause}`}
      tone="attention"
      label="Phones are shown less"
      link={{ label: "Open paired phones", onPress: onOpenPhones }}
    >
      {heldBackSaid(held)}
    </Notice>
  );
}
