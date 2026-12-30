// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";

/** How long an act runs before its card says for how long, in seconds. */
export const SAYS_AFTER = 2;

/** How long a held merge's press gives its first read of the forge, in seconds: past it, the press
 *  asks once more, for twice as long (#10801). */
export const READS_AGAIN_AFTER = 10;

/** What a held merge's card says while its press has read the forge for `seconds`, past the first
 *  read. The reads take at most 30 s (#10801), and the count, which starts at the press, can pass
 *  that by a little: so "about". */
export const stillReadingSaid = (seconds: number) =>
  `Still reading the request from the forge, for ${seconds} s. It gives up after about 30 s.`;

/** What a card says of an act that has run `seconds`. */
export const workingForSaid = (seconds: number) => `Working for ${seconds} s.`;

/**
 * **How long the act a card's button started has run** (#10789), in the card's own line rather
 * than on the button, from about 2 s on. Drawn while the act is out and never read out: the
 * button says it works once, and a count each second would be noise.
 */
export function WorkingFor({
  line = false,
  reads = false,
}: {
  /** It is a line of its own, not words in one. */
  line?: boolean;
  /** The act is a held merge's press that has not acted yet: it reads the forge first (#10801). */
  reads?: boolean;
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
      {reads && seconds >= READS_AGAIN_AFTER ? stillReadingSaid(seconds) : workingForSaid(seconds)}
    </As>
  );
}
