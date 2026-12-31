// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { heldAfter } from "./layoutFile.fixtures";

/**
 * **The fixture holds the file as the core would** (#9988): the tests that read what a change
 * kept are only as true as it is, so each rule of `purlis_core::windowprefs::write_layout` it
 * models is pinned here, beside the core's own test of the same rule.
 */
describe("the layout file after a window's writes", () => {
  it("never takes the dismissals from a patch, even sent as null", () => {
    const file = { version: 2, regions: [], dismissed: { "/p": ["c"] } };
    expect(heldAfter(file, [{ version: 2, dismissed: null }]).dismissed).toEqual({ "/p": ["c"] });
    expect(heldAfter(file, [{ version: 2, dismissed: {} }]).dismissed).toEqual({ "/p": ["c"] });
  });

  it("starts a file not in force from the default, keeping its dismissals and projects", () => {
    const projects = { "/p": { explorer: { closed: ["files"] } } };
    for (const file of [
      { version: 9, regions: [], rail: "auto", dismissed: { "/p": ["c"] }, projects },
      { version: 2, rail: "auto", dismissed: { "/p": ["c"] }, projects },
    ])
      expect(heldAfter(file, [{ version: 2, notices: "expanded" }])).toEqual({
        version: 2,
        regions: [],
        dismissed: { "/p": ["c"] },
        projects,
        notices: "expanded",
      });
  });
});
