// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { OwnerSaid, PushesUnread, VouchSaid } from "./MergeRecords";
import { Inert } from "./ui/secret-ask/SecretAsk";
import type { LookShown, MergeShown, RulesetShown } from "./bindings";

/** **The gap beside merge protection** (R-151, phase 1's wording): what purlis's hold can't stop. */
export const MERGE_GAP = "A script that merges with the chat's token gets past purlis.";

/**
 * **The ruleset state, as purlis read it** (R-147), bound to that read (R-150): what the repo's
 * lock says of the base (G6b). Where it can't be read, the lock's own words say why (#9480).
 */
const RULESET_SAID: Record<RulesetShown, (base: string, why: string | null) => string> = {
  protects: (base) => `A ruleset protects ${base}.`,
  none: (base) =>
    `The repo's lock does not cover ${base}. That's fine: the merge still waits for you.`,
  unknown: (base, why) =>
    why === null
      ? `purlis could not tell whether the repo's lock covers ${base}.`
      : `purlis could not tell whether the repo's lock covers ${base}: ${why.replace(/[.\s]+$/u, "")}.`,
};

/**
 * **Merge is offered while the lock is still to be read** (#11125): the press reads it itself, and
 * does nothing where the forge doesn't give it, so the row says so before it is pressed. Why it is
 * not read, a slow forge or one that failed, is the sentence before this one's to say.
 */
const lockLate = (queues: boolean) =>
  `${queues ? "Enqueue" : "Merge"} may not go through yet. purlis asks again by itself. You can also merge the request on the forge.`;

/**
 * **The repo's lock changed while the ask waited** (#9491): the base may be covered as before, so
 * the ruleset sentence reads the same, and this says why Merge is asked again and where to look.
 */
export const LOCK_CHANGED =
  "The repo's lock changed since this was first asked. See Settings › Project › Repo locks.";

/**
 * **A merge held only because this machine hasn't accepted the project's policy** (#9845, #7779):
 * the committed policy lets the chat's merges through, and what was accepted here doesn't, so the
 * row says why it was held and where the remedy is.
 */
export const HELD_UNACCEPTED =
  "Held only because this project's policy isn't accepted on this machine, and that policy lets merges through. Accept it in Settings › Project › Policy to stop holding them.";

/**
 * **A merge held only because the project's `[merge_lineage]` waits for its Accept** (R-241): the
 * rule that held it comes first on the row, as every rule does, and this says the project already
 * allows it and what is missing.
 */
export const HELD_KEY_UNACCEPTED =
  "The project's settings allow it, but the Accept for `[merge_lineage]` is still waiting in Settings.";

/** **What the person has seen of the head** (T1-41; R-122, R-123), as the core says it. A merge
 *  takes two presses whichever it is (Q268): this says what the second is asked over. The
 *  approving reviewer's login (Q277) comes after purlis's own words, as plain text. */
const LOOK_SAID: Record<LookShown, (facts: MergeShown) => string> = {
  viewed: () => "You viewed these changes in purlis at this head.",
  approved: ({ approved_by }) =>
    approved_by === null
      ? "Approved at this head by a reviewer who isn't its author, an app or a bot."
      : `Approved at this head by ${approved_by}.`,
  "not-viewed": ({ since_viewed: since }) =>
    since === null
      ? "You haven't viewed these changes in purlis."
      : `${since} ${since === 1 ? "commit" : "commits"} since you looked.`,
};

/** **A head the chat didn't push** (R-124), by the pushes purlis recorded for it. */
export const NOT_PUSHED_HERE = "This chat didn't push this head, by the pushes purlis recorded.";

/** How many check names one sentence gives before it only counts the rest. */
const NAMES_SAID = 5;

/** Checks by name, the first few of many. */
const namesOf = (names: readonly string[]) =>
  names.length <= NAMES_SAID
    ? names.join(", ")
    : `${names.slice(0, NAMES_SAID).join(", ")} and ${names.length - NAMES_SAID} more`;

/**
 * **The checks, the ones its base requires apart from the rest** (#10785): the word is of the
 * required ones, with those waited for and those that failed by name, and a failed check that
 * isn't required is named as that. One a status passed, where the rule names an app, is named too:
 * only GitHub can tell which app posted it, and it doesn't check where the sign-in can bypass the
 * rule. Where the forge names no required check, the word is of all.
 *
 * What brings the press back is said in the press's own word: a request that `queues` is enqueued.
 */
const checksSaid = (facts: MergeShown, queues: boolean) =>
  [
    `${facts.by_required ? "Required checks" : "Checks"} ${facts.checks} as of ${clock(facts.read_at)}.`,
    ...(facts.required_unread
      ? ["purlis cannot read which checks its base requires, and asks the forge again by itself."]
      : []),
    ...(facts.required_refused !== null
      ? [`purlis can't read which checks its base requires: ${facts.required_refused}.`]
      : []),
    ...(facts.failed.length > 0
      ? [
          `Failed: ${namesOf(facts.failed)}. Re-run ${facts.failed.length === 1 ? "it" : "them"} on the forge, or have the chat push a fix. You can ${queues ? "enqueue" : "merge"} once ${facts.failed.length === 1 ? "it passes" : "they pass"}.`,
        ]
      : []),
    ...(facts.unknown.length > 0
      ? [
          `purlis can't tell whether ${facts.unknown.length === 1 ? "this required check" : "these required checks"} passed: ${namesOf(facts.unknown)}. It asks the forge again by itself. You can also merge the request on the forge.`,
        ]
      : []),
    ...(facts.waiting.length > 0
      ? [`Waiting for required checks: ${namesOf(facts.waiting)}.`]
      : []),
    ...(facts.unconfirmed.length > 0
      ? [
          facts.app_unchecked
            ? `Only a commit status passed ${namesOf(facts.unconfirmed)}, not the check of the app its rule names. The sign-in purlis uses can bypass that rule, so GitHub wouldn't check which app posted it. Merge it on GitHub, or wait for the app's own check.`
            : `Passed, app not confirmed: ${namesOf(facts.unconfirmed)}. ${facts.lock_late ? "purlis has not read yet whether GitHub confirms which app posted a status." : "GitHub confirms which app posted a status when it merges."}`,
        ]
      : []),
    ...(facts.other_red.length > 0
      ? [`Failed, but not required: ${namesOf(facts.other_red)}.`]
      : []),
  ].join(" ");

/** A time of day, as a row says when the forge was read. */
const clock = (secs: number) =>
  new Date(secs * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

/**
 * **What a merge row shows of its request** (T1-40; R-120, R-147, R-151, Q248), on its row in
 * Asks and on its chat's pane alike: the branch it merges into and who opened it, the checks as
 * of the forge's read, the ruleset state purlis read with the gap beside it, and the title.
 *
 * Beside them, what the person has seen of the head (T1-41): viewed in purlis, approved on the
 * forge by someone else, or neither, with the commits since they looked; and a flag where the
 * chat didn't push the head, by the pushes purlis recorded.
 *
 * What purlis itself says of it (#10656) stands around them: the rule that held it comes first,
 * the chat that pushed the head is named in place of that flag where purlis's record names one,
 * and what the chats said of the head comes after it.
 *
 * Every fact is the forge's, read with the app's own login. **The title comes last, as text the
 * chat may have written** (Q248): it is drawn as plain text, never as markdown or a link, and
 * nothing purlis says follows it, so no title can read as purlis's words.
 */
export function MergeFacts({ facts, queues }: { facts: MergeShown; queues: boolean }) {
  return (
    <span className="merge-facts">
      {facts.reason !== null && (
        <>
          <Inert text={facts.reason} />{" "}
        </>
      )}
      {`Into ${facts.base}, opened by ${facts.author}. ${checksSaid(facts, queues)} `}
      <span className="merge-protection">{`${RULESET_SAID[facts.ruleset](facts.base, facts.ruleset_why)} ${facts.lock_late ? `${lockLate(queues)} ` : ""}${MERGE_GAP}`}</span>
      {facts.lock_changed && ` ${LOCK_CHANGED}`}
      {facts.changed !== null && ` Since you were asked, ${facts.changed}.`}
      {facts.unaccepted && ` ${HELD_UNACCEPTED}`}
      {facts.key_only && ` ${HELD_KEY_UNACCEPTED}`}
      {` ${LOOK_SAID[facts.look](facts)}`}
      {!facts.pushed_here && (
        <>
          {" "}
          {facts.owner !== null ? (
            <OwnerSaid owner={facts.owner} />
          ) : facts.pushes_unread !== null ? (
            <PushesUnread path={facts.pushes_unread} />
          ) : (
            NOT_PUSHED_HERE
          )}
        </>
      )}
      {facts.vouch !== null && (
        <>
          {" "}
          <VouchSaid vouch={facts.vouch} />
        </>
      )}
      {" Title, as the chat may have written it: "}
      <span className="merge-title">{facts.title}</span>
    </span>
  );
}
