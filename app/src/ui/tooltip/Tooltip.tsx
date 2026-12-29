// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The tooltip family** (#2908, spec #2897, ADR 0104): every hint in the window, on React Aria's
 * `TooltipTrigger` and `Tooltip`, wrapped here once. The native `title` tooltip is refused by
 * lint (`purlis/tooltip-family`); a screen draws a hint with these and never imports the
 * primitives library.
 *
 * - **Drawn by its parts.** The surface carries `data-scope="tooltip"`, `data-part="root"` and
 *   `tooltip.css` draws the family default from them and a theme's parts reach the same
 *   attributes (ADR 0103).
 * - **One placement and one delay** ({@link TOOLTIP_PLACEMENT}, {@link TOOLTIP_OFFSET},
 *   {@link TOOLTIP_DELAY}, {@link TOOLTIP_CLOSE_DELAY}), which no call site can change: beside
 *   its target at the target's end, 10 px from it, flipped to its start where the window has no
 *   room (R166), and under it where neither side has room for its whole width, which it keeps
 *   (#3328, #3364); on a strip ({@link TIPS_BELOW}), below its target, clear of the strip's row
 *   (#3361).
 * - **WCAG 1.4.13** (content on hover or focus): it opens under the pointer after the delay and
 *   at once on the keyboard's focus; **Esc dismisses it** without moving the focus, and is the
 *   tooltip's alone: a dialog under it, or a terminal with the focus, hears nothing of that Esc,
 *   and the next one is theirs; the pointer can move onto a tooltip it opened without it closing
 *   (**hoverable**; one over the title bar moves the window when pressed, as the bar does), while
 *   one the keyboard opened takes no pointer, so it never stands in the way of what is under it
 *   (the title bar's drag gap); and it stays until the pointer or the
 *   focus leaves, or Esc (**persistent**).
 * - **Reachable by the keyboard.** A hint's target takes the keyboard: a control already does,
 *   and words with a hint become a Tab stop, as a settings row's badge always was (DS-8), so a
 *   hint is never only a hover's. A hint is the target's description while it is shown.
 * - **Only while its project is in front** (`projectShown.tsx`): a project kept behind another
 *   opens no tooltip over the window.
 *
 * The button family takes its hint as a prop (`tooltip` on `Button` and `ToggleButton`; an
 * `IconButton` always shows its name), so `Tooltip` here is for every other target.
 */
import {
  Children,
  cloneElement,
  isValidElement,
  type FocusEvent,
  type PointerEvent,
  type ReactElement,
  type ReactNode,
  type Ref,
  type RefObject,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  Tooltip as AriaTooltip,
  TooltipContext,
  TooltipTrigger,
  TooltipTriggerStateContext,
  type TooltipProps as AriaTooltipProps,
} from "react-aria-components";
import {
  mergeProps,
  mergeRefs,
  useFocusable,
  useFocusVisible,
  useId,
  useObjectRef,
} from "react-aria";
import { flushSync } from "react-dom";
import type { FocusableElement } from "@react-types/shared";
import { unavailable } from "../unavailable";
import { useProjectShown } from "../../projectShown";
import { sideWithRoom, type TooltipSide } from "./side";
import { parted } from "../partClasses";

/** **Where a tooltip stands**: beside its target, at the target's end (R166). */
export const TOOLTIP_PLACEMENT = "end" satisfies AriaTooltipProps["placement"];

/**
 * **Where the tooltips of a strip stand** (#3361): a strip is a row of targets, and a tooltip
 * beside one at its end would sit on the row, over the next. A target inside an element marked
 * {@link TIPS_BELOW} (the chat strip's row) has its tooltip below it instead (above, where the
 * window has no room below), at the same distance. It is read from the DOM, where the target
 * stands, and not from React: a menu or a popover opened from the strip is portalled out of it,
 * and its tooltips stand beside their targets (R166).
 */
export const TIPS_BELOW = { "data-tips": "below" } as const;

/** The placement of the tooltip `target` has: below it on a strip, else at its end. */
export function placementFor(target: Element | null | undefined): AriaTooltipProps["placement"] {
  return target?.closest('[data-tips="below"]') ? "bottom" : TOOLTIP_PLACEMENT;
}

/** How far from its target a tooltip stands, in px (R166). */
export const TOOLTIP_OFFSET = 10;

/**
 * **How long the pointer rests on a target before its tooltip opens**, in ms. Once one tooltip
 * has opened, the next opens at once until none has been open for a moment (React Aria's
 * warm-up), so a pointer that moves along a strip reads each hint without waiting again. The
 * keyboard's focus opens a tooltip at once.
 */
export const TOOLTIP_DELAY = 500;

/**
 * **How long a tooltip stays after the pointer leaves its target**, in ms: time for the pointer
 * to cross the gap onto the tooltip, which keeps it open (WCAG 1.4.13, hoverable).
 */
export const TOOLTIP_CLOSE_DELAY = 300;

/** The controls a hint's element may be inside, which take the keyboard for it. */
const CONTROLS = [
  "button",
  "a[href]",
  "summary",
  "label",
  // A list's rows that take the keyboard are the list family's rows (`row`): the Inbox's asks
  // too, since #3123.
  ...["button", "link", "tab", "option", "menuitem", "row", "gridcell", "switch"].map(
    (role) => `[role="${role}"]`,
  ),
].join(", ");

/** What each tooltip that is up does on Esc: takes itself down. */
const dismissers = new Set<() => void>();

// **The first Esc is the tooltips' alone** (WCAG 1.4.13, dismissible without moving the focus):
// heard on the window's capture phase by a listener added as this module loads, so before any a
// dialog, a menu, the palette or a terminal adds, and stopped there, the window's later
// listeners included. The next Esc is theirs.
if (typeof window !== "undefined")
  window.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || dismissers.size === 0) return;
      event.stopImmediatePropagation();
      for (const dismiss of [...dismissers]) dismiss();
    },
    true,
  );

/** Takes `dismiss` the first Esc while it is held; hands back what lets it go. */
export function onTooltipEscape(dismiss: () => void): () => void {
  dismissers.add(dismiss);
  return () => {
    dismissers.delete(dismiss);
  };
}

/** What each tooltip that a press takes down does on one. */
const pressed = new Set<() => void>();

// **A press anywhere but on a tooltip takes down what is up** (#10927): React Aria hears one on a
// `Tooltip`'s own target, and an `AnchoredTooltip` has none to hear it on. One listener for the
// window, on its capture phase, so a control that keeps its press to itself is heard too. **A key
// that presses or opens a menu is a press** (#10826): the menu it opens has the next Esc.
if (typeof window !== "undefined") {
  const press = (event: Event) => {
    if (pressed.size === 0) return;
    if (event.target instanceof Element && event.target.closest('[data-scope="tooltip"]')) return;
    for (const dismiss of [...pressed]) dismiss();
  };
  window.addEventListener("pointerdown", press, true);
  window.addEventListener("keydown", (event) => void (pressesByKey(event) && press(event)), true);
}

/** Whether a key presses what has the keyboard (Enter, Space) or asks for its menu (Shift+F10, the
 *  menu key). One typed in a field is neither, nor is one on what can't run: it opens nothing, and
 *  its tooltip is what says why. The arrows only move. */
function pressesByKey(event: KeyboardEvent): boolean {
  if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) return true;
  if (event.key !== "Enter" && event.key !== " ") return false;
  const on = event.target;
  if (!(on instanceof HTMLElement)) return true;
  return !on.isContentEditable && !on.matches('input, textarea, [aria-disabled="true"]');
}

/** Tells `dismiss` of each press while it is held; hands back what lets it go. */
function onTooltipPress(dismiss: () => void): () => void {
  pressed.add(dismiss);
  return () => {
    pressed.delete(dismiss);
  };
}

/**
 * **The pointer has come to rest on a target**: `open` is called once it has stayed for the
 * window's delay, unless what this hands back is called first (the pointer left), or **a press
 * comes first** (#10826): the person has acted, and a tooltip that came up after it would stand
 * over the menu the press opened, and take its Esc.
 */
export function onTooltipRest(open: () => void): () => void {
  const end = () => {
    window.clearTimeout(waiting);
    letGo();
  };
  const letGo = onTooltipPress(end);
  const waiting = window.setTimeout(() => {
    letGo();
    open();
  }, TOOLTIP_DELAY);
  return end;
}

/** The elements that take the keyboard of their own. */
const NATIVELY_FOCUSED = new Set(["button", "a", "input", "select", "textarea", "summary"]);

/** The family components that draw words and nothing a keyboard takes (a badge, #2912): a hint
 *  on one makes it a Tab stop, as on a `span`. */
const WORDS = new WeakSet<object>();

/** Says that `component` draws words, handing its props and its ref to its element: a hint on it
 *  makes it a Tab stop. */
export function drawsWords<T extends object>(component: T): T {
  WORDS.add(component);
  return component;
}

/** A hint: words, or what a hint must show beyond words (a path set as code). */
export type Tip = ReactNode;

/** Whether `tip` says anything: an empty or absent hint draws no tooltip. */
export const says = (tip: Tip): boolean =>
  tip !== undefined && tip !== null && tip !== false && tip !== "";

/**
 * **The surface**: what a tooltip shows, in the family's parts. It is always named by its words:
 * a tooltip that only says its target's name (an icon button's) describes nothing instead, so it
 * is not heard twice.
 *
 * **It takes the pointer only when the pointer opened it** (`data-pointer`): one the keyboard
 * opened lets the pointer through to what is under it.
 */
export function TooltipSurface({ children }: { children: Tip }) {
  // A tooltip open as its project leaves the front is taken down: it is drawn over the window,
  // and the project is not. Read here, and the surface stays mounted, so a switch between
  // projects mounts nothing and draws none of the targets again.
  const shown = useProjectShown();
  const state = useContext(TooltipTriggerStateContext);
  useEffect(() => {
    if (!shown && state?.isOpen) state.close(true);
  }, [shown, state]);
  // The first Esc while it is up is its own (`onTooltipEscape`).
  const open = state?.isOpen === true;
  useEffect(() => {
    if (!open || state === null) return;
    return onTooltipEscape(() => state.close(true));
  }, [open, state]);
  const { isFocusVisible } = useFocusVisible();
  // A tooltip of the title bar is part of the bar: it takes the pointer like any other (hoverable),
  // and a press on it moves the window as a press on the bar's drag gap under it would.
  const context = useContext(TooltipContext) as { triggerRef?: RefObject<Element | null> } | null;
  const trigger = context?.triggerRef;
  const inTheBar = useCallback(
    () => trigger?.current?.closest("[data-tauri-drag-region]") != null,
    [trigger],
  );
  // Beside its target (R166), it keeps its width (#3364): a strip's stands below it, where it has
  // the window's width.
  const beside = placementFor(trigger?.current) === TOOLTIP_PLACEMENT;
  const [own, room] = useRoom(trigger, "end", open && beside);
  return (
    <AriaTooltip
      ref={own}
      placement={beside ? placementOf(room?.side ?? "end") : "bottom"}
      offset={TOOLTIP_OFFSET}
      style={heldWidth(room)}
      data-scope="tooltip"
      data-part="root"
      data-pointer={isFocusVisible ? undefined : ""}
      data-tauri-drag-region={open && inTheBar() ? "deep" : undefined}
    >
      {children}
    </AriaTooltip>
  );
}

/** Where a tooltip has room for its whole width, and that width, in px. */
interface Room {
  side: TooltipSide;
  width: number;
}

/**
 * **Room for a tooltip's whole width** (#3328, #3364). React Aria flips a tooltip only to the
 * other side, and sets one that flipped to the start by its right edge, so it takes only the room
 * left of its target: near the window's edge, or beside a target across it, a column of words.
 * So, while `measuring`, as it opens and before it is painted, its width is measured as its words
 * have it, and the side is chosen with room for all of it (`sideWithRoom`): `preferred`, else the
 * other, else under its target. It hands back the ref the tooltip's element takes, and the room:
 * `null` until it is measured, and while it is not.
 */
function useRoom(
  anchor: RefObject<Element | null> | undefined,
  preferred: "end" | "start",
  measuring: boolean,
): [RefObject<HTMLDivElement | null>, Room | null] {
  const own = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState<Room | null>(null);
  useLayoutEffect(() => {
    const target = anchor?.current;
    const tip = own.current;
    if (!measuring || target == null || tip === null) return;
    const measure = () => {
      const was = tip.style.inlineSize;
      tip.style.inlineSize = "max-content";
      const width = Math.ceil(tip.getBoundingClientRect().width);
      tip.style.inlineSize = was;
      // Nothing laid out, nothing to choose by: React Aria's placement stands (R166).
      if (width === 0) return;
      const rtl = getComputedStyle(target).direction === "rtl";
      const box = target.getBoundingClientRect();
      const view = document.documentElement.clientWidth;
      const side = sideWithRoom(preferred, box, width, TOOLTIP_OFFSET, view, rtl);
      setRoom((now) => (now?.side === side && now.width === width ? now : { side, width }));
    };
    measure();
    // **Words that change while it is open are measured again** (a busy button's hint): what it
    // holds is watched, not its size, which it holds itself.
    if (typeof MutationObserver !== "function") return;
    const watching = new MutationObserver(measure);
    watching.observe(tip, { childList: true, characterData: true, subtree: true });
    return () => watching.disconnect();
  }, [anchor, preferred, measuring]);
  return [own, measuring ? room : null];
}

/** React Aria's placement for a side: the end is R166's. */
const placementOf = (side: TooltipSide): AriaTooltipProps["placement"] =>
  side === "end" ? TOOLTIP_PLACEMENT : side;

/** The width a tooltip holds once measured. */
const heldWidth = (room: Room | null) => (room === null ? undefined : { inlineSize: room.width });

/** A second line under a tooltip's first: the `detail` part. */
export function TooltipDetail({ id, children }: { id?: string; children: Tip }) {
  return (
    <span data-scope="tooltip" data-part="detail" id={id}>
      {children}
    </span>
  );
}

/**
 * **The key that does what the target does** (#2921, N25): the `shortcut` part, after the hint's
 * words, from the key registry (`keys/registry.ts`). It is words of the hint, so a reader hears
 * it where the hint is heard.
 */
export function TooltipShortcut({ keys }: { keys: string | undefined }) {
  if (keys === undefined || keys === "") return null;
  return (
    <kbd data-scope="tooltip" data-part="shortcut">
      {keys}
    </kbd>
  );
}

/**
 * **A target and its tooltip**, for a target that takes React Aria's focusable context itself
 * (the button family). The trigger is always drawn, with or without a hint, so a hint that comes
 * and goes never draws the target afresh and never takes its focus away. A hint that comes while
 * the keyboard is on it is shown, and one that goes is taken down (#4671), as on any target.
 */
export function Tipped({ surface, children }: { surface: ReactNode; children: ReactNode }) {
  const has = surface !== null && surface !== undefined;
  return (
    <TooltipTrigger delay={TOOLTIP_DELAY} closeDelay={TOOLTIP_CLOSE_DELAY} isDisabled={!has}>
      <TippedHint has={has} />
      {children}
      {has ? surface : null}
    </TooltipTrigger>
  );
}

/** What `Tipped` needs inside its trigger: the trigger's state, and its element, which the
 *  button's own focusable context hands the trigger. It draws nothing. */
function TippedHint({ has }: { has: boolean }) {
  const context = useContext(TooltipContext) as { triggerRef?: RefObject<Element | null> } | null;
  useHintThatComes(has, true, context?.triggerRef ?? NO_TARGET);
  return null;
}

const NO_TARGET: RefObject<Element | null> = { current: null };

/** How a target is described while its tooltip says what it says. */
type Heard =
  /** By the tooltip, while it is shown: React Aria's own. */
  | { kind: "tooltip" }
  /** By nothing more: the tooltip says the target's own name or description. */
  | { kind: "named" }
  /** By its second line, while it is shown: an icon-only button's hint under its name. */
  | { kind: "detail"; id: string }
  /** By its reason, always: an unavailable button's, which a screen reader hears at once. */
  | { kind: "reason"; id: string };

/**
 * **A hint that comes while the keyboard is on its target is shown** (#4659): the focus that would
 * have opened it came before it, and no other will. One that goes is taken down, so it is not up
 * again when the next one comes, wherever the keyboard is by then.
 */
function useHintThatComes(has: boolean, focusOpens: boolean, target: RefObject<Element | null>) {
  const state = useContext(TooltipTriggerStateContext);
  const { isFocusVisible } = useFocusVisible();
  const had = useRef(has);
  useEffect(() => {
    if (has === had.current) return;
    had.current = has;
    if (!has) state?.close(true);
    else if (focusOpens && isFocusVisible && target.current?.matches(":focus")) state?.open(true);
  }, [has, focusOpens, isFocusVisible, target, state]);
}

/**
 * The element a hint is on, handed the trigger's focus, hover and description. Words that took
 * no keyboard become a Tab stop (`tabIndex` 0) while they have a hint; an element that says its
 * own place in the Tab order (a roving tab's -1) keeps it. A mark hidden from a screen reader
 * (`aria-hidden`), one inside a control (a row's mark, a tab's), a label and a mark whose hint
 * is its own name take none: the control takes the keyboard, and what the mark means is said.
 *
 * **What a parent hands the tooltip reaches the element** (`handed`, `ref`): a parent that clones
 * its child with its own props (React Aria's `Pressable` making a menu's or a popover's trigger of
 * it, `ui/trigger.tsx`, its press handlers and its ref; the family's `ContextMenu`, its
 * `onContextMenu` and `onKeyDown`) hands them to this, and they are the element's, as they would be
 * if it had no hint.
 *
 * **A disabled `<button>` with a hint keeps the focus** and does nothing (`ui/unavailable.ts`),
 * what its parents handed it included; its reason is its description for good.
 */
function Target({
  has,
  heard,
  pointerOnly: theirs = false,
  opensOnFocus,
  unshown,
  unavailableNow,
  handed,
  handedRef,
  children,
}: {
  has: boolean;
  heard: Heard;
  /** Its hint only repeats its words: the keyboard's focus never opens it. */
  pointerOnly?: boolean;
  opensOnFocus?: () => boolean;
  /** Its hint, heard as its description while no tooltip says it: the focus may not open one. */
  unshown?: string;
  unavailableNow: boolean;
  handed: Record<string, unknown>;
  handedRef: Ref<HTMLElement> | undefined;
  children: ReactElement;
}) {
  const props = children.props as {
    ref?: Ref<HTMLElement>;
    "aria-hidden"?: unknown;
    "aria-describedby"?: string;
  };
  // Whether it is drawn inside a control (a row, a tab), read once it is in the document.
  const [inside, setInside] = useState(false);
  const placed = useCallback((element: HTMLElement | null) => {
    if (element !== null) setInside(element.parentElement?.closest(CONTROLS) != null);
  }, []);
  const own = props.ref;
  const merged = useMemo(
    () => mergeRefs(own ?? null, handedRef ?? null, placed),
    [own, handedRef, placed],
  );
  const ref = useObjectRef<HTMLElement>(merged);
  const { focusableProps } = useFocusable({ isDisabled: !has }, ref);
  const state = useContext(TooltipTriggerStateContext);
  useHintThatComes(has, !theirs, ref);
  // A mark a screen reader does not hear, one inside a control, a label (its field takes the
  // keyboard) and a mark whose hint is its own name or description take no keyboard: what each
  // means is said by what holds it or by itself, and its hint is the pointer's.
  const pointerOnly =
    inside ||
    heard.kind === "named" ||
    children.type === "label" ||
    String(props["aria-hidden"]) === "true";
  // Only words are made a Tab stop: a control takes the keyboard already, and a component (a
  // choice family's radio, a menu's row) keeps the place in the Tab order its own focus gives it.
  const words =
    typeof children.type === "string"
      ? !NATIVELY_FOCUSED.has(children.type)
      : WORDS.has(children.type as object);
  const { tabIndex, onFocus, onBlur, ...rest } = focusableProps;
  // The keyboard's focus opens no tooltip that only repeats what the element says.
  const focusable = theirs
    ? rest
    : {
        ...rest,
        onBlur,
        onFocus: (event: FocusEvent<FocusableElement>) => {
          if (opensOnFocus?.() ?? true) onFocus?.(event);
        },
      };
  const slotted = asSlot(handed, props as Record<string, unknown>);
  const drawn = mergeProps(
    focusable,
    words && !pointerOnly ? { tabIndex } : {},
    unavailableNow ? unavailable(slotted) : slotted,
  );
  const describedBy =
    heard.kind === "reason"
      ? [props["aria-describedby"], heard.id].filter(Boolean).join(" ")
      : heard.kind === "named"
        ? props["aria-describedby"]
        : heard.kind === "detail"
          ? [props["aria-describedby"], state?.isOpen ? heard.id : null]
              .filter(Boolean)
              .join(" ") || undefined
          : (drawn as { "aria-describedby"?: string })["aria-describedby"];
  // `cloneElement` passes JSX's runtime by: the element's part classes are drawn here from the
  // attributes it ends with, its own over its parent's (#4351, `ui/partClasses.ts`).
  return cloneElement(
    children,
    parted({
      ...(children.props as object),
      ...drawn,
      "aria-describedby": describedBy,
      ...(unshown !== undefined && !state?.isOpen ? { "aria-description": unshown } : {}),
      "data-tooltip-target": has ? "" : undefined,
      ref,
    }) as object,
  );
}

/**
 * What a parent hands the element, merged as a slot merges it: its own handler for an event runs
 * first and the parent's after it (a strip's tab keeps the focus it is dragged with before the
 * roving focus moves it), and its own value of anything else wins; class names and styles join.
 */
function asSlot(handed: Record<string, unknown>, own: Record<string, unknown>) {
  const merged: Record<string, unknown> = { ...handed, ...own };
  for (const [key, given] of Object.entries(handed)) {
    const mine = own[key];
    if (/^on[A-Z]/.test(key) && typeof given === "function" && typeof mine === "function")
      merged[key] = (...args: unknown[]) => {
        const result = (mine as (...a: unknown[]) => unknown)(...args);
        (given as (...a: unknown[]) => unknown)(...args);
        return result;
      };
    else if (key === "className" && typeof given === "string" && typeof mine === "string")
      merged[key] = `${given} ${mine}`;
    else if (key === "style" && typeof given === "object" && typeof mine === "object")
      merged[key] = { ...given, ...mine };
    else if (mine === undefined) merged[key] = given;
  }
  return merged;
}

/** The words an element shows, all of them, as one string. */
const textOf = (children: unknown): string =>
  Children.toArray(children as ReactNode)
    .map((one) =>
      typeof one === "string" || typeof one === "number"
        ? String(one)
        : isValidElement(one)
          ? textOf((one.props as { children?: unknown }).children)
          : "",
    )
    .join("");

/** The words an element shows, shallowly: an icon-only button shows none. A part that says it
 *  shows words (`data-shows-words`: a select's value, drawn by a function of what it holds,
 *  `ui/select/Select.tsx`) shows them. */
const showsWords = (children: unknown): boolean =>
  Children.toArray(children as ReactNode).some(
    (one) =>
      typeof one === "string" ||
      typeof one === "number" ||
      (isValidElement(one) &&
        String((one.props as { "aria-hidden"?: unknown })["aria-hidden"]) !== "true" &&
        ((one.props as Record<string, unknown>)["data-shows-words"] !== undefined ||
          showsWords((one.props as { children?: unknown }).children))),
  );

/**
 * **A hint on any element but a family button** (which takes `tooltip`): `tip` shown beside
 * `children`, which must be one element that hands its props and its ref to the DOM. Any other
 * prop, and a ref, go on to that element, so a tooltip can stand where its element stood as a
 * trigger's child (`ui/trigger.tsx`, `ui/menu/ContextMenu.tsx`).
 *
 * **An icon-only `<button>` is its name first** (its `aria-label`), as an `IconButton` is, with
 * the hint as a second line under it, so what the tooltip shows and what a screen reader hears
 * agree.
 */
export function Tooltip({
  tip,
  shortcut,
  opensOnFocus,
  children,
  ref,
  ...handed
}: {
  tip: Tip;
  /** The key that does the same, drawn after the hint's words (#2921). */
  shortcut?: string;
  /** Asked as the keyboard comes to it: whether that opens it, where not every coming is a
   *  person's (a menu's own, onto its first row). Without it, every one does. */
  opensOnFocus?: () => boolean;
  children: ReactElement;
  ref?: Ref<HTMLElement>;
  [prop: string]: unknown;
}) {
  const detailId = useId();
  const reasonId = useId();
  const has = says(tip);
  const only = Children.only(children);
  if (!isValidElement(only)) return only;
  const own = only.props as {
    "aria-label"?: unknown;
    "aria-description"?: unknown;
    disabled?: unknown;
    children?: unknown;
  };
  // A hint that only repeats the element's own words (a name cut short where it is narrow) is
  // the pointer's: the keyboard and a screen reader have those words already.
  const repeats = typeof tip === "string" && tip !== "" && textOf(own.children).includes(tip);
  const named = own["aria-label"] === tip || own["aria-description"] === tip || repeats;
  const button = only.type === "button";
  const label = typeof own["aria-label"] === "string" ? own["aria-label"] : "";
  const iconOnly = button && label !== "" && !showsWords(own.children);
  const unavailableNow = has && button && own.disabled === true;
  const line = iconOnly ? (tip === label ? undefined : tip) : named ? undefined : tip;
  const heard: Heard =
    unavailableNow && says(line)
      ? { kind: "reason", id: reasonId }
      : named || (iconOnly && line === undefined)
        ? { kind: "named" }
        : iconOnly
          ? { kind: "detail", id: detailId }
          : { kind: "tooltip" };
  const keys = <TooltipShortcut keys={shortcut} />;
  const surface = iconOnly ? (
    <TooltipSurface>
      {label}
      {line !== undefined ? (
        <TooltipDetail id={detailId}>
          {line}
          {keys}
        </TooltipDetail>
      ) : (
        keys
      )}
    </TooltipSurface>
  ) : (
    <TooltipSurface>
      {tip}
      {keys}
    </TooltipSurface>
  );
  return (
    <TooltipTrigger delay={TOOLTIP_DELAY} closeDelay={TOOLTIP_CLOSE_DELAY} isDisabled={!has}>
      <Target
        has={has}
        heard={heard}
        pointerOnly={repeats}
        opensOnFocus={opensOnFocus}
        unshown={
          opensOnFocus && heard.kind === "tooltip" && typeof tip === "string" && has
            ? tip
            : undefined
        }
        unavailableNow={unavailableNow}
        handed={handed}
        handedRef={ref}
      >
        {only}
      </Target>
      {has ? surface : null}
      {heard.kind === "reason" ? (
        <span id={reasonId} hidden>
          {line}
        </span>
      ) : null}
    </TooltipTrigger>
  );
}

/** Whether `now` stands anywhere but where `was` does. An anchor not laid out has no place to
 *  have kept. */
const moved = (was: DOMRect, now: DOMRect | undefined): boolean =>
  now === undefined ||
  (now.width === 0 && now.height === 0) ||
  Math.abs(now.left - was.left) >= 1 ||
  Math.abs(now.top - was.top) >= 1;

/**
 * **A tooltip opened by what it stands by, not by a pointer on it**: a menu row's, which shows
 * while the keyboard or the pointer has rested on its row (`ui/menu/MenuTip.tsx`). It stands
 * beside `anchor` as every tooltip does, at the end, or at the start where the end is taken (a
 * submenu opens there). Whoever opens it takes it down.
 *
 * **What takes every tooltip down is heard here**, once for all its drawers, and told to its
 * drawer as `onDismiss`:
 *
 * - the first Esc, which is the tooltip's alone (WCAG 1.4.13, #10929);
 * - a press, anywhere but on the tooltip (#10927);
 * - a scroll that moves its anchor (#10927), heard by React Aria's own listener. The keyboard's
 *   arrival on a row scrolls its list to it and the scroll's event comes a frame later, so one
 *   that left the anchor where the tooltip opened takes nothing down (as a menu's, #3797).
 *
 * **It keeps its own width** (#3328): the side is chosen for the whole tooltip (`side.ts`), and
 * it stands under its anchor where neither side has room, never squeezed against the window's
 * edge.
 */
export function AnchoredTooltip({
  anchor,
  side = "end",
  onDismiss,
  onPointerEnter,
  onPointerLeave,
  tooltipRef,
  children,
}: {
  anchor: RefObject<Element | null>;
  /** The person has dismissed it: its drawer takes it down, at once, and keeps it down until the
   *  pointer rests or the keyboard comes again. */
  onDismiss: () => void;
  /** Its element, which what it describes names (a row's, `ui/list/RowTip.tsx`). */
  tooltipRef?: Ref<HTMLDivElement>;
  /** Beside its anchor, at its end or its start; or `bottom`, under it (over it at the window's
   *  foot), for an anchor across a row a tooltip must never cover (`tipToPointer`, R-339). */
  side?: "end" | "start" | "bottom";
  /** The pointer is on it, or has left it (WCAG 1.4.13, hoverable): its drawer keeps it then. */
  onPointerEnter?: () => void;
  /** Where the pointer went is the event's `relatedTarget` (a row's own tooltip, back to it). */
  onPointerLeave?: (event: PointerEvent<HTMLDivElement>) => void;
  children: Tip;
}) {
  const shown = useProjectShown();
  const beside = side !== "bottom";
  const [own, room] = useRoom(anchor, beside ? side : "end", shown && beside);
  const latest = useRef(onDismiss);
  useLayoutEffect(() => {
    latest.current = onDismiss;
  });
  // **Where its anchor stands once it has settled**, two frames after it opened: until then no
  // scroll is the person's. A list scrolls the row the keyboard came to into view in the frame
  // after its tooltip opened (React Aria's), and that scroll's event starts the frame after that.
  const settled = useRef<DOMRect | null>(null);
  useLayoutEffect(() => {
    if (!shown) return;
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        settled.current = anchor.current?.getBoundingClientRect() ?? null;
      });
    });
    return () => {
      cancelAnimationFrame(frame);
      settled.current = null;
    };
  }, [shown, anchor]);
  // Gone in the event that dismissed it, never a frame after.
  const dismiss = useCallback(() => flushSync(() => latest.current()), []);
  useEffect(() => {
    if (!shown) return;
    const letGo = [onTooltipEscape(dismiss), onTooltipPress(dismiss)];
    return () => letGo.forEach((one) => one());
  }, [shown, dismiss]);
  // Open for as long as it is drawn: whoever draws it takes it down. React Aria asks it to close
  // at once only for a scroll of what holds its anchor; the pointer leaving it asks for no such
  // haste, and is its drawer's to weigh.
  const state = useMemo(
    () => ({
      isOpen: true,
      shouldSkipAnimation: false,
      open: () => {},
      close: (atOnce?: boolean) => {
        const was = settled.current;
        if (atOnce && was && moved(was, anchor.current?.getBoundingClientRect())) dismiss();
      },
    }),
    [anchor, dismiss],
  );
  if (!shown) return null;
  return (
    <TooltipTriggerStateContext.Provider value={state}>
      <AriaTooltip
        ref={mergeRefs(own, tooltipRef)}
        triggerRef={anchor}
        isOpen
        placement={beside ? placementOf(room?.side ?? side) : "bottom"}
        offset={TOOLTIP_OFFSET}
        style={heldWidth(room)}
        data-scope="tooltip"
        data-part="root"
        data-pointer=""
        onPointerEnter={onPointerEnter}
        onPointerLeave={onPointerLeave}
      >
        {children}
      </AriaTooltip>
    </TooltipTriggerStateContext.Provider>
  );
}
