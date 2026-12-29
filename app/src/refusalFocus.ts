// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";

/**
 * **The keyboard goes back where it was, after a refusal** (#9850). A form whose fields are
 * disabled while its act works loses the keyboard when Return in one of them presses the act: a
 * disabled field cannot hold the focus, and refuses it until it is drawn enabled again, so a
 * refusal that focuses it at once focuses nothing. `AnswerQuestion`'s box does the same by hand.
 *
 * `hold()` before the act notes where the keyboard is; `give()` on a refusal hands it back there
 * once `working` is false and the field is enabled, if nothing else has taken it meanwhile;
 * `give(field)` hands it to that field whatever has it. An act that goes through gives nothing
 * back: the dialog it was in goes, or moves the keyboard itself.
 *
 * A `give()` while `working` is already false is done once the next render is drawn, never kept
 * for a later act's end: each call draws once more, so its effect runs whether `working` moves.
 */
export function useRefusalFocus(working: boolean): {
  hold: () => void;
  give: (to?: HTMLElement | null) => void;
} {
  const held = useRef<HTMLElement | null>(null);
  const given = useRef<{ to: HTMLElement; always: boolean } | null>(null);
  const [asked, ask] = useState(0);
  useEffect(() => {
    if (working || given.current === null) return;
    const { to, always } = given.current;
    given.current = null;
    if (!to.isConnected) return;
    const now = to.ownerDocument.activeElement;
    if (always || now === null || now === to.ownerDocument.body) to.focus();
  }, [working, asked]);
  return {
    hold: () => {
      const now = document.activeElement;
      held.current = now instanceof HTMLElement && now !== document.body ? now : null;
    },
    give: (to) => {
      if (to !== undefined && to !== null) given.current = { to, always: true };
      else if (held.current !== null) given.current = { to: held.current, always: false };
      held.current = null;
      ask((n) => n + 1);
    },
  };
}
