// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { WindowNote } from "../ui/popover/WindowNote";

/**
 * **That Settings waits for what is open over the window** (#10250, spec #9987 story 68): a tab
 * window asked this one for Settings while a dialog, a menu or a list was open here, and it shows
 * once that is closed, however long the person takes. Said while `waiting`, until then, or until
 * the wait is let go.
 *
 * **Kept mounted while nothing waits** (#10262), its status region empty, so a reader announces
 * the line as it arrives ({@link WindowNote}).
 */
export function OpensOnceClosed({ waiting }: { waiting: boolean }) {
  return <WindowNote>{waiting && "Settings opens once this closes."}</WindowNote>;
}
