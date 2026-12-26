// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How the tasks inside a line stand, at its end** (#9915, the phone design's "The whole tree"): how
 * many wait for you, may be stuck, failed and are at work, each by its Chat state's glyph and its
 * number, and none that is none. What waits for you is the filled pill. The colour is on the
 * glyph and never on the number, as every state is drawn (`StateShown`). Drawn alone: the line says
 * the counts in words (`standingsSaid`).
 */
import { Count } from "../ui/badge/Badge";
import { ChatMark, MARK_GLYPHS } from "../ui/chat-mark/ChatMark";
import { standingsShown, type Standings } from "./grouped";

export function TaskCounts({ counts }: { counts: Standings }) {
  const Hand = MARK_GLYPHS.needs;
  return (
    <span className="phone-counts" aria-hidden="true">
      {standingsShown(counts).map(({ state, count }) =>
        state === "needs" ? (
          <Count key={state} variant="hot">
            <Hand />
            {count}
          </Count>
        ) : (
          <span key={state}>
            <ChatMark state={state} />
            {count}
          </span>
        ),
      )}
    </span>
  );
}
