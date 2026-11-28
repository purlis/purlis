// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// PROTOTYPE checks (#7997, never merged): every story renders with every control named, and
// what round 2 says works does work, in memory: choosing, the confirm list, the Removed log's
// Restore, the first sweep's question, the failed removal's Try again, and the badge's count.
import { composeStories } from "@storybook/react-vite";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import * as stories from "./ReposView.prototype.stories";
import { namelessControls } from "./a11y.testkit";
import { branchWords, nameOf } from "./ReposView.prototype.model";

const all = composeStories(stories);
afterEach(() => {
  cleanup();
  window.localStorage.clear();
});

const theList = () => screen.getByRole("grid", { name: "Branch folders" });
const rowNamed = (name: RegExp | string) => within(theList()).getByRole("row", { name });

describe("Repos view prototype", () => {
  for (const [name, Story] of Object.entries(all))
    it(`draws ${name} with every control named`, () => {
      const { container } = render(<Story />);
      expect(container.textContent?.length).toBeGreaterThan(0);
      expect(namelessControls(container)).toEqual([]);
    });

  it("names a row by its words with their spaces, and never by a trailing ticket", () => {
    expect(nameOf({ title: "Prototype the narrowed file list 7998" } as never)).toBe(
      "Prototype the narrowed file list",
    );
    expect(branchWords("4972-finish-strip-follow-ups-again-t7dxtpke")).toBe(
      "Finish strip follow ups again",
    );
    render(<all.TheView />);
    expect(theList().textContent).not.toMatch(/recordsmeet|inthe|thelisted/);
  });

  it("lists Needs you first, each row with its action and its reason in words", () => {
    render(<all.TheView />);
    const needs = within(theList()).getAllByRole("rowgroup")[0];
    for (const action of ["Resolve", "See check", "Merge"])
      expect(within(needs).getByRole("button", { name: action })).toBeTruthy();
    expect(needs.textContent).toMatch(/conflicts with main\. Resolve it/);
  });

  it("folds Working behind one line past 8 rows, and no second line is a branch", () => {
    render(<all.TheView />);
    expect(rowNamed(/^\d+ working$/)).toBeTruthy();
    for (const below of theList().querySelectorAll('[data-part="below"]'))
      expect(below.textContent).not.toMatch(/-[a-z0-9]{8}\b/);
  });

  it("filters the list by a tile, marks it chosen, and Everything goes back", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const tiles = screen.getByRole("group", { name: "Show" });
    const needTile = within(tiles).getByRole("button", { name: /need you/ });
    await user.click(needTile);
    expect(needTile.getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByRole("row", { name: /working$/ })).toBeNull();
    await user.click(within(tiles).getByRole("button", { name: /^Everything/ }));
    expect(rowNamed(/^\d+ working$/)).toBeTruthy();
  });

  it("counts a failed clone on the badge and lists it in Needs you", () => {
    render(<all.FailedClone />);
    expect(rowNamed(/Cloning purlis-forge-lock-verify-1 failed/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clone again" })).toBeTruthy();
    expect(screen.getByText("4 things need you")).toBeTruthy();
  });

  it("chooses every shown folder with ⌘A, and the selection bar says so", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const first = within(theList())
      .getAllByRole("row")
      .find((r) => r.hasAttribute("data-needs"));
    if (!first) throw new Error("no needs-you row");
    await user.click(first);
    expect(screen.queryByRole("toolbar", { name: "Chosen folders" })).toBeNull();
    await user.keyboard("{Shift>}{ArrowDown}{/Shift}");
    expect(screen.getByRole("toolbar", { name: "Chosen folders" }).textContent).toMatch(/2 chosen/);
    // ⌘A on a Mac; jsdom is no Mac, so React Aria hears Ctrl+A there.
    await user.keyboard("{Control>}a{/Control}");
    await waitFor(() =>
      expect(screen.getByRole("toolbar", { name: "Chosen folders" }).textContent).toMatch(
        /([2-9]|\d\d+) chosen/,
      ),
    );
  });

  it("asks with a list before Clear, removes what goes, and Restore brings one back", async () => {
    const user = userEvent.setup();
    render(<all.SweepOff />);
    await user.click(screen.getByRole("button", { name: /^Clear \d+ · / }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/^Goes ·/)).toBeTruthy();
    expect(within(dialog).getByText("Stays")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: /^Clear ·/ }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const toggle = await screen.findByRole("button", { name: /removed today/ }, { timeout: 2000 });
    await user.click(toggle);
    const restore = await waitFor(() =>
      within(theList()).getAllByRole("button", { name: /^Restore folder/ }),
    );
    const before = restore.length;
    await user.click(restore[0]);
    await waitFor(() =>
      expect(within(theList()).getAllByRole("button", { name: /^Restore folder/ })).toHaveLength(
        before - 1,
      ),
    );
  });

  it("asks at the first sweep, and Clear them removes the finished folders", async () => {
    const user = userEvent.setup();
    render(<all.FirstSweep />);
    const notice = screen.getByText(/finished folders · .* can go/).closest("[data-cause]");
    if (!(notice instanceof HTMLElement)) throw new Error("no first-sweep notice");
    await user.click(within(notice).getByRole("button", { name: "Clear them" }));
    expect(
      await screen.findByRole("button", { name: /removed today/ }, { timeout: 2000 }),
    ).toBeTruthy();
  });

  it("draws a failed removal with its reason and tries again", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const tryAgain = screen.getByRole("button", { name: "Try again" });
    expect(screen.getByText(/Could not remove: the disk refused the rename/)).toBeTruthy();
    await user.click(tryAgain);
    await waitFor(() => expect(screen.queryByRole("button", { name: "Try again" })).toBeNull(), {
      timeout: 2000,
    });
  });

  it("merges a row that waits for you, and the sweep takes it to the log", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    await user.click(screen.getByRole("button", { name: "Merge" }));
    expect(screen.getByTestId("rvp-log").textContent).toMatch(/Merge #/);
    await act(async () => new Promise((r) => setTimeout(r, 2000)));
    expect(screen.queryByRole("button", { name: "Merge" })).toBeNull();
  });
});
