// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { mintStartId } from "./startId";

describe("a Start's id", () => {
  it("has the shape the core parses, and is new each time", () => {
    const one = mintStartId();
    expect(one).toMatch(/^[0-9ABCDEFGHJKMNPQRSTVWXYZ]{26}$/);
    expect(mintStartId()).not.toBe(one);
  });
});
