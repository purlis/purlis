// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// [DEBUG-10979] Arms the probe on this page before its first story.
import { beforeAll } from "vitest";
import { commands, server } from "vitest/browser";
import { cellInTest } from "./matrix";

beforeAll(async () => {
  if (server.browser !== "chromium") return;
  const probe = commands as unknown as { arm: (cell: string) => Promise<void> };
  await probe.arm(cellInTest()?.name ?? "no cell");
});
