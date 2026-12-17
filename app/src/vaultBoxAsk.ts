// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useSyncExternalStore } from "react";

/**
 * **The Doctor's Open <vault>, asked for** (#1528): the vault's tab puts the keyboard on the box
 * of the token it lacks. One ask per window, let go after {@link BOX_WAITS_MS}, so a tab opened
 * later never takes the keyboard.
 */
export const BOX_WAITS_MS = 3000;

type Ask = { plane: string; vault: string };

let asked: Ask | undefined;
let lapse: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();
const told = () => listeners.forEach((listener) => listener());
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** Asks `vault`'s tab in the project `plane` for its empty box. */
export function askVaultBox(plane: string, vault: string): void {
  asked = { plane, vault };
  clearTimeout(lapse);
  lapse = setTimeout(boxReached, BOX_WAITS_MS);
  told();
}

/** The ask is done with. */
export function boxReached(): void {
  if (asked === undefined) return;
  asked = undefined;
  clearTimeout(lapse);
  told();
}

/** Whether `vault`'s box is asked for. */
export function useAskedBox(plane: string, vault: string): boolean {
  return useSyncExternalStore(subscribe, () => asked?.plane === plane && asked.vault === vault);
}

/** The vault of the project `plane` whose tab is asked for, which the project's view opens. */
export function useAskedVault(plane: string): string | undefined {
  return useSyncExternalStore(subscribe, () => (asked?.plane === plane ? asked.vault : undefined));
}

/**
 * Puts the keyboard in `box` on the second frame from now, and says `reached` only where it took
 * it, so an ask is kept for the box drawn in this one's place. Answers how to call both frames off.
 */
export function focusOnTheSecondFrame(
  box: { readonly current: HTMLElement | null },
  reached: () => void,
): () => void {
  let inner = 0;
  const outer = requestAnimationFrame(() => {
    inner = requestAnimationFrame(() => {
      const found = box.current;
      if (found === null) return;
      found.focus();
      if (document.activeElement === found) reached();
    });
  });
  return () => {
    cancelAnimationFrame(outer);
    cancelAnimationFrame(inner);
  };
}
