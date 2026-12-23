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
 * keyboard and no press, and its owner says when it is up: the line is drawn while there is one
 * (`children`), and nothing is drawn without it.
 *
 * **Mounted for as long as its owner is, empty while there is no line** (#10262): a reader such as
 * VoiceOver on WebKit often says nothing of a live region that arrives with its text already in
 * it, so the status region is always in the document, and the line is said as it fills it.
 */
export function WindowNote({ children }: { children?: ReactNode }) {
  const said = children !== undefined && children !== null && children !== false;
  return createPortal(
    // A modal dialog hides from a reader what is added outside it, but for this.
    <div role="status" data-react-aria-top-layer="true">
      {said && (
        <div data-scope="popover" data-part="root" data-variant="popover" data-at="foot">
          {children}
        </div>
      )}
    </div>,
    document.body,
  );
}
