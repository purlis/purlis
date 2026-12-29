// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **Has this page watched from outside** before its file's first story (`stuck.ts`, #10979). */
import { beforeAll } from "vitest";
import { commands, server } from "vitest/browser";
import { cellInTest } from "./matrix";

beforeAll(async () => {
  if (server.browser !== "chromium") return;
  const { watchPage } = commands as unknown as { watchPage: (cell: string) => Promise<void> };
  await watchPage(cellInTest()?.name ?? "no cell");
});
