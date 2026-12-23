// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { MODAL } from "../keys/contexts";
import { isDrawn } from "../ui/drawn";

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
 * dialog closes it, then shows Settings), as Esc closes any dialog of the families: said to the
 * dialog itself, never to the field with the keyboard, which may take an Esc as its own (a filter
 * with text in it clears, an open combobox closes) and leave the dialog up.
 */
export function closeTheDialog(dialog: Element): void {
  dialog.dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "Escape",
      code: "Escape",
      bubbles: true,
      cancelable: true,
    }),
  );
}

/** Whether a dialog, a menu or a list is open over the window, outside Settings' own element. Only
 *  one that is drawn: a hidden one holds neither Settings out nor the person in it (#10250). */
export function openOverSettings(cover: Element | null): boolean {
  return [
    ...document.querySelectorAll(`${MODAL}, ${DIALOG}, [role="menu"], [role="listbox"]`),
  ].some((one) => (one.matches(MODAL) || !(cover?.contains(one) ?? false)) && isDrawn(one));
}
