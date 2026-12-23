// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What stands under a tab's title** (#9763, #10099): whether the computer is reached, and
 * Quiet and away as the home reports them, on both tabs' first screens. Each tab keeps its own
 * while the other is open, so going between them makes no new status; the hidden tab's is out of
 * a reader's reach, so it is heard once.
 */
import type { Shown } from "./home";
import { standingSaid } from "./said";

export function Standing({ shown }: { shown: Shown }) {
  return (
    <div role="status" className="phone-standing">
      {standingSaid(shown).map((line) => (
        <p key={line} className="ui-text-secondary">
          {line}
        </p>
      ))}
    </div>
  );
}
