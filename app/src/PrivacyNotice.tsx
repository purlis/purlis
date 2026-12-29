// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { PRIVACY } from "virtual:purlis-privacy";
import { ReleaseNotes } from "./ReleaseNotes";
import { Dialog } from "./ui/dialog/Dialog";

/** What the notice is called wherever it is opened, and the title of the dialog it is read in. */
export const PRIVACY_NOTICE = "Privacy notice";

/** The file's words, without the comment for whoever edits it and the title its place draws. */
const TEXT = PRIVACY.replace(/<!--[\s\S]*?-->/g, "").replace(/^# .+$/m, "");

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
      <PrivacyNotice />
    </Dialog>
  );
}
