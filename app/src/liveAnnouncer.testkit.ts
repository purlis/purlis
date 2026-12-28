// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { destroyAnnouncer } from "react-aria/private/live-announcer/LiveAnnouncer";

/**
 * The region React Aria's live announcer holds in the page while it lives. The phone's own
 * region (`phone/Announced.tsx`) carries the same mark inside its app, so this one is known by
 * its place: straight under the body.
 */
const region = () =>
  globalThis.document?.querySelector("body > div[data-live-announcer]") ?? undefined;

/**
 * **Ends React Aria's live announcer** (#10916). There is one per page, and its first
 * announcement waits 100 ms on a timer that asks for `document`: one that outlived its file's
 * environment threw there, and failed a run whose every test had passed. Once the announcer is
 * ended, that timer finds nobody to announce, and does nothing.
 */
export function endAnnouncer() {
  // A test that emptied the body took the region with it, and the announcer can't end without
  // it (`removeChild` throws). Its timer does nothing either, once it is out of the page.
  if (region()) destroyAnnouncer();
}

/** Fails the file whose announcer is alive once its tests are over, and ends the announcer. */
export function noAnnouncerOutlivesItsFile() {
  const left = region();
  if (!left) return;
  const said = JSON.stringify(left.textContent);
  endAnnouncer();
  throw new Error(
    `React Aria's live announcer was started after this file's last test (it holds ${said}), ` +
      "and its timer would run once the document is gone (#10916). Unmount what each test drew " +
      "before the test ends (`cleanup()`), and wait for the work it started.",
  );
}
