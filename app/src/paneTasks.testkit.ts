// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { expect } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/react";

/**
 * **A chat's tasks button, as a test finds it** (#5341): the state word on the head of the pane
 * showing chat `name`, described by its tasks' counts ("Tasks of steward 1: 2 working"), which
 * opens their menu. A tab draws none, and only the panes of the tab in front are drawn.
 */

/** What a tasks button is described by: its counts, in words. */
export function describedAs(button: Element): string {
  return document.getElementById(button.getAttribute("aria-describedby") ?? "")?.textContent ?? "";
}

/** Chat `name`'s tasks button, if a head draws one. */
export function tasksButton(name: string): HTMLElement | undefined {
  return [
    ...document.querySelectorAll<HTMLElement>('.pane-state-mark [aria-haspopup="menu"]'),
  ].find((one) => describedAs(one).startsWith(`Tasks of ${name}`));
}

/** Chat `name`'s tasks button, which is there. */
export function theTasksButton(name: string): HTMLElement {
  const found = tasksButton(name);
  if (found === undefined) throw new Error(`no head draws ${name}'s tasks`);
  return found;
}

/** Chat `name`'s tasks button, once a head draws it. */
export function findTasksButton(name: string): Promise<HTMLElement> {
  return waitFor(() => theTasksButton(name));
}

/** The line of the open tasks menu `menu` for chat `name`. */
export function lineOf(menu: HTMLElement, name: string): HTMLElement {
  const found = within(menu)
    .getAllByRole("menuitem")
    .find((item) => item.querySelector(".name")?.textContent === name);
  if (found === undefined) throw new Error(`the menu has no line for ${name}`);
  return found;
}

/**
 * **Chat `name`'s tasks menu, opened by a press of its tasks button, once the keyboard is on
 * `landsOn`'s line** (#8045). A press is a click and nothing before it (`userEvent` sends a
 * pointer going down at 0,0, which the region dividers take), and a click that comes with no
 * pointer opens the menu as the keyboard does: it is drawn, and a frame later the keyboard
 * moves to its first task (#5058, #5341). Whatever a test does in the menu before that frame,
 * the frame undoes: a line it focused loses the keyboard, and a submenu it opened closes.
 */
export async function openTasksMenu(name: string, landsOn: string): Promise<HTMLElement> {
  fireEvent.click(await findTasksButton(name));
  const menu = await screen.findByRole("menu", { name: `Tasks of ${name}` });
  await waitFor(() => expect(document.activeElement).toBe(lineOf(menu, landsOn)));
  return menu;
}
