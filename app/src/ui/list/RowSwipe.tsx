// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A row's actions, by a swipe and in its menu** (#10100, the phone design's "Gestures"): a
 * finger that slides a row sideways shows the action on that side under it, and letting go past
 * its point runs it; a long press opens the row's menu. **Every action a swipe runs is in the
 * row's menu**, which the family makes from the same list, so a keyboard (Shift+F10, the menu
 * key), a screen reader and a mouse (a right-click) reach each one: a swipe is never the only
 * way, as a drag never is (`drag.ts`).
 *
 * - **Only a finger swipes** (`pointerType` touch): a mouse drags a row out (`useRowDrag`) and
 *   selects words, and its right-click is the menu.
 * - **A slide that is more down than across is the list's scroll**, and the row lets it go; the
 *   row asks the browser for the vertical pan alone (`touch-action: pan-y`, `list.css`).
 * - **What a swipe or a long press ends in is not also a press**: the list's `onAction` does not
 *   run for that row as the finger lifts (`ListSwiped`).
 * - **Nothing is drawn at rest.** The action's ground stands under the row's words only while a
 *   finger moves it, kept from a reader (the menu is what a reader hears).
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type HTMLAttributes,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { Menu, MenuItem, MenuWords } from "../menu/Menu";

/** **How an action is drawn**: the accent's fill, or the danger colour for an act that takes
 *  something away. */
export const ROW_ACTION_VARIANTS = ["default", "danger"] as const;
export type RowActionVariant = (typeof ROW_ACTION_VARIANTS)[number];

/** **Which side a swipe shows an action on**: `end` as the finger slides toward the start (left,
 *  in a left-to-right page), `start` as it slides toward the end. */
export const ROW_SWIPE_SIDES = ["start", "end"] as const;
export type RowSwipeSide = (typeof ROW_SWIPE_SIDES)[number];

/** **One of a row's actions**: in its menu always, and on one side of a swipe where `swipe`
 *  names it. */
export interface RowAction {
  id: string;
  /** Its words, in the menu and on the swipe's ground. */
  label: string;
  /** Its mark beside its words on the swipe's ground. */
  icon?: ReactNode;
  variant?: RowActionVariant;
  /** The side of a swipe it is on, if any: one action a side, the first that names it. */
  swipe?: RowSwipeSide;
  onAction: () => void;
}

/** **How far a finger has to carry a row** for the action to run, as a share of its width. */
export const SWIPE_POINT = 0.4;
/** **How far a finger moves before the row decides** whether it is a swipe or a scroll, in px. */
const SLOP = 10;
/** **How long a still finger is held** before the row's menu opens, in ms. */
export const LONG_PRESS = 500;

/**
 * **The rows whose next action a swipe or a long press has taken**, by key, which the list's
 * `onAction` passes over once (`List`). Kept a moment and no longer, so a press that never comes
 * leaves nothing behind.
 */
export const ListSwiped = createContext<Set<string>>(new Set());

/** The row's menu, made from its actions, in their order, named as the row is. */
export function actionsMenu(actions: readonly RowAction[], name: string | undefined) {
  return () => (
    <Menu
      aria-label={name ?? "Actions"}
      onAction={(key) => actions.find((one) => one.id === String(key))?.onAction()}
    >
      {actions.map((one) => (
        <MenuItem
          key={one.id}
          id={one.id}
          textValue={one.label}
          variant={one.variant === "danger" ? "danger" : "default"}
        >
          <MenuWords said={one.label} />
        </MenuItem>
      ))}
    </Menu>
  );
}

/** **A finger on a row**, from its first touch. */
interface Moving {
  id: number;
  x: number;
  y: number;
  /** Decided: a swipe; or a scroll, which the row lets go. */
  as?: "swipe" | "scroll";
  /** The row's width and direction, read as the swipe is decided. */
  width?: number;
  rtl?: boolean;
}

/** **Where a finger has carried a row**: how far, the side whose action shows, and whether it is
 *  past its point. */
interface Carried {
  dx: number;
  side: RowSwipeSide;
  armed: boolean;
}

/** **What a row's swipe hands the row**: its handlers and attributes, the length its words are
 *  carried by, and the action's ground while a finger carries it. */
export interface RowSwiped {
  handlers: Partial<
    Pick<HTMLAttributes<HTMLElement>, `onPointer${"Down" | "Move" | "Up" | "Cancel"}`>
  > & {
    "data-swipes"?: string;
    "data-swiping"?: string;
  };
  style: CSSProperties | undefined;
  drawn: ReactNode;
}

/** A row with no actions a swipe runs. */
const NO_SWIPE: RowSwiped = { handlers: {}, style: undefined, drawn: null };

/**
 * **A row's swipe and long press** (#10100): the handlers that go on the row, and what the row
 * draws inside it while a finger carries it. A row with no actions is handed nothing.
 */
export function useRowSwipe(
  actions: readonly RowAction[] | undefined,
  key: string | undefined,
): RowSwiped {
  const swiped = useContext(ListSwiped);
  const [carried, setCarried] = useState<Carried | null>(null);
  const moving = useRef<Moving | null>(null);
  const pressing = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const stopPressing = useCallback(() => {
    clearTimeout(pressing.current);
    pressing.current = undefined;
  }, []);
  useEffect(() => stopPressing, [stopPressing]);
  /** The press the finger's lift makes is the swipe's or the menu's, not the row's. Only that
   *  press: the mark goes after a moment, and at once with any key, so a key's press still runs. */
  const notAPress = useCallback(() => {
    if (key === undefined) return;
    swiped.add(key);
    const clear = () => {
      swiped.delete(key);
      window.removeEventListener("keydown", clear, true);
    };
    window.addEventListener("keydown", clear, true);
    setTimeout(clear, LONG_PRESS);
  }, [key, swiped]);
  if (actions === undefined || actions.length === 0) return NO_SWIPE;
  const onSide = (side: RowSwipeSide) => actions.find((one) => one.swipe === side);

  const onPointerDown = (event: ReactPointerEvent<HTMLElement>) => {
    if (event.pointerType !== "touch" || moving.current !== null) return;
    moving.current = { id: event.pointerId, x: event.clientX, y: event.clientY };
    const row = event.currentTarget;
    const at = { x: event.clientX, y: event.clientY };
    stopPressing();
    pressing.current = setTimeout(() => {
      pressing.current = undefined;
      if (moving.current?.as !== undefined) return;
      moving.current = null;
      notAPress();
      // The menu a right-click there would open, at the finger.
      row.dispatchEvent(
        new globalThis.MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: at.x,
          clientY: at.y,
        }),
      );
    }, LONG_PRESS);
  };
  const onPointerMove = (event: ReactPointerEvent<HTMLElement>) => {
    const one = moving.current;
    if (one === null || one.id !== event.pointerId) return;
    const across = event.clientX - one.x;
    const down = event.clientY - one.y;
    if (one.as === undefined) {
      if (Math.abs(across) > SLOP && Math.abs(across) > Math.abs(down)) {
        const row = event.currentTarget;
        one.as = "swipe";
        one.width = row.getBoundingClientRect().width;
        one.rtl = getComputedStyle(row).direction === "rtl";
        stopPressing();
        // The row keeps the finger however far it goes; a pointer already gone is let be.
        try {
          row.setPointerCapture(event.pointerId);
        } catch {
          // `NotFoundError`: no such pointer is down any more.
        }
      } else if (Math.abs(down) > SLOP) {
        one.as = "scroll";
        stopPressing();
      }
    }
    if (one.as !== "swipe") return;
    // Carried toward the end, the row shows the action at its start, and the other way about; a
    // side with no action does not move.
    const side: RowSwipeSide = (one.rtl === true ? -across : across) > 0 ? "start" : "end";
    const dx = onSide(side) === undefined ? 0 : across;
    setCarried(
      dx === 0 ? null : { dx, side, armed: Math.abs(dx) >= (one.width ?? 0) * SWIPE_POINT },
    );
  };
  const onPointerUp = (event: ReactPointerEvent<HTMLElement>) => {
    const one = moving.current;
    if (one === null || one.id !== event.pointerId) return;
    moving.current = null;
    stopPressing();
    if (one.as !== "swipe") return;
    notAPress();
    const done = carried;
    setCarried(null);
    if (done?.armed === true) onSide(done.side)?.onAction();
  };
  const onPointerCancel = (event: ReactPointerEvent<HTMLElement>) => {
    if (moving.current?.id !== event.pointerId) return;
    moving.current = null;
    stopPressing();
    setCarried(null);
  };

  const action = carried === null ? undefined : onSide(carried.side);
  return {
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp,
      onPointerCancel,
      "data-swipes": "",
      "data-swiping": carried === null ? undefined : "",
    },
    style: carried === null ? undefined : ({ "--row-swipe": `${carried.dx}px` } as CSSProperties),
    drawn:
      carried === null || action === undefined ? null : (
        <span
          aria-hidden="true"
          data-scope="list"
          data-part="swipe"
          data-side={carried.side}
          data-variant={action.variant ?? "default"}
          data-armed={carried.armed ? "" : undefined}
        >
          {action.icon}
          <span data-scope="list" data-part="swipe-label">
            {action.label}
          </span>
        </span>
      ),
  };
}
