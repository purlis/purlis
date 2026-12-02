// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { NarrowingStage, aNarrowingCore, fileOf, foldersOf } from "./narrowing.testkit";

/**
 * **A narrow and a widen each ask the core a fixed number of times** (R-559, N1 #8178; design
 * §12, C35; ADR 0086 2026-11-27's row W2): counted by command on the 2-folder fixture and on the
 * 168-folder one, the same exact count on both, and a widen after a narrow asks for no tree the
 * window already holds. Counts, not timings, the same on every machine.
 *
 * A count that goes up is a regression. One that goes down: lower it here, and say why.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

/** What one narrow asks, by command: the branch's files and what it changed, how far it is from
 *  its base (asked again once what it changed is read, `useAheadBehind`), the watches on its
 *  refs and its folder, and the record told. */
const A_NARROW = {
  branch_ahead_behind: 2,
  branch_status: 1,
  branch_tree: 1,
  branch_watch: 1,
  files_watch: 1,
  window_focus: 1,
};
/** What one widen asks: the watches let go of the branch, the record told, and no tree read
 *  again, since the whole workspace's was held while it was narrowed. */
const A_WIDEN = { branch_watch: 1, files_watch: 1, window_focus: 1 };

/** The asks made between two counts, by command, leaving out those that are zero. */
function between(before: Map<string, number>, after: Map<string, number>) {
  return Object.fromEntries(
    [...after]
      .map(([cmd, n]) => [cmd, n - (before.get(cmd) ?? 0)] as const)
      .filter(([, n]) => n > 0)
      .sort(([a], [b]) => a.localeCompare(b)),
  );
}

/** Narrows to the first folder of `folders` and widens again, counting each. */
async function narrowAndWiden(folders: number) {
  const core = aNarrowingCore();
  render(<NarrowingStage model={foldersOf(folders)} sidebar="files" />);
  const side = () => within(screen.getByRole("region", { name: "Sidebar" }));
  const repos = within(
    within(screen.getByRole("region", { name: "Panel" })).getByRole("treegrid", {
      name: "Repos and branches",
    }),
  );
  // The workspace's own folder is read once, and the record told nothing yet but what it holds.
  await side().findByRole("row", { name: /^workspace\.md/ });
  await waitFor(() => expect(core.asked("window_focus")).toBe(1));
  const opened = core.asks();

  await userEvent.click(await repos.findByRole("row", { name: /^folder-000 in / }));
  await side().findByRole("row", { name: new RegExp(`^${fileOf("purlis", "folder-000-0000")}`) });
  await waitFor(() => expect(core.asked("window_focus")).toBe(2));
  // Each of a narrow's asks landed: any that came later would be counted in the widen's.
  await waitFor(() => expect(between(opened, core.asks())).toEqual(A_NARROW));
  const narrowedAt = core.asks();

  await userEvent.click(repos.getByRole("row", { name: /^smart-ide/ }));
  await side().findByRole("treegrid", { name: "Files of smart-ide" });
  await waitFor(() => expect(core.asked("window_focus")).toBe(3));
  const widenedAt = core.asks();

  return {
    narrow: between(opened, narrowedAt),
    widen: between(narrowedAt, widenedAt),
    workspaceTrees: widenedAt.get("workspace_tree") ?? 0,
    treesAtOpen: opened.get("workspace_tree") ?? 0,
  };
}

describe("narrowing's asks (R-559, W2)", () => {
  it("narrowing_asks_a_fixed_number_of_times", async () => {
    const two = await narrowAndWiden(2);
    cleanup();
    clearMocks();
    const many = await narrowAndWiden(168);

    expect(two.narrow).toEqual(A_NARROW);
    expect(many.narrow).toEqual(A_NARROW);
    expect(two.widen).toEqual(A_WIDEN);
    expect(many.widen).toEqual(A_WIDEN);
    // Widening reads no tree it already holds: the workspace's own folder, read as it opened,
    // and not again; nor its closed repos' counts.
    expect(many.workspaceTrees).toBe(many.treesAtOpen);
    expect(many.widen).not.toHaveProperty("workspace_tree");
    expect(many.widen).not.toHaveProperty("repos_changed");
  });
});
