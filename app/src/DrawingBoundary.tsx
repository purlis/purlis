// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Component, createRef, type ReactNode, type Ref } from "react";
import { MonitorX } from "lucide-react";
import { Button } from "./ui/button/Button";
import { stopsIn } from "./ui/dialog/tabOrder";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { reportCaughtError } from "./windowErrors";

/**
 * **A drawing error takes down what it is in, and no more** (#10944). React unmounts everything up
 * to the nearest boundary when a part throws as it is drawn or in one of its effects, and with
 * none that is the whole window. One stands around each pane and each split of a tab
 * (`LayoutPanes`), each side view (`RegionFrame`), each dialog (`DialogEdges.tsx`), a Settings page
 * and Settings (`settings/`) and each project (`App`), and one around the window (`main.tsx`) for
 * an error anywhere else. `edges.guard.test.tsx` fails on a pane or a view drawn outside one.
 *
 * In the place of what threw it draws `instead`, whose `again` mounts the children afresh. The
 * error is handed to the core as one nobody caught is (`windowErrors.ts`): React does not send a
 * caught one to the window's `error` event.
 *
 * **The keyboard** goes to `landing`, the way on, only where it was lost with what broke, and from
 * there back into what is drawn afresh.
 *
 * What throws in an event handler or a promise unmounts nothing, and never comes here:
 * `windowErrors.ts` hears it on the window.
 */
export class DrawingBoundary extends Component<
  {
    /** What is drawn inside, by name: once it is another thing, that is drawn, not the error. */
    of: string;
    instead: (again: () => void, landing: Ref<HTMLButtonElement>) => ReactNode;
    /** Draws the children afresh once for each `of`, unpressed. For a boundary around several
     *  parts, one of which may be taken away: what that one throws as it goes is caught here, past
     *  its own boundary, and the parts that stay are fine. */
    redraws?: boolean;
    children: ReactNode;
  },
  { broke: boolean }
> {
  state = { broke: false };

  static getDerivedStateFromError() {
    return { broke: true };
  }

  /** The way on, in what `instead` draws. */
  private landing = createRef<HTMLButtonElement>();
  /** The `of` the children were last drawn afresh for, unpressed. */
  private redrawn: string | undefined;
  /** What had the keyboard as the children, or what stood in their place, were taken away. */
  private had: Element | null = null;
  /** What stood around the way on as it was pressed, nearest first: the keyboard goes back into
   *  the nearest that is still there. */
  private around: HTMLElement[] = [];

  getSnapshotBeforeUpdate(_: unknown, was: { broke: boolean }): Element | null {
    return was.broke === this.state.broke ? null : document.activeElement;
  }

  componentDidCatch(error: unknown) {
    reportCaughtError(error);
    if (this.props.redraws === true && this.redrawn !== this.props.of) {
      this.redrawn = this.props.of;
      this.setState({ broke: false });
      return;
    }
    // A person at work elsewhere keeps their place.
    const lost = this.had !== null && this.had !== document.body && !this.had.isConnected;
    this.had = null;
    if (nothingHasTheKeyboard() && (lost || this.around.length > 0)) this.landing.current?.focus();
    this.around = [];
  }

  // After the commit, never while drawing: an error cleared in the draw that caught it would be
  // thrown again, past this boundary.
  componentDidUpdate(was: { of: string }, before: { broke: boolean }, had: Element | null) {
    if (had !== null) this.had = had;
    if (this.state.broke && was.of !== this.props.of) this.again();
    if (!before.broke || this.state.broke || this.around.length === 0) return;
    // After the children's own effects, which may take the keyboard themselves (a terminal does).
    setTimeout(() => {
      const place = this.around.find((one) => one.isConnected);
      this.around = [];
      if (place !== undefined && nothingHasTheKeyboard()) stopsIn(place)[0]?.focus();
    }, 0);
  }

  again = () => {
    const pressed = this.landing.current;
    this.around = [];
    if (pressed !== null && pressed === document.activeElement)
      for (
        let at = pressed.parentElement;
        at !== null && at !== document.body;
        at = at.parentElement
      )
        this.around.push(at);
    this.setState({ broke: false });
  };

  render() {
    return this.state.broke ? this.props.instead(this.again, this.landing) : this.props.children;
  }
}

const nothingHasTheKeyboard = () =>
  document.activeElement === null || document.activeElement === document.body;

/** What broke, and what each says: the claim, then what goes on without it. */
const SAID = {
  pane: {
    headline: "This pane hit an error",
    body: "purlis could not draw it. What runs in it goes on.",
  },
  split: {
    headline: "This tab's split hit an error",
    body: "purlis could not draw its panes. What runs in them goes on.",
  },
  view: {
    headline: "This view hit an error",
    body: "purlis could not draw it. The rest of the window goes on.",
  },
  page: {
    headline: "This page hit an error",
    body: "purlis could not draw it. The other Settings pages go on.",
  },
  settings: {
    headline: "Settings hit an error",
    body: "purlis could not draw it. Your chats go on.",
  },
  project: {
    headline: "This project hit an error",
    body: "purlis could not draw it. Its chats go on.",
  },
  window: {
    headline: "This window hit an error",
    body: "purlis could not draw it. Your chats go on.",
  },
} as const;

/** **What stands in the place of a part that broke**: what happened, and Show it again. */
export function DrawingBroke({
  what,
  onAgain,
  also,
  landing,
}: {
  what: keyof typeof SAID;
  onAgain: () => void;
  /** Another way out, already drawn: a pane's close. */
  also?: ReactNode;
  /** The boundary's own, for the keyboard. */
  landing?: Ref<HTMLButtonElement>;
}) {
  return (
    <EmptyState
      mark={MonitorX}
      headline={SAID[what].headline}
      body={SAID[what].body}
      role="status"
      testid="drawing-broke"
      action={
        <>
          <Button ref={landing} variant="primary" onPress={onAgain}>
            Show it again
          </Button>
          {also}
        </>
      }
    />
  );
}

/** **The window, inside the last boundary there is** (#10944): an error in no pane and no split
 *  (the strip, the sidebar, a dialog) leaves this in the window, never an empty one. Where Show it again
 *  meets the same error, Reload window starts the page anew; the chats are the session host's. */
export function WindowBoundary({
  children,
  reload = () => window.location.reload(),
}: {
  children: ReactNode;
  reload?: () => void;
}) {
  return (
    <DrawingBoundary
      of="window"
      instead={(again, landing) => (
        <div className="window">
          <main className="body">
            <div className="panes">
              <DrawingBroke
                what="window"
                onAgain={again}
                landing={landing}
                also={<Button onPress={reload}>Reload window</Button>}
              />
            </div>
          </main>
        </div>
      )}
    >
      {children}
    </DrawingBoundary>
  );
}
