// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useRef } from "react";
import { AnchoredPopover } from "../ui/popover/Popover";

/**
 * **That Settings waits for what is open over the window** (#10250, spec #9987 story 68): a tab
 * window asked this one for Settings while a dialog, a menu or a list was open here, and it shows
 * once that is closed, however long the person takes. Said at the window's foot, over a dialog and
 * its scrim, and to a reader the dialog keeps from the rest of the window. It takes no keyboard and
 * no press, and goes as Settings shows or the wait is let go.
 */
export function OpensOnceClosed({ waits }: { waits: boolean }) {
  const foot = useRef<HTMLSpanElement>(null);
  return (
    <>
      <span
        ref={foot}
        aria-hidden="true"
        style={{ position: "fixed", insetBlockEnd: 0, insetInlineStart: "50%" }}
      />
      <AnchoredPopover
        triggerRef={foot}
        isOpen={waits}
        side="top"
        align="center"
        offset={16}
        // A modal dialog hides from a reader what is added outside it, but for this.
        data-react-aria-top-layer="true"
      >
        <div role="status">Settings opens once this closes.</div>
      </AnchoredPopover>
    </>
  );
}
