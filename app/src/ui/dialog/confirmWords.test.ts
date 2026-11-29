// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  ALREADY_FINISHED,
  BRANCH_DELETED,
  BRANCH_KEPT,
  CHANGED,
  CHANGED_SAID,
  GOES,
  NOT_FINISHED,
  NOT_MEASURED_YET,
  NOTHING_GOES,
  SIZE_UNKNOWN,
  STAYS,
  WAITING,
  goesInOrder,
  moreSaid,
  sizeWords,
  summarySaid,
  type FolderSize,
  type Going,
} from "./confirmWords";

const GB = 1e9;
const NOW = Date.parse("2026-11-29T12:00:00Z");
const SECONDS = NOW / 1000;

const known = (total: number, stale = false, measuredAt = SECONDS - 60): FolderSize => ({
  state: "known",
  total,
  measured_at: measuredAt,
  stale,
});

const going = (id: string, size: FolderSize): Going => ({
  id,
  name: id,
  repo: "purlis",
  branch: "kept",
  size,
});

describe("the confirm list's summary (R-361, R-420, R-634)", () => {
  it("says how many go, what comes back and how many stay", () => {
    expect(summarySaid({ goes: 4, stays: 1, bytes: 28 * GB, unmeasured: 0 })).toBe(
      "4 folders go, 28.0 GB back · 1 stays",
    );
  });

  it("agrees with one folder going and with more than one staying", () => {
    expect(summarySaid({ goes: 1, stays: 2, bytes: 3 * GB, unmeasured: 0 })).toBe(
      "1 folder goes, 3.0 GB back · 2 stay",
    );
    expect(summarySaid({ goes: 2, stays: 1, bytes: 3 * GB, unmeasured: 0 })).toBe(
      "2 folders go, 3.0 GB back · 1 stays",
    );
  });

  it("draws no stays part when nothing stays", () => {
    expect(summarySaid({ goes: 12, stays: 0, bytes: 41 * GB, unmeasured: 0 })).toBe(
      "12 folders go, 41.0 GB back",
    );
  });

  it("draws only the stays part when nothing goes", () => {
    expect(summarySaid({ goes: 0, stays: 2, bytes: 0, unmeasured: 0 })).toBe("2 stay");
    expect(summarySaid({ goes: 0, stays: 1, bytes: 0, unmeasured: 0 })).toBe("1 stays");
  });

  it("claims no figure at all while none of what goes is measured", () => {
    expect(summarySaid({ goes: 2, stays: 1, bytes: 0, unmeasured: 2 })).toBe(
      "2 folders go · 2 not measured · 1 stays",
    );
    expect(summarySaid({ goes: 1, stays: 0, bytes: 0, unmeasured: 1 })).toBe(
      "1 folder goes · 1 not measured",
    );
  });

  it("claims no more than it measured while sizes are not measured", () => {
    expect(summarySaid({ goes: 5, stays: 1, bytes: 3 * GB, unmeasured: 2 })).toBe(
      "5 folders go, at least 3.0 GB back · 2 not measured · 1 stays",
    );
    expect(summarySaid({ goes: 2, stays: 0, bytes: 3 * GB, unmeasured: 1 })).toBe(
      "2 folders go, at least 3.0 GB back · 1 not measured",
    );
  });
});

describe("the line under a list's seventh item (R-362, R-420)", () => {
  it("counts what is below the box", () => {
    expect(moreSaid(35)).toBe("35 more: scroll the list");
    expect(moreSaid(1)).toBe("1 more: scroll the list");
  });
});

describe("the order of what goes (R-361, R-585)", () => {
  it("is largest first, with sizes not known last in the order they were given", () => {
    const list = [
      going("small", known(1 * GB)),
      going("unmeasured", { state: "not_measured" }),
      going("large", known(9 * GB)),
      going("failed", { state: "failed", why: "du could not read it" }),
      going("middle", known(4 * GB, true)),
    ];
    expect(goesInOrder(list).map((one) => one.id)).toEqual([
      "large",
      "middle",
      "small",
      "unmeasured",
      "failed",
    ]);
  });
});

describe("a size slot's words (R-585)", () => {
  const now = new Date(NOW);

  it("is a quiet dash named Not measured yet before it is measured", () => {
    expect(sizeWords({ state: "not_measured" }, now)).toEqual({
      shown: "—",
      name: "Not measured yet",
    });
  });

  it("says Size unknown with the cause as its tooltip", () => {
    expect(sizeWords({ state: "failed", why: "du could not read it" }, now)).toEqual({
      shown: "Size unknown",
      tip: "du could not read it",
    });
  });

  it("is the du figure alone for a known size", () => {
    expect(sizeWords(known(12.4 * GB), now)).toEqual({ shown: "12.4 GB" });
  });

  it("keeps a stale size's number and says when it was measured", () => {
    expect(sizeWords(known(12.4 * GB, true, SECONDS - 2 * 3600), now)).toEqual({
      shown: "12.4 GB",
      tip: "Measured 2 hours ago",
      description: "Measured 2 hours ago",
    });
    expect(sizeWords(known(12.4 * GB, true, SECONDS - 30), now)).toEqual({
      shown: "12.4 GB",
      tip: "Measured just now",
      description: "Measured just now",
    });
  });
});

/**
 * **`the_confirm_list_s_words_are_the_copy_table_s`** (R-420): each word the list draws of its
 * own is spec.md's Window copy row for it, word for word, as that table writes it; the counted
 * rows are held above, at 1 and at 2 (R-634).
 */
describe("the confirm list's words (R-420)", () => {
  it.each([
    [GOES, "Goes"],
    [STAYS, "Stays"],
    [BRANCH_DELETED, "branch deleted"],
    [BRANCH_KEPT, "branch kept"],
    [NOT_FINISHED, "Not finished"],
    [ALREADY_FINISHED, "Already finished"],
    [CHANGED, "Changed"],
    [CHANGED_SAID, "This changed since the list opened."],
    [NOTHING_GOES, "Nothing in this list can go."],
    [WAITING, "Waiting for the answer."],
    [NOT_MEASURED_YET, "Not measured yet"],
    [SIZE_UNKNOWN, "Size unknown"],
  ])("draws %j as the copy table's %j", (drawn, row) => {
    expect(drawn).toBe(row);
  });
});
