// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { NotCarriedChats, NotCarriedWhy } from "./bindings";

/** How many chats of one reason are named, the rest counted, so the Notice stays a few lines. */
const NAMED = 5;

/**
 * **Which chats' conversations keep a held runner, and why** (#10753): a sentence for each reason,
 * naming its chats. A chat no open project has a record of is counted, since it has no name here.
 */
export function notCarriedSaid(left: readonly NotCarriedChats[]): string {
  return left.map((one) => `${chatsOf(one)}: ${whySaid(one.why)}.`).join(" ");
}

function chatsOf({ chats, unnamed }: NotCarriedChats): string {
  const named = chats.slice(0, NAMED);
  const more = chats.length - named.length + unnamed;
  if (named.length === 0) {
    if (more === 0) return "Its conversations";
    return more === 1 ? "1 chat purlis has no name for" : `${more} chats purlis has no names for`;
  }
  const all = more === 0 ? named : [...named, `${more} more`];
  const last = all.at(-1);
  const names = all.length === 1 ? last : `${all.slice(0, -1).join(", ")} and ${last}`;
  return `${all.length === 1 ? "Chat" : "Chats"} ${names}`;
}

function whySaid(why: NotCarriedWhy): string {
  switch (why.why) {
    case "without_the_sandbox":
      return "a chat ran without the sandbox on this runner or the pool's, or may have, so purlis copies nothing between them";
    case "another_user":
      return "the two runners run as different users, so the pool's runner could not read a copy";
    case "opencode":
      return "opencode keeps its conversations in a form purlis cannot copy";
    case "no_profile":
      return why.profile === null
        ? "the pool's runner does not keep the profile it ran on"
        : `the pool's runner does not keep profile ${why.profile}`;
    case "differs":
      return "the pool's runner has something different in its place";
    case "not_written":
      return "the copy to the pool's runner failed";
  }
}
