// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { servedAt } from "./servedForge.js";

/**
 * The scenario's half of the served forge (#9501): its addresses. The
 * spellings it shares with the app and the server are held in `recordedForge.test.ts`, beside
 * the recording's.
 */

describe("the run's served forge", () => {
  it("is controlled under the root's /_fake/", () => {
    expect(servedAt("http://127.0.0.1:9/", "_fake", "ci")).toBe("http://127.0.0.1:9/_fake/ci");
  });

  it("serves a forge's address under its host, as the server reads it", () => {
    expect(servedAt("http://127.0.0.1:9", "api.github.com", "/repos/acme/app/issues")).toBe(
      "http://127.0.0.1:9/api.github.com/repos/acme/app/issues",
    );
  });
});
