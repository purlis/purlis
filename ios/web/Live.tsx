// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The paired phone's screens, drawn from its computer live** (#9912): the window's phone layout
 * (`app/src/phone`, #9763), fed what the native half's link says each time it moves.
 *
 * - **What the computer last sent stays on screen** while it cannot be reached, and the layout
 *   says so and offers only what allows nothing, which is kept and sent later (#9765).
 * - **A link that will not come back by itself says why** and what to do: the computer removed
 *   this phone, it no longer takes this phone's keys, or the two do not understand each other.
 * - **A chat's report and changes are read from the computer** (#10076), which says where one
 *   is opened there instead. **Its terminal screen is watched** (#9918) while it is open here, as
 *   masked text, and never typed into.
 * - **This phone's pairing is in Settings**, from the computer button at the top of each tab.
 */
import { useEffect, useMemo, useState } from "react";
import { Button } from "../../app/src/ui/button/Button";
import { EmptyState } from "../../app/src/ui/empty-state/EmptyState";
import type {
  Changes,
  Conversation,
  Home,
  KeptAnswer,
  Report,
  ScreenHistory,
  Snapshot,
} from "../../app/src/phone/home";
import { Phone } from "../../app/src/phone/Phone";
import type { Link, LinkEnded, LinkSaid } from "./bridge";

/** What a link that ended for good says: what happened, then what to do. */
const ENDED: Record<LinkEnded, { headline: string; body: string }> = {
  no_longer_paired: {
    headline: "This phone is no longer paired with your computer",
    body: "Your computer removed it. Remove this pairing here, then pair again from Settings, Phones on your computer.",
  },
  not_this_computer: {
    headline: "Your computer no longer takes this phone's pairing",
    body: "Its keys changed, so every phone pairs again. Remove this pairing here, then pair again from Settings, Phones on your computer.",
  },
  outdated: {
    headline: "Your computer's purlis and this app don't understand each other",
    body: "Update both, then open this app again.",
  },
  no_keys: {
    headline: "This phone no longer has its keys for your computer",
    body: "Remove this pairing here, then pair again from Settings, Phones on your computer.",
  },
};

/** **Follows `link`** for as long as the screen is drawn: what it says now. */
function useLink(link: Link): LinkSaid | undefined {
  const [said, setSaid] = useState<LinkSaid>();
  useEffect(() => {
    let gone = false;
    const follow = async (after: number) => {
      while (!gone) {
        const now = await link.follow(after);
        if (gone) return;
        setSaid(now);
        after = now.version;
      }
    };
    // Outside the app nothing answers, and nothing is drawn.
    follow(-1).catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [link]);
  return said;
}

export function Live({ link, onPairing }: { link: Link; onPairing: () => void }) {
  const said = useLink(link);
  const snapshot = useMemo<Snapshot | undefined>(() => {
    if (said?.snapshot === undefined) return undefined;
    try {
      return JSON.parse(said.snapshot) as Snapshot;
    } catch {
      return undefined;
    }
  }, [said?.snapshot]);
  const answers = useMemo<KeptAnswer[] | undefined>(() => {
    if (said?.answers === undefined) return undefined;
    try {
      return JSON.parse(said.answers) as KeptAnswer[];
    } catch {
      return undefined;
    }
  }, [said?.answers]);
  const home = useMemo<Home>(
    () => ({
      act: (doing, proof) => link.act(doing, proof),
      report: (chat) => link.read<Report>(chat, "report"),
      changes: (chat) => link.read<Changes>(chat, "changes"),
      conversation: (chat, page) => link.read<Conversation>(chat, "conversation", page),
      follow: (chat, since, told) => link.converse(chat, since, told),
      screen: (chat, told) => link.watch(chat, told),
      history: (chat, before) =>
        link.read<ScreenHistory>(chat, "history", before === undefined ? undefined : { before }),
    }),
    [link],
  );
  const pairingButton = (
    <Button size="touch" variant="ghost" onPress={onPairing}>
      This phone&apos;s pairing
    </Button>
  );

  if (said === undefined) return null;
  if (said.ended !== undefined || snapshot === undefined) {
    const ended = said.ended === undefined ? undefined : ENDED[said.ended];
    return (
      <main className="phone-shell">
        <div className="phone-shell-scroll">
          {ended === undefined ? (
            <EmptyState
              role="status"
              headline={said.reached ? "Reading your computer…" : "Reaching your computer…"}
              body="Check that this phone and your computer are on the same network, and that purlis is running there."
              action={pairingButton}
            />
          ) : (
            <EmptyState
              role="status"
              headline={ended.headline}
              body={ended.body}
              action={
                <Button size="touch" variant="primary" onPress={onPairing}>
                  This phone&apos;s pairing
                </Button>
              }
            />
          )}
        </div>
      </main>
    );
  }
  // Settings (#10101) holds the pairing until it has more: it opens from the computer button at
  // the top of both tabs (#10099).
  return (
    <div className="phone-live">
      <Phone
        shown={{
          snapshot,
          reached: said.reached,
          answers,
          forgotten: said.forgotten,
        }}
        home={home}
        unlock={link.unlock}
        settings={pairingButton}
      />
    </div>
  );
}
