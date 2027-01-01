// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Where a person gets stuck in purlis's own screens** (#10805, ADR 0083 as amended 2026-12-27):
 * the one place that sees it, for every screen. A screen is seen only where it is given a `screen`
 * from the core's closed list ({@link UsageDataScreen}), so a new one tells nothing.
 *
 * It tells the core a screen and one of three kinds, and nothing else. The core counts them only
 * under a standing yes to Usage data, and drops them otherwise.
 *
 * - **Pressed again**: one button, {@link PRESSES} presses within {@link WITHIN_MS}. One that is
 *   pressed on and on is told once. A double click is two presses, and a held key is one. A button
 *   that is meant to be pressed again says so (`repeats`), and one that switches or opens something
 *   is no such button. Which button it was is held in this window until the next press, and never told.
 * - **Refused**: an alert, a Notice of trouble or a field marked invalid appears within
 *   {@link ANSWERED_MS} of something the person did here, once for each thing they did. Its words are
 *   not read, so a refusal that stays as it is through a second try is told once.
 * - **Left unfinished**: the person took the way out (Cancel, Back, Not now or Esc) of a screen that
 *   has something to finish, before it was done.
 *
 * **It listens inside the screen's own element, never on the document.** A dialog is drawn outside
 * the page it was opened from, so it is seen only under a `screen` of its own. Vaults, the sandbox
 * and permissions are never seen: no screen of theirs is on the list, and a part about one inside a
 * listed screen is marked {@link NEVER_TOLD}.
 */
import { useEffect, useRef, type RefObject } from "react";
import type { UsageDataScreen, UsageDataStuck } from "../bindings";

export type { UsageDataScreen };

/** How many presses of one button are "again": a double click is not. */
export const PRESSES = 3;
/** The few seconds they come in. */
export const WITHIN_MS = 3000;
/** How long after an act an alert is still its answer: one that comes later came by itself. */
export const ANSWERED_MS = 30_000;

/** Marks a part of a listed screen that is not seen: one about a vault, the sandbox or a
 *  permission, or an alert that stands there whatever the person did. */
export const NEVER_TOLD = { "data-never-told": "" } as const;
/** Marks a button that leaves the screen with nothing finished. A dialog's Cancel needs none. */
export const WAY_OUT = { "data-way-out": "" } as const;

/** The parts that are not seen: the marked ones, the ask for a secret, and setup's Protection row. */
const NEVER = '[data-never-told], [data-scope="secret-ask"], [data-setting="setup-protection"]';
const BUTTON =
  '[data-scope="button"][data-part="root"]:not([data-repeats], [aria-pressed], [aria-expanded], [aria-haspopup])';
const OUT = '[data-way-out], [data-dialog-action="cancel"]';
const REFUSAL =
  '[role="alert"], [data-scope="notice"][data-part="root"][data-variant="trouble"], [aria-invalid="true"]';

/** The screens with something to finish. Closing the others is how they are used. */
const FINISHED: ReadonlySet<UsageDataScreen> = new Set([
  "setup",
  "start_chat",
  "dispatch_task",
  "pair_phone",
]);

type Told = (screen: UsageDataScreen, stuck: UsageDataStuck) => void;
let tell: Told = () => undefined;

/**
 * **Who is told**: the window's entry, which passes it on to the core (`tellWhereStuck.ts`). Until
 * then nobody is, so a page that must not reach the core (the theme specimen) can draw these parts.
 */
export function hearWhereStuck(told: Told) {
  tell = told;
}

/** The person left `screen`, where it is one, by its way out, with nothing `done`. */
export function leftUnfinished(screen: UsageDataScreen | undefined, done = false) {
  if (!done && screen !== undefined && FINISHED.has(screen)) tell(screen, "left_unfinished");
}

const elementOf = (node: EventTarget | null) =>
  node instanceof Element ? node : node instanceof Node ? node.parentElement : null;

/** Whether what `change` did to the page shows a refusal. */
function refuses(change: MutationRecord): boolean {
  const at = elementOf(change.target);
  if (at === null || at.closest(NEVER) !== null) return false;
  if (change.type === "attributes") return at.matches(REFUSAL);
  // Words put into an alert that was there: it speaks again.
  const spoke = change.type === "characterData" || change.addedNodes.length > 0;
  if (spoke && at.closest('[role="alert"]') !== null) return true;
  return [...change.addedNodes].some(
    (added) =>
      added instanceof Element &&
      [added, ...added.querySelectorAll(REFUSAL)].some(
        (one) => one.matches(REFUSAL) && one.closest(NEVER) === null,
      ),
  );
}

/** Sees `root` as `screen` until the answer is called. */
function watch(root: HTMLElement, screen: UsageDataScreen, done: RefObject<boolean>): () => void {
  /** The button pressed last, when, and whether its presses were told. */
  let last: { button: Element; at: number[]; told: boolean } | undefined;
  /** A key held down sends its press again and again: one press. */
  let held = false;
  /** When the person last did something that no refusal has answered. */
  let acted: number | undefined;

  const pressed = (button: Element | null) => {
    if (button === null) {
      last = undefined;
      return;
    }
    const now = performance.now();
    const same = last?.button === button ? last : undefined;
    const at = [...(same?.at ?? []).filter((then) => now - then < WITHIN_MS), now];
    last = { button, at: at.slice(-PRESSES), told: at.length > 1 && same?.told === true };
    if (last.told || at.length < PRESSES) return;
    last.told = true;
    tell(screen, "pressed_again");
  };
  /** Something was done at `at`, unless that is a part that is not seen. */
  const act = (at: Element | null): at is Element => {
    if (at === null || at.closest(NEVER) !== null) return false;
    acted = performance.now();
    return true;
  };
  const press = (at: Element | null) => {
    if (!act(at)) return;
    pressed(at.closest(BUTTON));
    const out = at.closest(OUT);
    if (out !== null && !out.matches(':disabled, [aria-disabled="true"]'))
      leftUnfinished(screen, done.current);
  };
  const click = (event: MouseEvent) => {
    if (!held) press(elementOf(event.target));
  };
  /** A key let go of outside the screen is not heard here, and a pointer's press is no key's. */
  const point = () => {
    held = false;
  };
  const key = (event: KeyboardEvent) => {
    held = event.type === "keydown" && event.repeat;
    if (event.type !== "keydown" || event.repeat) return;
    if (event.key === "Enter") act(elementOf(event.target));
    // React Aria sends no click for a key that presses a button, but for one that sends its form.
    // Seen as the key goes down: as it comes up the press may have taken the screen away.
    if (event.key !== "Enter" && event.key !== " ") return;
    const button = elementOf(event.target)?.closest("button") ?? null;
    if (button !== null && button.type !== "submit") press(button);
  };
  const change = (event: Event) => {
    act(elementOf(event.target));
  };
  const seen = new MutationObserver((changes) => {
    if (acted === undefined || performance.now() - acted > ANSWERED_MS) return;
    if (!changes.some(refuses)) return;
    acted = undefined;
    tell(screen, "refused");
  });

  root.addEventListener("click", click, true);
  root.addEventListener("pointerdown", point, true);
  root.addEventListener("keydown", key, true);
  root.addEventListener("keyup", key, true);
  root.addEventListener("change", change, true);
  seen.observe(root, {
    subtree: true,
    childList: true,
    characterData: true,
    attributeFilter: ["aria-invalid"],
  });
  return () => {
    root.removeEventListener("click", click, true);
    root.removeEventListener("pointerdown", point, true);
    root.removeEventListener("keydown", key, true);
    root.removeEventListener("keyup", key, true);
    root.removeEventListener("change", change, true);
    seen.disconnect();
  };
}

/**
 * **Sees where the person gets stuck in `root`**, drawn inside or beside it. It draws nothing, and
 * without a `screen` it does nothing. Give it a `key` where one element shows several pages: each
 * starts afresh.
 */
export function GettingStuck({
  screen,
  root,
  done = false,
}: {
  screen: UsageDataScreen | undefined;
  root: RefObject<HTMLElement | null>;
  /** What the screen is for is done or under way, so its way out leaves nothing unfinished. */
  done?: boolean;
}) {
  const isDone = useRef(done);
  useEffect(() => {
    isDone.current = done;
  }, [done]);
  useEffect(() => {
    const element = root.current;
    if (screen === undefined || element === null) return;
    return watch(element, screen, isDone);
  }, [screen, root]);
  return null;
}
