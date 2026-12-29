// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { PRIVACY } from "virtual:purlis-privacy";
import { ReadingPane } from "./ReadingPane";
import { ReleaseNotes } from "./ReleaseNotes";
import { Dialog } from "./ui/dialog/Dialog";

/** What the notice is called wherever it is opened, and the title of the dialog it is read in. */
export const PRIVACY_NOTICE = "Privacy notice";

/** The button that opens it. */
export const READ_PRIVACY_NOTICE = "Read the privacy notice…";

/** What follows the file's title, which its place draws: before it is a comment for its editors. */
const TEXT = PRIVACY.split(/^# .+$/m)
  .slice(1)
  .join("");

/**
 * **The privacy notice** (#10707, spec #10702): `PRIVACY.md`, the repository's one text of it,
 * compiled into the window. So it is read offline, and is the text this build was made for.
 *
 * Drawn alone inside a dialog that already asks something (the question about Usage data), and
 * by {@link PrivacyNoticeDialog} over a page.
 */
export function PrivacyNotice() {
  return <ReleaseNotes markdown={TEXT} />;
}

/** The notice over a page, such as Settings. Never opened from a dialog. */
export function PrivacyNoticeDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog
      title={PRIVACY_NOTICE}
      onClose={onClose}
      initialFocus="dialog"
      cancel={{ children: "Close" }}
    >
      <ReadingPane title={PRIVACY_NOTICE}>
        <PrivacyNotice />
      </ReadingPane>
    </Dialog>
  );
}
