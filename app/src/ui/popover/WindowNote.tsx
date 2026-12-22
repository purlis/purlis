// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { ReactNode } from "react";
import { createPortal } from "react-dom";

/**
 * **A line about what is open over the window** (#10250), at the window's foot, on the popover
 * family's surface: over a modal dialog and its scrim, and read though the dialog keeps a reader
 * from the rest of the window.
 *
 * **Not React Aria's `Popover`**, whose newest one takes Esc and a press outside from the menu or
 * dialog under it: this line is about that one, which stays the person's to close. It takes no
 * keyboard and no press, and its owner says when it is up.
 */
export function WindowNote({ children }: { children: ReactNode }) {
  return createPortal(
    <div
      data-scope="popover"
      data-part="root"
      data-variant="popover"
      data-at="foot"
      // A modal dialog hides from a reader what is added outside it, but for this.
      data-react-aria-top-layer="true"
    >
      <div role="status">{children}</div>
    </div>,
    document.body,
  );
}
