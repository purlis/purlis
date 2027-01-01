// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, type ReactNode } from "react";
import { useBodyStop } from "./ui/dialog/Dialog";

/**
 * **Text a dialog holds to be read**, longer than the dialog may be (#10707): the stop that scrolls
 * the dialog's body, named by the dialog's title, so the arrows scroll it and Tab finds it again.
 * It is no stop while all of it is in sight (`useBodyStop`).
 *
 * Where it takes the place of what the dialog showed (`arrives`), it takes the keyboard too, so it
 * is announced, and it is read from its start wherever the dialog had scrolled.
 */
export function ReadingPane({
  title,
  arrives = false,
  children,
}: {
  title: string;
  arrives?: boolean;
  children: ReactNode;
}) {
  const here = useRef<HTMLDivElement>(null);
  const stop = useBodyStop();
  useEffect(() => {
    if (!arrives) return;
    here.current?.focus();
    // jsdom has no layout, and no such method.
    here.current?.scrollIntoView?.({ block: "start" });
  }, [arrives]);
  return (
    <div
      ref={here}
      role="group"
      aria-label={title}
      tabIndex={-1}
      {...stop}
      className="reading-pane"
    >
      {children}
    </div>
  );
}
