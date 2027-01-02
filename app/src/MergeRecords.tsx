// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { VouchShown } from "./bindings";
import { Inert } from "./ui/secret-ask/SecretAsk";

// `tools/merge-lineage-words.test.mjs` reads the whole file for its vocabulary.

/**
 * **What the chats said of a held merge's head** (#10656): who vouched for it, who said not ready,
 * or that purlis can't read its record, with the path as the core read it, drawn inertly.
 */
export function VouchSaid({ vouch }: { vouch: VouchShown }) {
  switch (vouch.said) {
    case "ready":
      return <Inert text={`Vouched ready by ${vouch.chat}.`} />;
    case "not-ready":
      return <Inert text={`${vouch.chat} said not ready.`} />;
    case "nobody":
      return "No chat has vouched for this head.";
    case "unread":
      return (
        <>
          {"purlis can't read `"}
          <Inert text={vouch.path} />
          {`\`${vouch.line === null ? "" : ` (line ${vouch.line})`}. Merges that need a vouch are held.`}
        </>
      );
  }
}

/**
 * **purlis can't read its record of what the chats pushed** (#10664), at `path`: who pushed the head
 * is not known, which is not that no chat did.
 */
export function PushesUnread({ path }: { path: string }) {
  return (
    <>
      {"purlis can't read `"}
      <Inert text={path} />
      {"`, so it doesn't know which chat pushed this head."}
    </>
  );
}

/** **Which chat holds the head's branch** (#10656), by purlis's own record: one given it may not have
 * pushed the head (#10675). */
export function OwnerSaid({ owner }: { owner: string }) {
  return <Inert text={`${owner} holds this branch.`} />;
}
