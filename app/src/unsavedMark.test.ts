// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { unsavedMark } from "./unsavedMark";

describe("a project's mark for what isn't saved", () => {
  const files = { blocked: false, says: "3 files to save" };

  it("is none with nothing unsaved", () => {
    expect(unsavedMark(undefined, false)).toBeUndefined();
  });

  it("says uncommitted files, with the Saving tab's words as its tooltip", () => {
    expect(unsavedMark(files, false)).toEqual({
      blocked: false,
      says: "3 files to save",
      words: "uncommitted files",
    });
  });

  it("says a settings draft not saved", () => {
    expect(unsavedMark(undefined, true)).toEqual({
      blocked: false,
      says: "A settings draft not saved",
      words: "a settings draft not saved",
    });
  });

  it("says both, the draft after the files", () => {
    expect(unsavedMark(files, true)).toEqual({
      blocked: false,
      says: "3 files to save · a settings draft not saved",
      words: "uncommitted files and a settings draft not saved",
    });
  });

  it("keeps a blocked save's words and colour beside a draft", () => {
    expect(unsavedMark({ blocked: true, says: "Blocked" }, true)).toEqual({
      blocked: true,
      says: "Blocked · a settings draft not saved",
      words: "saving is blocked and a settings draft not saved",
    });
  });
});
