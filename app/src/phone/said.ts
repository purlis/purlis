// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **The phone layout's words** for what the home reports: names, ages, marks and outcomes. */
import { agoSaid } from "../inboxRules";
import { marked } from "../invisible";
import type { Ask, Chat, KeptAnswer, Outcome, Shown } from "./home";
import type { NotMarked } from "./marks";

/** `text` on one line, each character a reader would not see drawn as its mark. */
export const oneLine = (text: string): string => marked(text, "marked");

/** `text` as it is laid out, each character a reader would not see drawn as its mark. */
export const whole = (text: string): string => marked(text, "kept");

/** A chat's name, or its number. */
export function chatSaid(chat: Chat): string {
  const { name } = chat;
  if (name !== undefined) return oneLine(name);
  return chat.number === undefined ? "A chat" : `Chat ${chat.number}`;
}

/** What a finished chat's row says where the home could not mask what the chat said. */
export const NOT_MASKED_SAID = "Open the chat on your computer to read what it said.";

/** Whose ask it is. */
export const askerSaid = (ask: Ask): string =>
  ask.chain === undefined || ask.chain.length === 0
    ? `Chat ${ask.chat}`
    : ask.chain.map(oneLine).join(" › ");

/** A project's name, where the home reports one with a chat of it: its id is nothing to read. */
export const projectSaid = (project: string, { snapshot }: Shown): string | undefined => {
  const name = snapshot.chats.find(
    (chat) => chat.project === project && chat.project_name !== undefined,
  )?.project_name;
  return name === undefined ? undefined : oneLine(name);
};

/** How long ago `when` was by the home's clock, both in seconds. */
export const ago = (when: number, now: number): string | undefined =>
  agoSaid(when * 1000, now * 1000);

/** How long until `when`, rounded up to a whole minute, hour or day. */
export function within(when: number, now: number): string {
  const minutes = Math.max(1, Math.ceil((when - now) / 60));
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.ceil(minutes / 60);
  return hours < 24 ? `${hours}h` : `${Math.ceil(hours / 24)}d`;
}

/** How long an ask has waited and has left, as one line. */
export function waitSaid(ask: Ask, now: number): string {
  const since = ask.since === undefined ? undefined : ago(ask.since, now);
  const parts = [
    since === undefined ? undefined : since === "now" ? "Asked just now" : `Asked ${since} ago`,
    ask.timed_out !== undefined
      ? "The chat stopped waiting"
      : ask.expires === undefined
        ? undefined
        : ask.expires <= now
          ? "Out of time"
          : `${within(ask.expires, now)} left to answer`,
  ];
  return parts.filter((part) => part !== undefined).join(" · ");
}

/** **What the home says of itself and of the person**, a line each: it cannot be reached, Quiet
 *  is on, they are away, its chats are coming back. */
export function standingSaid({ snapshot, reached, returning }: Shown): string[] {
  const { now, marks } = snapshot;
  const said: string[] = [];
  if (returning === true) said.push("Your chats are coming back.");
  if (!reached)
    said.push(
      "Your computer can't be reached. This is what it last sent, and it may have changed.",
    );
  if (marks?.quiet !== undefined) {
    const { until } = marks.quiet;
    if (until === undefined) said.push("Quiet is on.");
    else if (until > now) said.push(`Quiet is on for another ${within(until, now)}.`);
  }
  if (marks?.away !== undefined) {
    const since = ago(marks.away.since, now);
    said.push(
      since === undefined || since === "now"
        ? "You're away from your computer."
        : `You've been away from your computer for ${since}.`,
    );
  }
  return said;
}

/** Who answered, from how the home names them. */
function bySaid(by: string): string {
  if (by === "local-ui") return "on your computer";
  return by.startsWith("phone:") ? "from a phone" : "somewhere else";
}

/** The computer's reason on one line, as the end of a sentence: with one full stop, whether or
 *  not it came with its own. */
const reasonSaid = (why: string): string => {
  const said = oneLine(why).trimEnd();
  return /[.!?…]$/.test(said) ? said : `${said}.`;
};

/** `why`, a reason of the computer's, as a sentence of its own: purlis keeps its small p. */
export function asASentence(why: string): string {
  const said = reasonSaid(why);
  return /^purlis\b/.test(said) ? said : said.charAt(0).toUpperCase() + said.slice(1);
}

/** **What became of an answer**, in words. `label` is the answer's own. */
export function outcomeSaid(outcome: Outcome, label: string): string {
  if ("done" in outcome) return `Answered: ${label}.`;
  if ("kept_for_the_retry" in outcome)
    return `Answered: ${label}. The chat had stopped waiting, so this is kept for when it asks again.`;
  if ("answered_elsewhere" in outcome)
    return `This was already answered ${bySaid(outcome.answered_elsewhere.by)}. Your answer did nothing.`;
  if ("changed" in outcome)
    return "This changed before your answer arrived, so nothing was done. Read it again.";
  if ("gone" in outcome) return "The chat no longer asks this, so nothing was done.";
  if ("too_old" in outcome)
    return "What you read was out of date, so nothing was done. Go back and open it again.";
  if ("refused" in outcome)
    return `Your computer refused this: ${reasonSaid(outcome.refused.why)} Nothing was done.`;
  if ("no_approval_key" in outcome)
    return `Nothing was done. ${asASentence(outcome.no_approval_key.why)}`;
  return NOT_KNOWN;
}

/** What is said where no one can say whether a mark arrived. */
export const MARK_NOT_KNOWN =
  "purlis can't tell whether your computer kept this mark. Check the list, then try again.";

/** **What is said of a mark whose answer has not come when the computer is lost**: the app sends
 *  it again for five minutes, then lets it go. */
export const MARK_LATE =
  "This mark is late, because your computer can't be reached. It's sent if your computer is back within five minutes.";

/** **Why a mark was not made**, in words. A refusal while the computer is not reached is this
 *  app's own, in words about an answer, so a mark's are said in its place. */
export function markFailed(outcome: NotMarked, reached: boolean): string {
  if ("changed" in outcome) return "This ask changed before your mark arrived. Read it again.";
  if ("gone" in outcome || "answered_elsewhere" in outcome)
    return "The chat no longer asks this, so there was nothing to mark.";
  if ("too_old" in outcome)
    return "This mark didn't arrive in time, so your computer may not have kept it. Check the list, then try again.";
  if ("refused" in outcome)
    return reached
      ? `Your computer didn't keep this mark: ${reasonSaid(outcome.refused.why)}`
      : "Your computer can't be reached, so this mark wasn't sent. Try again when it's back.";
  return MARK_NOT_KNOWN;
}

/** **What is said of an answer waiting for the computer to be reached.** */
export const waitingSaid = (label: string): string =>
  `Your answer, ${label}, will be sent when your computer can be reached, if that's within 24 hours.`;

/** **What is said of an answer kept for a day**: waiting, on its way, or what it came to. */
export function keptSaid(kept: KeptAnswer, reached: boolean): string {
  const outcome = kept.acted?.outcome;
  if (outcome !== undefined && "too_old" in outcome)
    return `Your computer couldn't be reached within 24 hours, so your answer, ${kept.label}, did nothing.`;
  if (outcome !== undefined) return outcomeSaid(outcome, kept.label);
  return reached ? `Sending your answer: ${kept.label}.` : waitingSaid(kept.label);
}

/** What is said where no one can say whether an answer arrived. */
export const NOT_KNOWN =
  "purlis can't tell whether your answer arrived. Check on your computer before you answer again.";
