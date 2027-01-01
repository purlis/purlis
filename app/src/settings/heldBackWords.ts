// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { HeldBack, HeldBackChat } from "../bindings";
import { namesSaid } from "../pools";

/** How many chats a sentence names before it counts the rest. The question names each. */
const NAMED = 4;

/** `chats` by name, and how many more there are: nothing where there is none. */
function namesOf(chats: readonly HeldBackChat[]): string {
  const more = chats.length - NAMED;
  const names = chats.slice(0, NAMED).map(({ name }) => `“${name}”`);
  return namesSaid(more > 0 ? [...names, `${more} more`] : names);
}

/** The projects it is so of that are not open here, in a list of one: none where there is none. */
function notOpen({ not_open, every_project }: HeldBack): string[] {
  if (every_project) return ["every project not open here"];
  if (not_open === 0) return [];
  return [not_open === 1 ? "1 project not open here" : `${not_open} projects not open here`];
}

/** **What paired phones aren't shown, and why** (#10619), as the Notice and Settings both say it. */
export function heldBackSaid(held: HeldBack): string {
  const { from_before, chats, projects, older_host, another_app } = held;
  if (another_app)
    return (
      "Another purlis runs on this computer, so this one can't keep which chats were given a secret " +
      "it can't mask. Phones show nothing of any chat here. Quit both, then start one."
    );
  const said = [];
  if (from_before) {
    const open = namesOf(chats.filter((one) => !one.asks_only));
    said.push(
      "purlis can't tell which chats were given a secret it can't mask, so phones show nothing of " +
        `any chat from before${open === "" ? "" : `, such as ${open}`}.`,
    );
  }
  const of = namesSaid([...projects, ...notOpen(held)]);
  if (of !== "") {
    const open = namesOf(chats.filter((one) => one.asks_only));
    said.push(
      `It does not know every secret the chats of ${of} were given, so phones show a mask in place of ` +
        `what those chats ask${open === "" ? "" : `: ${open}`}.`,
    );
  }
  if (older_host)
    said.push(
      "A session host from before purlis was updated still runs, so this goes on until that host restarts.",
    );
  return said.join(" ");
}

/** What a yes shows beside the chats it names: nothing where that is all. */
export function othersSaid(held: HeldBack): string {
  const others = [
    ...(held.from_before ? ["any chat from before that you open later"] : []),
    ...notOpen(held).map((those) => `what the chats of ${those} ask`),
  ];
  return others.length === 0 ? "" : `Phones can then read ${namesSaid(others)} too.`;
}
