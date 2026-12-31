// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, type ReactNode } from "react";

/**
 * **Text a dialog holds to be read**, longer than the dialog may be (#10707): the dialog's body
 * scrolls it, and is its stop of the keyboard's (`ui/dialog/ScrollBox.tsx`).
 *
 * Where it takes the place of what the dialog showed (`arrives`), it takes the keyboard too, so it
 * is announced by the dialog's title and the arrows scroll it from there, and it is read from its
 * start wherever the dialog had scrolled.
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
  useEffect(() => {
    if (!arrives) return;
    here.current?.focus();
    // jsdom has no layout, and no such method.
    here.current?.scrollIntoView?.({ block: "start" });
  }, [arrives]);
  return (
    <div
      ref={here}
      {...(arrives && { role: "group", "aria-label": title, tabIndex: -1 })}
      className="reading-pane"
    >
      {children}
    </div>
  );
}
