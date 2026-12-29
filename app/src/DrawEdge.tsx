// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Component, createRef, type ReactNode, type RefObject } from "react";
import { stopsIn } from "./ui/dialog/tabOrder";

/**
 * **An edge that holds an error thrown while a part of the window is drawn** (#10944).
 *
 * The window is one React root, and React takes the whole root down for an error nothing holds:
 * one pane's error left an empty window. This is the one error boundary the window has; what a
 * part says once it has fallen is `PartEdge.tsx`'s, and which parts have an edge is listed there.
 *
 * **What it holds**: an error thrown as the part draws, in its effects and layout effects, and in
 * their clean-up. React hands an error in the clean-up of something taken away to the edge around
 * what is left, never to an edge that went with it: {@link DrawEdgeProps.redraws} is for that.
 *
 * **What it does not**: an error in an event handler, a timer or a promise is no part of drawing,
 * and leaves the part as it was. `windowErrors.ts` hears those on the window, as it did.
 *
 * **It never draws a fallen part again by itself**, so a part that fails at once cannot loop. It
 * does on a press, when it is given something else to show (`resetOn`), and once for `redraws`.
 */
export type Fell = {
  /** What was thrown, in its own words; empty where it has none. */
  reason: string;
  /** Draws the part again, as new. */
  again: () => void;
  /** Puts what is said away, and leaves the part undrawn until it is given something else. */
  putAway: () => void;
  /** For a part with no state of its own to close: drawn again as new, and put away if that
   *  fails at once. */
  close: () => void;
  /** Where the keyboard lands if it was in the part: give it `tabIndex={-1}`. */
  landing: RefObject<HTMLDivElement | null>;
};

export type DrawEdgeProps = {
  children: ReactNode;
  /** What stands in the part's place. */
  fallback: (fell: Fell) => ReactNode;
  /** **What the part shows, by name**: when it changes, a fallen part is drawn again, once. */
  resetOn?: string;
  /**
   * **Draw it again by itself, once for each `resetOn`**, before anything is said: for an edge
   * around parts that come and go. One that fails as it goes costs the others a redraw, not
   * their place, and nothing is said about something that is no longer there.
   */
  redraws?: boolean;
  /** The part is the one the keyboard belongs in, so it lands here though nothing had it. */
  takesKeyboard?: boolean;
};

/** An error not yet told which `resetOn` it fell on: React gives `getDerivedStateFromError` no
 *  props. */
const JUST_NOW = Symbol("just now");

type State = {
  fallen: { error: unknown; on: string | undefined | typeof JUST_NOW } | null;
  away: boolean;
};

/** A part put away by its close is quiet about failing again this soon after, in ms. */
const AT_ONCE = 1000;

export class DrawEdge extends Component<DrawEdgeProps, State> {
  state: State = { fallen: null, away: false };

  /** The `resetOn` it last drew itself again for. */
  private redrawnOn: string | undefined | typeof JUST_NOW = JUST_NOW;
  private closedAt: number | undefined;
  /** What had the keyboard as the part fell, or as what it said was taken away. */
  private had: Element | null = null;
  /** The keyboard was on what the part said, and is owed a place in the part. */
  private owed = false;
  private landing = createRef<HTMLDivElement>();

  static getDerivedStateFromError(error: unknown): Partial<State> {
    return { fallen: { error, on: JUST_NOW } };
  }

  static getDerivedStateFromProps(props: DrawEdgeProps, { fallen }: State): Partial<State> | null {
    if (fallen === null) return null;
    // Told here, not cleared: an error thrown as the part takes a new `resetOn` is that one's, and
    // clearing it would hand the next throw to the edge around this one.
    if (fallen.on === JUST_NOW) return { fallen: { ...fallen, on: props.resetOn } };
    return fallen.on === props.resetOn ? null : { fallen: null, away: false };
  }

  getSnapshotBeforeUpdate(_: DrawEdgeProps, was: State): Element | null {
    return (was.fallen === null) === (this.state.fallen === null) ? null : document.activeElement;
  }

  componentDidUpdate(_: DrawEdgeProps, was: State, had: Element | null) {
    if (had !== null) this.had = had;
    if (was.fallen === null || this.state.fallen !== null || !this.owed) return;
    // After the part's own effects, which may take the keyboard themselves (a terminal does).
    setTimeout(() => {
      if (!this.owed || this.state.fallen !== null) return;
      this.owed = false;
      const place = this.place;
      if (nothingHasTheKeyboard() && place?.isConnected === true) stopsIn(place)[0]?.focus();
    }, 0);
  }

  componentDidCatch(error: unknown) {
    hearing?.(error);
    if (this.closedAt !== undefined && performance.now() - this.closedAt < AT_ONCE) {
      this.setState({ away: true });
      return;
    }
    if (this.props.redraws === true && this.redrawnOn !== this.props.resetOn) {
      this.redrawnOn = this.props.resetOn;
      this.setState({ fallen: null });
      return;
    }
    // Only where it was lost with the part: a person at work elsewhere keeps their place.
    const lost = this.had !== null && this.had !== document.body && !this.had.isConnected;
    this.had = null;
    if (nothingHasTheKeyboard() && (lost || this.owed || this.props.takesKeyboard === true))
      this.landing.current?.focus();
    this.owed = false;
  }

  /** The element the part is drawn in, noted while what it says stands there. */
  private place: HTMLElement | null = null;

  private again = () => {
    const said = this.landing.current;
    this.owed = said?.contains(document.activeElement) === true;
    this.place = said?.parentElement ?? null;
    this.setState({ fallen: null, away: false });
  };

  private putAway = () => this.setState({ away: true });

  private close = () => {
    this.closedAt = performance.now();
    this.setState({ fallen: null, away: false });
  };

  render(): ReactNode {
    const { fallen, away } = this.state;
    if (fallen === null) return this.props.children;
    if (away) return null;
    return this.props.fallback({
      reason: reasonOf(fallen.error),
      again: this.again,
      putAway: this.putAway,
      close: this.close,
      landing: this.landing,
    });
  }
}

function nothingHasTheKeyboard(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}

/** What `error` says, with no full stop of its own. */
function reasonOf(error: unknown): string {
  const said = error instanceof Error ? error.message : typeof error === "string" ? error : "";
  return said.trim().replace(/\.$/, "");
}

/**
 * **Who is told of an error an edge held**: React keeps it from the window's `error` event, so
 * `windowErrors.ts` hears it here. Set by it, and not imported from it, so the dialog family,
 * which the phone's page draws too, brings none of the app's commands with it.
 */
let hearing: ((error: unknown) => void) | undefined;

/** Hears every error an edge holds, until the answer is called. */
export function hearDrawErrors(hear: (error: unknown) => void): () => void {
  hearing = hear;
  return () => {
    if (hearing === hear) hearing = undefined;
  };
}
