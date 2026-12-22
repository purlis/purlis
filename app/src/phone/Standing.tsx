// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What stands under a tab's title** (#9763, #10099): whether the computer is reached, and
 * Quiet and away as the home reports them, on both tabs' first screens.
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
