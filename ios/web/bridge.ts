// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What the page asks the app's native half** (#9910): one message handler that replies, and
 * a closed list of questions (`App/Bridge.swift`). Outside the app there is none, and every
 * question is refused.
 */

import type { UsageDataDeleted, UsageDataStanding } from "../../app/src/bindings";
import type {
  Acted,
  ChatCursor,
  Doing,
  FollowSaid,
  KeyGiven,
  PageOf,
  Proof,
  Read,
  ScreenSaid,
  Unlocked,
} from "../../app/src/phone/home";
import type { UsageDataWays } from "../../app/src/phone/usageData";

/** What the native half answers `hello` with. */
export interface Hello {
  /** The client protocol's version, as `major.minor`, answered by Rust. */
  protocol: string;
  /** The app's own version. */
  version?: string;
  /** The theme its Settings names, as it was kept (`app/src/phone/look.ts`). */
  look?: string;
}

interface Handler {
  postMessage(message: unknown): Promise<unknown>;
}

function handler(): Handler | undefined {
  const kit = (
    globalThis as {
      webkit?: { messageHandlers?: Record<string, Handler | undefined> };
    }
  ).webkit;
  return kit?.messageHandlers?.purlis;
}

async function ask(message: Record<string, unknown>): Promise<unknown> {
  const native = handler();
  if (native === undefined) throw new Error("the page is not in the app");
  return native.postMessage(message);
}

/** What the app is: its version, the client protocol its Rust speaks, and the theme it keeps. */
export const hello = async (): Promise<Hello> => (await ask({ ask: "hello" })) as Hello;

/** Keeps the theme Settings names, through a close of the app. */
export const keepLook = async (look: string): Promise<void> => {
  await ask({ ask: "set_look", look });
};

/** A computer this phone is paired with, as the native half shows it: never a key. */
export interface PairedHome {
  /** The computer's device id. */
  home: string;
  /** Its name, once a link to it has said one. */
  name?: string;
  address: string;
  port: number;
  /** When it was paired, in seconds since 1970. */
  pairedAt?: number;
}

/** Why a pairing ended with no phone paired: a word the page has words for (`pairingWords.ts`). */
export type PairingEnded =
  | "code_used"
  | "code_expired"
  | "no_code"
  | "not_accepted"
  | "refused"
  | "not_understood"
  | "went_away"
  | "unreachable"
  | "camera_refused"
  | "no_camera"
  | "no_passcode"
  | "unlock_cancelled"
  /** Face ID or Touch ID is locked. */
  | "unlock_locked"
  /** The phone has it, and none is set up. */
  | "unlock_not_set_up"
  /** The person turned it off for purlis. */
  | "unlock_off"
  /** The phone has neither. */
  | "unlock_none_here"
  /** Face ID or Touch ID can't be used now, for no reason above. */
  | "unlock_unavailable"
  /** The phone has neither set up, and the computer's purlis is too old to pair it so. */
  | "home_needs_update"
  | "keys_failed"
  /** The phone has a pairing with this computer under another key, and keeps it. */
  | "other_key"
  | "not_a_code"
  | "not_private";

/** What a step of pairing came to. */
export type PairingSaid =
  | { says: "number"; number: string }
  | { says: "paired"; home: PairedHome }
  | { says: "ended"; why: PairingEnded; said?: string }
  | { says: "cancelled" }
  /** Another wait is under way: this one changes nothing. */
  | { says: "waiting" };

/** What removing a pairing did on the computer: removed this phone; could not reach it, or heard
 *  nothing back in time; was reached and did not say it removed the phone (in both, it keeps the
 *  phone until the person removes it there); or nothing, as the phone wasn't unlocked and the
 *  pairing stays. `failed`: the phone could not delete all it keeps of the pairing, which stays
 *  listed. */
export type Removed = "removed" | "not_reached" | "unconfirmed" | "declined" | "failed";

/** Whether the phone can approve once it is paired: which unlock it has, and how it stands. */
export interface UnlockStands {
  unlock: "face" | "touch";
  stands: "ready" | "locked" | "not_set_up" | "off_for_purlis" | "none_here" | "unavailable";
}

/** **What the page may ask of pairing** (#9911). Every key stays in the native half. */
export interface Pairing {
  /** The computers this phone is paired with, in the order they were paired. */
  paired(): Promise<PairedHome[]>;
  /** Scans the computer's code and pairs as far as the number to show. */
  pair(): Promise<PairingSaid>;
  /** Waits for the person to type the number on the computer. */
  pairWait(): Promise<PairingSaid>;
  /** Ends the pairing under way. */
  cancel(): Promise<void>;
  /** Removes this phone from the computer `home`, signed after the phone's unlock, and forgets
   *  it on this phone: its keys and what was kept of it. */
  unpair(home: string): Promise<Removed>;
  /** How the phone's Face ID or Touch ID stands, asked before a code is scanned. */
  stands(): Promise<UnlockStands>;
}

/** The native half's pairing. */
export const pairing: Pairing = {
  paired: async () => ((await ask({ ask: "paired" })) as { homes: PairedHome[] }).homes,
  pair: async () => (await ask({ ask: "pair" })) as PairingSaid,
  pairWait: async () => (await ask({ ask: "pair_wait" })) as PairingSaid,
  cancel: async () => {
    await ask({ ask: "pair_cancel" });
  },
  unpair: async (home) => ((await ask({ ask: "unpair", home })) as { computer: Removed }).computer,
  stands: async () => (await ask({ ask: "unlock_stands" })) as UnlockStands,
};

/** Why the link will not come back by itself: the computer removed this phone, its keys are not
 *  the ones this phone pinned, it speaks no version this app does, or this phone no longer keeps
 *  its own key for the computer. */
export type LinkEnded = "no_longer_paired" | "not_this_computer" | "outdated" | "no_keys";

/** **What the native half says of the live link** (#9912), each time it moves. */
export interface LinkSaid {
  /** Goes up with each move: a follow asks for one past it. */
  version: number;
  /** Whether the computer is reached now. */
  reached: boolean;
  /** The computer the link is to, by its device id: none while a pairing is only tried. */
  home?: string;
  /** When it was last heard, in seconds since 1970 by this phone's clock. */
  heard?: number;
  ended?: LinkEnded;
  /** What the computer last showed, as the client protocol's snapshot in JSON. */
  snapshot?: string;
  /** The answers this phone keeps for a day (#9765), as a JSON list. */
  answers?: string;
  /** What this phone approves with there, or why it is reading only, in JSON. */
  approval?: string;
  /** Goes up each time the conversations the page keeps are let go of, but the one it follows. */
  forgotten?: number;
}

/** What a read of a chat is of: the client protocol's words. */
export type ReadWhat = "report" | "changes" | "conversation" | "history";

/** **What the page may ask of the live link** (#9912). The page names what it acts on; the native
 *  half makes the act from what the computer showed, and asks for the phone's unlock in the
 *  computer's own words. */
export interface Link {
  /** What the link says once it has moved past `after`. */
  follow(after: number): Promise<LinkSaid>;
  /** The phone's unlock for `doing`: its proof is the act, made and signed. */
  unlock(doing: Doing): Promise<Unlocked>;
  /** Sends `doing`, or the act its `proof` names, and answers what came of it. */
  act(doing: Doing, proof?: Proof): Promise<Acted>;
  /** Reads a chat's report or changes (#10076), or a page of its conversation (#10104) or of its
   *  screen's history (#9918), none for the newest, in the run the computer showed. Rejects where
   *  the computer did not answer. */
  read<T>(chat: string, what: ReadWhat, page?: PageOf): Promise<Read<T>>;
  /** Watches a chat's terminal screen (#9918) until what it answers is called: `told` is handed
   *  each whole screen in place of the one before, and hears at the end why there are no more. */
  watch(chat: string, told: (said: ScreenSaid) => void): () => void;
  /** Follows a chat's conversation (#10351), from `since` where the page holds some of it, over
   *  every link the phone makes, until what it answers is called: `told` is handed each batch, in
   *  order, and hears at the end why there are no more. */
  converse(
    chat: string,
    since: ChatCursor | undefined,
    told: (said: FollowSaid) => void,
  ): () => void;
  /** Makes a new key for approvals and gives it to the computer, after the phone's unlock. */
  changeKey(): Promise<KeyGiven>;
  /** Opens purlis's page in the phone's Settings. */
  openSettings(): Promise<void>;
}

/** The native half's live link. */
export const link: Link = {
  changeKey: async () => (await ask({ ask: "approval_step" })) as KeyGiven,
  openSettings: async () => {
    await ask({ ask: "open_settings" });
  },
  follow: async (after) => (await ask({ ask: "home_follow", after })) as LinkSaid,
  unlock: async (doing) => (await ask({ ask: "home_unlock", doing })) as Unlocked,
  act: async (doing, proof) =>
    (await ask(
      proof === undefined ? { ask: "home_act", doing } : { ask: "home_act", doing, proof },
    )) as Acted,
  read: async <T>(chat: string, what: ReadWhat, page?: PageOf) =>
    (await ask(
      page === undefined
        ? { ask: "home_read", chat, what }
        : { ask: "home_read", chat, what, page },
    )) as Read<T>,
  watch: (chat, told) => {
    let left = false;
    let watch: number | undefined;
    const unwatch = () => {
      if (watch !== undefined) ask({ ask: "screen_unwatch", watch }).catch(() => undefined);
    };
    const follow = async () => {
      const begun = (await ask({ ask: "screen_watch", chat })) as {
        watch: number;
      };
      watch = begun.watch;
      // Left while it was asked for: the watch it made is let go of.
      if (left) return unwatch();
      for (let after = 0; ;) {
        const now = (await ask({ ask: "screen_follow", watch, after })) as {
          version: number;
          screen: ScreenSaid;
        };
        if (left) return;
        told(now.screen);
        if (now.screen.is === "ended" || now.screen.is === "gone") return;
        after = now.version;
      }
    };
    follow().catch(() => {
      if (!left) told({ is: "ended" });
    });
    return () => {
      left = true;
      unwatch();
    };
  },
  converse: (chat, since, told) => {
    let left = false;
    let follow: number | undefined;
    const unfollow = () => {
      if (follow !== undefined) ask({ ask: "chat_unfollow", follow }).catch(() => undefined);
    };
    const go = async () => {
      const begun = (await ask(
        since === undefined
          ? { ask: "chat_follow", chat }
          : { ask: "chat_follow", chat, since: JSON.stringify(since) },
      )) as { follow: number };
      follow = begun.follow;
      // Left while it was asked for: the follow it made is let go of.
      if (left) return unfollow();
      for (let after = 0; ;) {
        const now = (await ask({ ask: "chat_next", follow, after })) as {
          version: number;
          said: FollowSaid[];
        };
        for (const one of now.said) {
          if (left) return;
          told(one);
          if (one.is === "ended" || one.is === "gone" || one.is === "refused") return;
        }
        after = now.version;
      }
    };
    go().catch(() => {
      if (!left) told({ is: "ended" });
    });
    return () => {
      left = true;
      unfollow();
    };
  },
};

/** **What the page may ask of this phone's own Usage data** (#10713), and what it tells it: that the
 *  person opened what a chat changed, and that they got stuck on a screen. Each is counted under a
 *  standing yes alone, and nothing waits on it. */
export interface UsageData extends UsageDataWays {
  lookedAtChanges(what: string): void;
  gotStuck(screen: string, stuck: string): void;
}

const tell = (message: Record<string, unknown>) => void ask(message).catch(() => undefined);

/** The native half's. Rust says what is held and what a no deleted in JSON. */
export const usageData: UsageData = {
  standing: async () =>
    JSON.parse((await ask({ ask: "usage_data" })) as string) as UsageDataStanding,
  answer: async (yes) =>
    JSON.parse((await ask({ ask: "usage_data_answer", yes })) as string) as UsageDataDeleted,
  lookedAtChanges: (what) => tell({ ask: "usage_data_looked_at_changes", what }),
  gotStuck: (screen, stuck) => tell({ ask: "usage_data_stuck", screen, stuck }),
};
