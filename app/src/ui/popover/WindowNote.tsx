// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

/**
 * **A line about what is open over the window** (#10250), at the window's foot, on the popover
 * family's surface: over a modal dialog and its scrim, and read though the dialog keeps a reader
 * from the rest of the window.
 *
 * **Not React Aria's `Popover`**, whose newest one takes Esc and a press outside from the menu or
 * dialog under it: this line is about that one, which stays the person's to close. It takes no
 * keyboard and no press, and its owner says when it is up.
 *
 * **Announced** (#10262): a reader such as VoiceOver on WebKit often says nothing of a live
 * region that arrives with its text already in it. So the status region is put in the document
 * empty, and the line, on its surface, arrives in it a moment later, as React Aria's announcer
 * fills the region it makes.
 */
export function WindowNote({ children }: { children: ReactNode }) {
  const [filled, setFilled] = useState(false);
  useEffect(() => {
    const later = setTimeout(() => setFilled(true), FILLED_AFTER_MS);
    return () => clearTimeout(later);
  }, []);
  return createPortal(
    // A modal dialog hides from a reader what is added outside it, but for this.
    <div role="status" data-react-aria-top-layer="true">
      {filled && (
        <div data-scope="popover" data-part="root" data-variant="popover" data-at="foot">
          {children}
        </div>
      )}
    </div>,
    document.body,
  );
}

/** How long the status region is in the document, empty, before the line arrives in it: React
 *  Aria's announcer waits as long between making its region and filling it. */
const FILLED_AFTER_MS = 100;
