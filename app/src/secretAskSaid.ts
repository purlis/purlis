// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { SecretAskGiven } from "./SecretAskNotice";

/** Whether a Secret ask's answer read a value typed in its box, which the box gives up as it is
 *  read: a picked entry, an empty box or a decline read none (#5670 review). A run's notice
 *  reads each of its boxes so. */
export function typedIn(given: SecretAskGiven): boolean {
  return (given.typed !== undefined && given.typed !== "") || (given.run?.values.length ?? 0) > 0;
}

/** What to press after an answer that did not go through: the same answer again, with the value
 *  typed again where its box gave it up as it was read (#5670 review, #5902). */
export function againSaid(typed: boolean, label: string): string {
  return typed ? `Type the value again and press ${label}.` : `Press ${label} again.`;
}

/** What a Secret ask says of a refused answer (#5902): the refusal, and, where it read
 *  a value typed, which its box gave up, to type it again, after the refusal's own mark. Never
 *  after Not now (`keep`), which stores nothing. */
export function refusedSaid(
  refused: string,
  typed: boolean,
  option: { id: string; label: string },
): string {
  if (!typed || option.id === "keep") return refused;
  // On a line of its own after a refusal laid out over lines, never on what its program said.
  if (refused.includes("\n")) return `${refused}\n${againSaid(true, option.label)}`;
  const ended = /[.?!]$/.test(refused) ? refused : `${refused}.`;
  return `${ended} ${againSaid(true, option.label)}`;
}
