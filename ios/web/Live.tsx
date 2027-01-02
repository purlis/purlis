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
 * - **Settings** (#10101) opens from the computer button at the top of each tab, and stands by
 *   itself where there are no tabs to open it from: while the computer has shown nothing yet, and
 *   while a pairing is removed.
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "../../app/src/ui/button/Button";
import { EmptyState } from "../../app/src/ui/empty-state/EmptyState";
import type {
  Approval,
  Changes,
  Conversation,
  Home,
  KeptAnswer,
  Report,
  ScreenHistory,
  Snapshot,
} from "../../app/src/phone/home";
import type { Look } from "../../app/src/phone/look";
import { PhonePage } from "../../app/src/phone/Page";
import { Phone } from "../../app/src/phone/Phone";
import {
  computersSaid,
  PhoneSettings,
  type PairedComputer,
  type Standing,
} from "../../app/src/phone/Settings";
import type { PhoneUsageData } from "../../app/src/phone/usageData";
import { UsageDataQuestion } from "../../app/src/phone/UsageDataQuestion";
import type { Hello, Link, LinkEnded, LinkSaid, PairedHome } from "./bridge";

/** What a link that ended for good says: what happened, then what to do. */
const ENDED: Record<LinkEnded, { headline: string; body: string }> = {
  no_longer_paired: {
    headline: "This phone is no longer paired with your computer",
    body: "Your computer removed it. Remove its pairing in Settings here, then pair again from Settings, Phones on your computer.",
  },
  not_this_computer: {
    headline: "Your computer no longer takes this phone's pairing",
    body: "Its keys changed, so every phone pairs again. Remove its pairing in Settings here, then pair again from Settings, Phones on your computer.",
  },
  outdated: {
    headline: "Your computer's purlis and this app don't understand each other",
    body: "Update both, then open this app again.",
  },
  no_keys: {
    headline: "This phone no longer has its keys for your computer",
    body: "Remove its pairing in Settings here, then pair again from Settings, Phones on your computer.",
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

/** How the paired computer `home` stands, from what the link says: it is to one computer. */
function standingOf(home: PairedHome, said: LinkSaid | undefined): Standing {
  if (said === undefined || said.home === undefined) return { is: "away" };
  if (said.home !== home.home) return { is: "not_shown" };
  if (said.ended !== undefined) return { is: "ended" };
  if (said.reached) return { is: "reached" };
  return {
    is: "away",
    heard: said.heard === undefined ? undefined : said.heard * 1000,
  };
}

export function Live({
  link,
  homes,
  inSettings,
  onSettings,
  removing,
  said: removed,
  onRemove,
  onAdd,
  onPairAgain,
  look,
  onLook,
  hello,
  usage,
  onUsageData,
  onLookedAtChanges,
}: {
  link: Link;
  /** The computers this phone is paired with, in the order they were paired. */
  homes: readonly PairedHome[];
  /** Whether Settings stands by itself, in place of the tabs. */
  inSettings: boolean;
  onSettings: (open: boolean) => void;
  /** The computer whose pairing is being removed. */
  removing?: string;
  /** What the last removal came to. */
  said?: string;
  /** Removes the pairing with `home`, which Settings calls `name`. */
  onRemove: (home: PairedHome, name: string) => void;
  onAdd: () => void;
  /** Goes to pair this phone with its computer again. */
  onPairAgain: () => void;
  look: Look;
  onLook: (look: Look) => void;
  hello?: Hello;
  /** This phone's own Usage data. */
  usage: PhoneUsageData;
  /** Opens its page, from Settings standing by itself. */
  onUsageData: () => void;
  onLookedAtChanges: (what: string) => void;
}) {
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
  const approval = useMemo<Approval | undefined>(() => {
    if (said?.approval === undefined) return undefined;
    try {
      return JSON.parse(said.approval) as Approval;
    } catch {
      return undefined;
    }
  }, [said?.approval]);
  const pairAgain = useRef(onPairAgain);
  useEffect(() => {
    pairAgain.current = onPairAgain;
  });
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
      approvals: {
        changeKey: () => link.changeKey(),
        openSettings: () => void link.openSettings().catch(() => undefined),
        pairAgain: () => pairAgain.current(),
      },
      lookedAtChanges: onLookedAtChanges,
    }),
    [link, onLookedAtChanges],
  );
  const computers = homes.map((home): PairedComputer => ({
    id: home.home,
    // The name it shows now, or the one kept with its pairing.
    name: (home.home === said?.home ? snapshot?.home_name : undefined) ?? home.name,
    address: home.address,
    standing: standingOf(home, said),
  }));
  const settings = (toUsageData: () => void) => (
    <PhoneSettings
      computers={computers}
      removing={removing}
      said={removed}
      onRemove={(id) => {
        const home = homes.find((one) => one.home === id);
        const name = computersSaid(computers).get(id);
        if (home !== undefined && name !== undefined) onRemove(home, name);
      }}
      onAdd={onAdd}
      look={look}
      onLook={onLook}
      version={hello?.version}
      protocol={hello?.protocol}
      approval={approval}
      ways={home.approvals}
      usage={usage}
      onUsageData={toUsageData}
    />
  );
  if (inSettings)
    return (
      <div className="phone-live">
        <main className="phone">
          <PhonePage
            title="Settings"
            back={{ to: "Inbox", go: () => onSettings(false) }}
            screen="settings"
          >
            {settings(onUsageData)}
          </PhonePage>
        </main>
      </div>
    );

  if (said === undefined) return null;
  if (said.ended !== undefined || snapshot === undefined) {
    const ended = said.ended === undefined ? undefined : ENDED[said.ended];
    return (
      <main className="phone-shell">
        <div className="phone-shell-scroll">
          {/* Asked with no computer in reach too: it has no part in the answer. */}
          {ended === undefined && <UsageDataQuestion usage={usage} />}
          {ended === undefined ? (
            <EmptyState
              role="status"
              headline={said.reached ? "Reading your computer…" : "Reaching your computer…"}
              body="Check that this phone and your computer are on the same network, and that purlis is running there."
              action={
                <Button size="touch" variant="ghost" onPress={() => onSettings(true)}>
                  Settings
                </Button>
              }
            />
          ) : (
            <EmptyState
              role="status"
              headline={ended.headline}
              body={ended.body}
              action={
                <Button size="touch" variant="primary" onPress={() => onSettings(true)}>
                  Settings
                </Button>
              }
            />
          )}
        </div>
      </main>
    );
  }
  return (
    <div className="phone-live">
      <Phone
        shown={{
          snapshot,
          reached: said.reached,
          answers,
          forgotten: said.forgotten,
          approval,
        }}
        home={home}
        unlock={link.unlock}
        settings={settings}
        usage={usage}
      />
    </div>
  );
}
