// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Component, type ReactNode } from "react";
import { MonitorX } from "lucide-react";
import { Button } from "./ui/button/Button";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { reportCaughtError } from "./windowErrors";

/**
 * **A drawing error takes down what it is in, and no more** (#10944). React unmounts everything up
 * to the nearest boundary when a part throws as it is drawn or in one of its effects, and with
 * none that is the whole window. One stands around each pane and each split of a tab
 * (`LayoutPanes`), and one around the window (`main.tsx`) for an error anywhere else.
 *
 * In the place of what threw it draws `instead`, whose `again` mounts the children afresh. The
 * error is handed to the core as one nobody caught is (`windowErrors.ts`): React does not send a
 * caught one to the window's `error` event.
 *
 * What throws in an event handler or a promise unmounts nothing, and never comes here.
 */
export class DrawingBoundary extends Component<
  {
    /** What is drawn inside, by name: once it is another thing, that is drawn, not the error. */
    of: string;
    instead: (again: () => void) => ReactNode;
    children: ReactNode;
  },
  { broke: boolean }
> {
  state = { broke: false };

  static getDerivedStateFromError() {
    return { broke: true };
  }

  componentDidCatch(error: unknown) {
    reportCaughtError(error);
  }

  // After the commit, never while drawing: an error cleared in the draw that caught it would be
  // thrown again, past this boundary.
  componentDidUpdate(was: { of: string }) {
    if (this.state.broke && was.of !== this.props.of) this.again();
  }

  again = () => this.setState({ broke: false });

  render() {
    return this.state.broke ? this.props.instead(this.again) : this.props.children;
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
}: {
  what: keyof typeof SAID;
  onAgain: () => void;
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
          <Button variant="primary" onPress={onAgain}>
            Show it again
          </Button>
          {also}
        </>
      }
    />
  );
}

/** **The window, inside the last boundary there is** (#10944): an error in no pane and no split
 *  (the strip, the sidebar, a dialog) leaves this in the window, never an empty one. */
export function WindowBoundary({ children }: { children: ReactNode }) {
  return (
    <DrawingBoundary
      of="window"
      instead={(again) => (
        <div className="window">
          <main className="body">
            <div className="panes">
              <DrawingBroke what="window" onAgain={again} />
            </div>
          </main>
        </div>
      )}
    >
      {children}
    </DrawingBoundary>
  );
}
