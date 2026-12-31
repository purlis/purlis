// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The words written to each chat and not sent** (#9915), so going from a chat to one of its tasks
 * and back loses none. In the page's memory alone, as all the phone keeps of a chat is: they go
 * with the layout.
 */
import { useCallback, useSyncExternalStore } from "react";

export class Drafts {
  private readonly words = new Map<string, string>();
  private readonly hearing = new Set<() => void>();

  /** The words written to `chat`: "" for none. */
  readonly of = (chat: string): string => this.words.get(chat) ?? "";

  /** Keeps `words` as what is written to `chat`. */
  readonly keep = (chat: string, words: string) => {
    if (words === "") this.words.delete(chat);
    else this.words.set(chat, words);
    for (const hear of this.hearing) hear();
  };

  /** Hears each change, until what it hands back is called. */
  readonly heard = (hear: () => void): (() => void) => {
    this.hearing.add(hear);
    return () => this.hearing.delete(hear);
  };
}

/** The words written to `chat`, and what keeps new ones. */
export function useDraft(drafts: Drafts, chat: string): [string, (words: string) => void] {
  const words = useSyncExternalStore(drafts.heard, () => drafts.of(chat));
  const keep = useCallback((to: string) => drafts.keep(chat, to), [drafts, chat]);
  return [words, keep];
}
