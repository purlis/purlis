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
 * **The keyboard goes to Show it again where it was in what broke**, and stays anywhere else: what
 * had it goes with the part, and it would fall to the body. From there it goes back into the part.
 *
 * What throws in an event handler or a promise unmounts nothing, and never comes here.
 */
export class DrawingBoundary extends Component<
  {
    /** What is drawn inside, by name: once it is another thing, that is drawn, not the error. */
    of: string;
    /** `at` is where the keyboard goes: Show it again's button. */
    instead: (again: () => void, at: Ref<HTMLButtonElement>) => ReactNode;
    /** Draws the children afresh once for each `of`, unpressed. For a boundary around several
     *  parts, one of which may be taken away: what that one throws as it goes is caught here, past
     *  its own boundary, and the parts that stay are fine. */
    redraws?: boolean;
    children: ReactNode;
  },
  { broke: object | undefined }
> {
  state: { broke: object | undefined } = { broke: undefined };
  private at = createRef<HTMLButtonElement>();
  /** The last commit drew the part afresh, and took the keyboard's Show it again away. */
  private pressed = false;
  /** The `of` the children were last drawn afresh for, unpressed. Forgotten as `of` changes, so the
   *  same one later has its own; only what is around the boundary changes `of`, never a redraw. */
  private redrawn: string | undefined;
  /** What stood around Show it again as it went with the keyboard, nearest first: the keyboard goes
   *  back into the nearest that is still there. */
  private around: HTMLElement[] = [];

  static getDerivedStateFromError() {
    // A new object each time, so a part that breaks as it is shown again is told from one that
    // is still broken.
    return { broke: {} };
  }

  componentDidCatch(error: unknown) {
    reportCaughtError(error);
    if (this.props.redraws !== true || this.redrawn === this.props.of) return;
    this.redrawn = this.props.of;
    this.again();
  }

  /** What has the keyboard, before the commit takes anything away. */
  getSnapshotBeforeUpdate() {
    return document.activeElement;
  }

  componentDidUpdate(
    was: { of: string },
    { broke: before }: { broke: object | undefined },
    had: Element | null,
  ) {
    const { broke } = this.state;
    if (was.of !== this.props.of) this.redrawn = undefined;
    const taken = had !== null && !had.isConnected;
    // What breaks in an effect breaks a commit after Show it again went, from the body.
    const fell = this.pressed && document.activeElement === document.body;
    if (broke !== undefined && broke !== before && (taken || fell)) this.at.current?.focus();
    this.pressed = before !== undefined && broke === undefined && taken;
    // After the commit, never while drawing: an error cleared in the draw that caught it would be
    // thrown again, past this boundary.
    if (broke !== undefined && was.of !== this.props.of) this.again();
    if (before !== undefined && broke === undefined) this.backIn();
  }

  /** After the part's own effects, which may take the keyboard themselves (a terminal does). */
  private backIn() {
    const { around } = this;
    this.around = [];
    if (around.length === 0) return;
    setTimeout(() => {
      const place = around.find((one) => one.isConnected);
      if (place !== undefined && document.activeElement === document.body && !this.state.broke)
        stopsIn(place)[0]?.focus();
    }, 0);
  }

  again = () => {
    this.around = [];
    const button = this.at.current;
    if (button !== null && button === document.activeElement)
      for (let up = button.parentElement; up && up !== document.body; up = up.parentElement)
        this.around.push(up);
    this.setState({ broke: undefined });
  };

  render() {
    return this.state.broke === undefined
      ? this.props.children
      : this.props.instead(this.again, this.at);
  }
}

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
  // A split inside the tab's own: the panes beside it are still there.
  part: {
    headline: "Part of this tab hit an error",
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
  at,
  also,
}: {
  what: keyof typeof SAID;
  onAgain: () => void;
  /** Show it again's button, for the keyboard. */
  at?: Ref<HTMLButtonElement>;
  /** Another way out, already drawn: a pane's close. */
  also?: ReactNode;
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
          <Button ref={at} variant="primary" onPress={onAgain}>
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
      instead={(again, at) => (
        <div className="window">
          <main className="body">
            <div className="panes">
              <DrawingBroke
                what="window"
                onAgain={again}
                at={at}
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
