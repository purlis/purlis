// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Story files skipped in WebKit alone, each until its issue is fixed.** Chromium still runs
 * them in every cell. An entry is a debt with a ticket, never a way to make a run green: the pull
 * request that fixes the issue removes it.
 */
import { beforeEach } from "vitest";
import { server } from "vitest/browser";

/** The story files skipped in WebKit, from `app/`, each with the issue that says why. */
const SKIPPED_IN_WEBKIT: Readonly<Record<string, number>> = {
  // Each story runs past its 15 s before its first step: drawing its 170 rows takes about
  // 14 s in WebKit (#8435).
  "src/ui/list/ChosenToConfirm.stories.tsx": 8435,
};

beforeEach((context) => {
  if (server.browser !== "webkit") return;
  const file = context.task.file.filepath;
  for (const [skipped, issue] of Object.entries(SKIPPED_IN_WEBKIT))
    if (file.endsWith(`/${skipped}`)) context.skip(`skipped in WebKit until #${issue} is fixed`);
});
