// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The narrowed head's words** (N2.1 #8179; design UI.6, UI.8; R-380, R-438, R-439, R-440's later
 * part), word for word from the spec's Window copy rows.
 */
import { describe, expect, it } from "vitest";
import { chatCountSaid, factsSaid, onlySaid, titleNamed } from "./headWords";

describe("the narrowed head's words", () => {
  it("the_chat_count_says_in_this_folder_for_a_repos_own_folder", () => {
    expect(chatCountSaid(2, "branch")).toBe("2 chats in this branch");
    expect(chatCountSaid(1, "branch")).toBe("1 chat in this branch");
    expect(chatCountSaid(2, "folder")).toBe("2 chats in this folder");
    expect(chatCountSaid(1, "folder")).toBe("1 chat in this folder");
    // None draws no count (its room is kept by the head).
    expect(chatCountSaid(0, "branch")).toBeUndefined();
    expect(chatCountSaid(0, "folder")).toBeUndefined();
  });

  it("line_two_reads_the_repo_its_counts_and_changes", () => {
    expect(
      factsSaid({
        repo: "purlis",
        kind: "branch",
        apart: { ahead: 3, behind: 1, base: "main" },
        changes: 2,
      }),
    ).toBe("purlis · ↑3 ↓1 · 2 changes");
    expect(
      factsSaid({
        repo: "purlis",
        kind: "branch",
        apart: { ahead: 0, behind: 0, base: "main" },
        changes: 1,
      }),
    ).toBe("purlis · ↑0 ↓0 · 1 change");
    // A repo's own folder reads "on main", with no counts apart.
    expect(factsSaid({ repo: "purlis", kind: "folder", on: "main", changes: 0 })).toBe(
      "purlis · on main · 0 changes",
    );
    // A count past the core's cap is that many or more; exactly the cap is said as it is (#1152).
    expect(
      factsSaid({
        repo: "purlis",
        kind: "branch",
        apart: { ahead: 10_001, behind: 10_000, base: "main" },
      }),
    ).toBe("purlis · ↑10,000+ ↓10,000");
    // A branch with no base recorded says so, rather than a count.
    expect(
      factsSaid({ repo: "purlis", kind: "branch", apart: { ahead: 0, behind: 0, base: null } }),
    ).toBe("purlis · No base recorded");
    // What is not read yet is left out, never guessed.
    expect(factsSaid({ repo: "purlis", kind: "branch" })).toBe("purlis");
  });

  it("the sidebar title reads Only <name> and is named with its repo (R-438)", () => {
    expect(onlySaid("narrow the explorer")).toBe("Only narrow the explorer");
    expect(titleNamed("narrow the explorer", "purlis")).toBe(
      "Explorer: only narrow the explorer, purlis",
    );
    // A repo's own folder is named by its repo, which is said once.
    expect(titleNamed("purlis", "purlis")).toBe("Explorer: only purlis");
  });
});
