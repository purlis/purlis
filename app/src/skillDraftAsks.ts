// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { dequal } from "dequal";
import { type Asking, type SkillDraft, type SkillLevel, type StudioLevel } from "./bindings";
import { READS, askRead } from "./reads";
import { levelFrom, levelsFor } from "./skillChanges";
import type { StudioScope } from "./skillStudio";
import { counted } from "./dispatches";
import { listen } from "./here";
import { ASKS_CHANGED } from "./permissionAsks";

/** No drafts: one value, so a read of none never draws anew. */
const NONE: readonly SkillDraft[] = [];

/**
 * **Draft skills** (SK-9, #2772; spec #2762 decisions 13, 38, 50 and 52): a chat's write to a
 * skill's files, which the core keeps on this machine for the person to try, accept or discard in
 * the Skill studio (`skill_drafts`). A draft is never an ask: the Inbox does not list it.
 *
 * The core says a draft came when the project's asks move (`asks-changed`), so the studio and a
 * chat's tab read the drafts again then, and after the person's own press. Nothing is asked while
 * `asked` is false: a chat's tab asks only while the studio's flag is on.
 */
export function useSkillDrafts(
  plane: string,
  changed: number,
  asked = true,
): readonly SkillDraft[] {
  return useSkillDraftsRead(plane, changed, asked) ?? NONE;
}

/** {@link useSkillDrafts}, with `undefined` until the drafts were first read: the studio's Drafts
 *  page holds its layout until then, rather than saying there are none (S11). */
export function useSkillDraftsRead(
  plane: string,
  changed: number,
  asked = true,
): readonly SkillDraft[] | undefined {
  const [drafts, setDrafts] = useState<readonly SkillDraft[]>();
  // Read from the event itself: counted in state, every ask that came drew who reads the
  // drafts, `PlaneView` among them, with nothing about a draft moved (#11108).
  const read = useRef<() => void>(undefined);
  /** What was last set. Compared before it is set: a set to the same still runs who reads it. */
  const last = useRef<readonly SkillDraft[]>(undefined);
  useEffect(() => {
    const listening = listen<Asking>(ASKS_CHANGED, (event) => {
      if (event.payload.plane === plane) read.current?.();
    }).catch(() => undefined);
    return () => void listening.then((stop) => stop?.()).catch(() => undefined);
  }, [plane]);
  useEffect(() => {
    if (!asked) return;
    /** The number of the newest read, whose answer alone is taken. */
    let newest = 0;
    const take = (which: number, now: readonly SkillDraft[]) => {
      if (which !== newest || dequal(last.current, now)) return;
      last.current = now;
      setDrafts(now);
    };
    read.current = () => {
      const which = ++newest;
      void askRead(READS.skillDrafts(plane))
        // A read that failed lists none, as before: the drafts are read again when the asks move.
        .then((answer) =>
          take(which, answer.status === "ok" && Array.isArray(answer.data) ? answer.data : NONE),
        )
        .catch(() => take(which, NONE));
    };
    read.current();
    return () => {
      newest += 1;
      read.current = undefined;
    };
  }, [plane, changed, asked]);
  return drafts;
}

/**
 * **"Ask a chat to draft a skill"** and **Try it**: the project's window opens the chat, with the
 * core's prompt typed into it and never sent (`skill_draft_chat`, `skill_draft_try`), and puts
 * its tab on the strip, in front. The studio sends it; `PlaneView` hears it.
 */
export const SKILL_CHAT = "purlis-skill-chat";

/** What the studio asked of a project's window. */
export type SkillChatAsk =
  /** `what` the skill should do, as New skill… asked it (#3684): `""` where it was not. */
  | { plane: string; kind: "draft"; level: SkillLevel; what: string }
  /** `profile` null: the project's default. */
  | { plane: string; kind: "try"; id: string; profile: string | null }
  /** "Ask the chat to redo it" (S9): typed into `chat`, the chat that drafted it, where it is
   *  open; else (`chat` null, or no tab holds it) a chat opened afresh. */
  | {
      plane: string;
      kind: "redo";
      id: string;
      name: string;
      /** The draft's level: what the chat it opens is linked to (#5185). */
      level: SkillLevel;
      chat: number | null;
    }
  /** "Ask a chat to write them" (#3925): the trigger tests of the skill `name` at `level`. */
  | { plane: string; kind: "triggers"; level: SkillLevel; name: string }
  /** "Ask a chat to write outcome evals" (#2780): the outcome evals of the skill `name`. */
  | { plane: string; kind: "evals"; level: SkillLevel; name: string }
  /** "Ask a chat to write checks" (ruling of 2026-11-02): both kinds of the skill `name`'s
   *  checks, its trigger tests and its outcome evals, back as its one draft. */
  | { plane: string; kind: "checks"; level: SkillLevel; name: string }
  /** "Improve from runs" (#2780): an edit of the skill `name`, drafted from its runs and grades. */
  | { plane: string; kind: "improve"; level: SkillLevel; name: string };

/** Asks the window of the project `ask.plane` to open a draft, a Try it or a trigger tests chat. */
export function askSkillChat(ask: SkillChatAsk): void {
  window.dispatchEvent(new CustomEvent<SkillChatAsk>(SKILL_CHAT, { detail: ask }));
}

/**
 * **Ask a chat to draft a skill** (decision 13), from where the person came: the studio's Drafts
 * page. New skill…'s Ask a chat to draft it (#3684) asks what the skill should do and where it
 * lands first. The draft lands at the level the scope's chats would get (decision 37), among the
 * project's `levels`.
 */
export function askDraft(plane: string, scope: StudioScope, levels: readonly StudioLevel[]): void {
  askSkillChat({ plane, kind: "draft", level: draftLevel(scope, levels), what: "" });
}

/** The level {@link askDraft}'s draft lands at, and so where its chat starts (#5184). */
export function draftLevel(scope: StudioScope, levels: readonly StudioLevel[]): SkillLevel {
  return levelFrom(scope, levelsFor(levels, scope));
}

/** What a chat's tab says of the drafts it wrote (decision 38): only that they are ready. */
export function draftReadySays(names: readonly string[], offScreen: boolean): string {
  const chat = offScreen ? "That chat" : "This chat";
  return `${chat} drafted ${counted(names.length, "skill", "skills")}: ${names.join(", ")}. Try, accept or discard each in the Skill studio.`;
}

/**
 * **Which drafts each chat's "Draft ready" was put away for** (#5363), by project and chat: the
 * names it said, one a line. Kept for the window, not the pane, so a Dismiss in another window
 * of the project puts it away here too, and a chat that drafts again says so again.
 */
let draftsPutAway: Readonly<Record<string, string>> = {};
const putAwayListeners = new Set<() => void>();
const putAwayKey = (plane: string, session: number) => `${plane}\0${session}`;
function onPutAway(listener: () => void) {
  putAwayListeners.add(listener);
  return () => void putAwayListeners.delete(listener);
}

/** Chat `session`'s "Draft ready", saying `drafts`, is put away. */
export function putAwayDraftsReady(plane: string, session: number, drafts: string): void {
  const at = putAwayKey(plane, session);
  if (draftsPutAway[at] === drafts) return;
  draftsPutAway = { ...draftsPutAway, [at]: drafts };
  for (const one of putAwayListeners) one();
}

/** The drafts chat `session`'s "Draft ready" was last put away for, if it was. */
export function useDraftsReadyPutAway(plane: string, session: number): string | undefined {
  return useSyncExternalStore(onPutAway, () => draftsPutAway[putAwayKey(plane, session)]);
}

/** Forgets every put-away, as a new launch would. For tests. */
export function forgetDraftsPutAway(): void {
  draftsPutAway = {};
  for (const one of putAwayListeners) one();
}
