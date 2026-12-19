// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { aModalIsUp } from "../keys/contexts";

/**
 * **What is open over the window, as Settings comes and goes** (#10011, spec #9987 § The
 * kept-view rule at entry): the dialog a way into Settings was pressed in, closed before
 * Settings shows, and whether anything is open over Settings as Esc goes down.
 */

/** What a dialog is drawn as, whatever family drew it. */
const DIALOG = '[role="dialog"], [role="alertdialog"]';

/** The dialog the press being handled was made in, by where the keyboard is: never the palette,
 *  which closes as its row runs. */
export function dialogPressedIn(): Element | undefined {
  const dialog = document.activeElement?.closest(DIALOG);
  return dialog === null || dialog === undefined || dialog.closest(".palette") !== null
    ? undefined
    : dialog;
}

/**
 * **Closes a dialog a way into Settings was pressed in** (spec #9987: a settings link inside a
 * dialog closes it, then shows Settings), as Esc closes any dialog of the families: said where
 * the keyboard is in it.
 */
export function closeTheDialog(dialog: Element): void {
  const at = document.activeElement;
  const target = at instanceof HTMLElement && dialog.contains(at) ? at : dialog;
  target.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Escape",
      code: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
}

/** Whether a dialog, a menu or a list is open over the window, outside Settings' own element. */
export function openOverSettings(cover: Element | null): boolean {
  if (aModalIsUp()) return true;
  return [...document.querySelectorAll(`${DIALOG}, [role="menu"], [role="listbox"]`)].some(
    (one) => cover === null || !cover.contains(one),
  );
}
