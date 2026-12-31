// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { createContext, type ReactNode, useContext, useId, useLayoutEffect, useRef } from "react";
import clsx from "clsx";
import { ChevronLeft } from "lucide-react";
import { Button } from "./ui/button/Button";
import { GettingStuck, type UsageDataScreen, WAY_OUT } from "./ui/gettingStuck";

/**
 * **A page behind one of the welcome's doors** (#1812): Create a project, Get a project from
 * your forge, or Sign in to GitHub or GitLab.
 *
 * It is drawn in the launcher's right pane ({@link Launcher}), with **Back** first and the page's
 * heading after it. The keyboard is put on the heading as the page appears, before paint, so a
 * screen reader says where the person has arrived and Tab goes on from the top of the page;
 * Back hands it to the door that was pressed (`Welcome.tsx`). Back changes nothing, so it is
 * Back and not Cancel (`docs/ui-copy.md`): nothing on these pages has been done until its own
 * act is pressed.
 */
export function DoorPage({
  title,
  className,
  onBack,
  screen,
  done = false,
  children,
}: {
  /** The page's heading: the door's own title, so the person sees they arrived where they
   *  pressed. */
  title: string;
  /** The page's own class beside `welcome-page`, for what only it draws. */
  className?: string;
  /** Comes back to the welcome. A step with nothing behind it to go back to (the guided
   *  steps' harness step, #1817: the project is made) draws no Back. */
  onBack?: () => void;
  /** Its place on Usage data's list of screens (`ui/gettingStuck.ts`): none tells nothing. */
  screen?: UsageDataScreen;
  /** What the page is for is done, so Back leaves nothing unfinished. */
  done?: boolean;
  children: ReactNode;
}) {
  const root = useRef<HTMLElement>(null);
  const id = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    heading.current?.focus();
  }, []);
  return (
    <section className={clsx("welcome-page", className)} aria-labelledby={id} ref={root}>
      <GettingStuck screen={screen} root={root} />
      <header className="welcome-page-head">
        {onBack && (
          <Button
            variant="link"
            onPress={onBack}
            icon={<ChevronLeft />}
            className="welcome-link"
            {...(done ? {} : WAY_OUT)}
          >
            Back
          </Button>
        )}
        {/* `-1`: reached by the page appearing, never by Tab, which goes on to the acts. */}
        <h1 id={id} className="ui-text-title" tabIndex={-1} ref={heading}>
          {title}
        </h1>
      </header>
      {children}
    </section>
  );
}

/**
 * **Where the launcher in sight takes the window's own lines** (#4601): the window hands down the
 * ref its list is drawn into, and the launcher puts that at the top of its page, so a line pushes
 * the page and never the ways in. Null under a launcher that is hidden.
 */
export const WindowLinesAt = createContext<((at: HTMLDivElement | null) => void) | null>(null);

/**
 * **The window with no project in front, as a launcher**: the ways in down its left side, always
 * in sight, and the page they open beside them. The left side stays put while the page scrolls,
 * and the whole of it scrolls as one (`.panes`, #3325).
 */
export function Launcher({ side, children }: { side?: ReactNode; children: ReactNode }) {
  const linesAt = useContext(WindowLinesAt);
  return (
    <section className="welcome" aria-label="purlis">
      <div className="welcome-side">
        <div className="welcome-side-in">
          <p className="welcome-brand ui-text-title">purlis</p>
          {side}
        </div>
      </div>
      <div className="welcome-pane">
        {linesAt && <div className="window-notices-at" ref={linesAt} />}
        {children}
      </div>
    </section>
  );
}
