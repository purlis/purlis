// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { agoSaid } from "./ages";
import type { PlaneSaving, SecretAt, SecretFound } from "./bindings";
import { A_DAY_S } from "./saving";

/**
 * **What the window says about a file a save holds back** (ADR 0141, #10580): the approved
 * sentences, in one place, for the Saving view, its confirmation and the title bar. A value is
 * never in one: the core sends what it matched with the value hidden.
 */

/** "an AWS access key", "a JWT". */
const aKind = (kind: string) => `${/^[aeiou]/i.test(kind) ? "an" : "a"} ${kind}`;

/** Whether a held file has a value that is certainly a credential: what is drawn red. */
export const holdsKey = (one: SecretAt): boolean =>
  one.findings.some((found) => found.certainty === "definite");

/** Whether any held file does. */
export function holdsDefinite(secrets: readonly SecretAt[] | null | undefined): boolean {
  return (secrets ?? []).some(holdsKey);
}

/** What is drawn red first, each in the order it came: the files every push waits on, then keys. */
export function urgentFirst(
  secrets: readonly SecretAt[],
  waitsOn: readonly string[],
): { urgent: SecretAt[]; rest: SecretAt[] } {
  const waits = (one: SecretAt) => waitsOn.includes(one.path);
  return {
    urgent: [...secrets.filter(waits), ...secrets.filter((one) => !waits(one) && holdsKey(one))],
    rest: secrets.filter((one) => !waits(one) && !holdsKey(one)),
  };
}

/** Whether *Not a secret* asks once more: a key, a value that looks random, or one purlis cannot
 *  point to (D8.4). */
export const asksTwice = (found: SecretFound): boolean =>
  found.certainty === "definite" || found.random || found.line === null;

/** What was matched, with the value hidden, in brackets. */
const shownAs = (found: SecretFound) => (found.shown === null ? "" : ` (${found.shown})`);

const REST = " The rest of the project saves without it.";

/** Why the file is held back and what settles it. `stuck` while no save reaches the team, so it
 *  does not say that the rest is saved. `settled` is how many of its values were settled here. */
export function heldSaid(one: SecretAt, stuck: boolean, settled: number): string {
  const rest = stuck ? "" : REST;
  switch (one.reason) {
    case "value":
      break;
    case "allowlist":
      return `Held back: ${one.path} changed. It lists what a save lets through, so a save takes a change to it only from your press of Not a secret or Remove the entry. To keep this change, commit it yourself in a terminal.`;
    case "link":
      return `Held back: ${one.path} is a link. A save would keep the link and not the text it points at, so purlis cannot check it. Put the file itself here instead.`;
    case "outside":
      return `Held back: ${one.path} leads outside the project, through a linked folder. purlis does not read files outside the project, so it cannot check this one. Move the file into the project, or remove the link.`;
    case "unreadable":
      return `Held back: ${one.path} held a value that looks like a credential, and purlis can no longer read the file as text to check it. Make it plain text of 10 MB or less, or remove it. If it belongs here as it is, commit it yourself in a terminal.`;
    case "large":
      if (one.large == null) break;
      return `Held back: ${one.path} is a new file of ${one.large.size}. purlis checks no file over 10 MB for credentials. Include saves it unchecked, for everyone who has the project. Ignore adds it to .gitignore and keeps it on this machine.`;
    default:
      return `Held back: ${one.path}, because ${one.why}.`;
  }
  const [found, ...others] = one.findings;
  if (found === undefined) return `Held back: ${one.path}, because ${one.why}.`;
  if (others.length > 0)
    return `Held back: ${one.path} holds ${one.findings.length} values that look like credentials. Judge each one: the file saves once ${one.findings.length === 2 ? "both" : "all"} are settled. Keep a real one in a vault and name the vault entry here. Once saved, everyone with access to the project can read the values you mark.`;
  if (settled > 0)
    return `Held back: ${one.path} holds 1 more value that looks like a credential. The file saves once it is settled.`;
  if (found.certainty === "definite") {
    const where =
      found.line === null
        ? `purlis read ${aKind(found.kind)} in ${one.path}, and cannot say on which line`
        : `${one.path}, line ${found.line}, holds ${aKind(found.kind)}${shownAs(found)}`;
    return `Held back: ${where}.${rest} Keep the key in a vault, name the vault entry here, and revoke the old one: a chat that read this file has it in its transcript.`;
  }
  if (found.line === null)
    return `Held back: purlis read ${found.shown ?? "a value that may be a credential"} in ${one.path}, and cannot say on which line.${rest} Look for that name in the file. If its value is real, keep it in a vault and name the vault entry here. If it is not, press Not a secret…, which asks once more.`;
  if (found.random)
    return `Held back: ${one.path}, line ${found.line}, holds a value that looks random, as real keys do${shownAs(found)}.${rest} If it is a key, keep it in a vault and name the vault entry here. If it is not, press Not a secret…, which asks once more.`;
  return `Held back: ${one.path}, line ${found.line}, may hold a credential${shownAs(found)}.${rest} If it is one, keep it in a vault and name the vault entry here. If it is not, press Not a secret: everyone with access to the project will be able to read the value.`;
}

/** Said before why a file is held back, where every push waits on it: an incoming commit changes it
 *  too, or, `beside`, a file that waits with it. */
export const stuckSaid = (path: string, beside: boolean): string =>
  `This project's saves are not reaching the team. An incoming commit changes ${beside ? `a file that waits with ${path}` : `${path} too`}, so a save still commits here, but nothing can be pushed until you settle this file. That commit and any after it wait.`;

/** One of several values in a file. */
export const findingSaid = (found: SecretFound): string =>
  `${found.line === null ? "No line" : `Line ${found.line}`}: ${found.kind}${shownAs(found)}`;

/** How long it has been held, once that is over a day; nothing before. */
export function heldAgo(one: SecretAt, now: number): string | undefined {
  if (one.since === null) return undefined;
  const seconds = Math.floor(now / 1000) - one.since;
  return seconds >= A_DAY_S ? `held back ${agoSaid(seconds, new Date(now))}` : undefined;
}

/** The second confirmation: its title, and its paragraphs. */
export function confirmSaid(
  path: string,
  found: SecretFound,
  saving: Pick<PlaneSaving, "mode" | "pushes" | "branch" | "request">,
): { title: string; body: [string, string, string] } {
  const key = found.certainty === "definite";
  const what =
    found.line === null
      ? `purlis read ${found.shown ?? aKind(found.kind)} in ${path}, and cannot show you where. Find it in the file before you answer.`
      : key
        ? `${path}, line ${found.line}, is written in the format of ${aKind(found.kind)}${shownAs(found)}.`
        : `${path}, line ${found.line}, holds a value that looks random, as real keys do${shownAs(found)}.`;
  const last = "Deleting it later does not take it out of the history.";
  // Whether it pushes is the core's answer: a project that names no save mode pushes too.
  const cost = !saving.pushes
    ? `This commits the file. ${last}`
    : saving.mode === "pr" || saving.mode === "pr-merge"
      ? `This commits the file and pushes it for a ${saving.request}, where everyone with access to the repo can read the value, merged or not. ${last}`
      : `This commits the file and pushes it to ${saving.branch ?? "the remote"}, where everyone with access to the repo can read the value. ${last}`;
  return {
    title: `Save this ${key ? "key" : "value"} as not a secret?`,
    body: [
      what,
      cost,
      "Do this only for a value that opens nothing, such as an example or a key already revoked.",
    ],
  };
}

/** The title bar's words and tooltip while every push waits on held files, and what the incoming
 *  commits wait on; nothing where none does. */
export function stuckInTheBar(
  waitsOn: readonly string[] | undefined,
): { words: string; tip: string; waiting: string } | undefined {
  const all = waitsOn ?? [];
  if (all.length === 0) return undefined;
  const one = all.length === 1;
  const waiting = one ? all[0] : `${all.length} files`;
  return {
    words: `Saves not shared: ${one ? (waiting.split("/").at(-1) ?? waiting) : waiting}`,
    tip: `This project's saves are not reaching the team. They stay on this machine until you settle ${waiting}. Open Saving to settle ${one ? "it" : "them"}.`,
    waiting,
  };
}

/** The title bar's words and tooltip for what is held back; nothing where nothing is. */
export function heldInTheBar(
  secrets: readonly SecretAt[] | null | undefined,
): { key?: string; tip: string } | undefined {
  const all = secrets ?? [];
  if (all.length === 0) return undefined;
  const keys = all.filter(holdsKey);
  if (keys.length === 0)
    return {
      tip: `${all.length === 1 ? "1 file is" : `${all.length} files are`} held back from the save. Open Saving to settle ${all.length === 1 ? "it" : "them"}.`,
    };
  if (keys.length === 1)
    return {
      key: "Key held back",
      tip: `A key was found in ${keys[0].path}, so the save leaves that file out. Open Saving to settle it.`,
    };
  return {
    key: `${keys.length} keys held back`,
    tip: `Keys were found in ${keys.length} files, so the save leaves those files out. Open Saving to settle them.`,
  };
}
