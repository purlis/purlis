// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";

/** How long an act runs before its card says for how long, in seconds. */
export const SAYS_AFTER = 2;

/** What a card says of an act that has run `seconds`. */
export const workingForSaid = (seconds: number) => `Working for ${seconds} s.`;

/**
 * **How long the act a card's button started has run** (#10789), in the card's own line rather
 * than on the button, from about 2 s on. Drawn while the act is out and never read out: the
 * button says it works once, and a count each second would be noise.
 */
export function WorkingFor({
  line = false,
}: {
  /** It is a line of its own, not words in one. */
  line?: boolean;
}) {
  const As = line ? "p" : "span";
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const from = Date.now();
    const each = setInterval(() => setSeconds(Math.floor((Date.now() - from) / 1000)), 1000);
    return () => clearInterval(each);
  }, []);
  if (seconds < SAYS_AFTER) return null;
  return (
    <As className="ui-text-secondary" aria-live="off">
      {workingForSaid(seconds)}
    </As>
  );
}
