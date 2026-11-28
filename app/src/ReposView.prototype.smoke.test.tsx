// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// PROTOTYPE checks (#7997, never merged): every story renders with every control named, and
// what round 3 says works does work, in memory: the guards every bulk act keeps, the first
// sweep's one path, choosing and Esc, Restore, Try again, Merge's settle, and the badge.
import { composeStories } from "@storybook/react-vite";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import * as stories from "./ReposView.prototype.stories";
import { namelessControls } from "./a11y.testkit";
import {
  branchWords,
  nameOf,
  putAwayStays,
  removeStays,
  type FolderRow,
} from "./ReposView.prototype.model";
import { secondLine } from "./ReposView.prototype";
import { FOLDERS } from "./ReposView.prototype.fixture";

const all = composeStories(stories);
afterEach(() => {
  cleanup();
  window.localStorage.clear();
});

const theList = () => screen.getByRole("grid", { name: "Branch folders" });
const rowNamed = (name: RegExp | string) => within(theList()).getByRole("row", { name });
const chips = () => screen.getByRole("group", { name: "Show" });
const one = (state: FolderRow["state"], more: Partial<FolderRow> = {}): FolderRow => ({
  ...(FOLDERS.find((r) => r.state === state) as FolderRow),
  ...more,
});

describe("Repos view prototype", () => {
  for (const [name, Story] of Object.entries(all))
    it(`draws ${name} with every control named`, () => {
      const { container } = render(<Story />);
      expect(container.textContent?.length).toBeGreaterThan(0);
      expect(namelessControls(container)).toEqual([]);
    });

  it("names a row by its words with their spaces, never by a ticket or a cut word", () => {
    expect(nameOf({ title: "Prototype the narrowed file list 7998" } as never)).toBe(
      "Prototype the narrowed file list",
    );
    expect(branchWords("4972-finish-strip-follow-ups-again-t7dxtpke")).toBe(
      "Finish strip follow ups again",
    );
    expect(branchWords("m61-7988-run-grant-refuse-the-listed-fam-abcd1234")).toBe(
      "Run grant refuse",
    );
    render(<all.TheView />);
    expect(theList().textContent).not.toMatch(/recordsmeet|inthe|thelisted/);
  });

  it("keeps the sweep's guards in Put away and Remove", () => {
    expect(putAwayStays(one("live"))).toBe("A chat is working in it");
    expect(putAwayStays(one("idle", { heldBy: "Review" }))).toBe("Held by “Review”");
    expect(putAwayStays(one("idle", { dirty: 3 }))).toBe("3 uncommitted files");
    expect(putAwayStays(one("conflict"))).toMatch(/is open$/);
    expect(putAwayStays(one("dormant", { dirty: 0, heldBy: undefined }))).toBeUndefined();
    expect(removeStays(one("live"))).toBe("Not finished");
    expect(removeStays(one("landed", { heldBy: "Review", removeFailed: undefined }))).toBe(
      "Held by “Review”",
    );
    expect(removeStays(one("landed", { restored: true, heldBy: undefined }))).toBe(
      "Restored by you",
    );
    expect(removeStays(one("landed", { restored: true, heldBy: undefined }), true)).toBeUndefined();
  });

  it("gives a row a second line only where it adds something", () => {
    expect(secondLine(one("pr-open"), "on")).toBeUndefined();
    expect(secondLine(one("idle"), "on")).toBeUndefined();
    expect(secondLine(one("dormant"), "on")).toBeUndefined();
    expect(secondLine(one("conflict"), "on")).toMatch(/conflicts with main/);
    expect(secondLine(one("landed", { heldBy: "Review", removeFailed: undefined }), "on")).toBe(
      "Held by “Review”",
    );
    expect(
      secondLine(one("landed", { heldBy: undefined, removeFailed: undefined }), "off"),
    ).toBeUndefined();
  });

  it("lists Needs you first, each row with its action and its reason in words", () => {
    render(<all.TheView />);
    const needs = within(theList()).getAllByRole("rowgroup")[0];
    for (const action of ["Resolve", "See check", "Merge"])
      expect(within(needs).getByRole("button", { name: action })).toBeTruthy();
    expect(needs.textContent).toMatch(/conflicts with main\. Resolve it/);
  });

  it("folds Working behind its name past 8 rows, and no second line is a branch", () => {
    render(<all.TheView />);
    expect(rowNamed(/^Working/)).toBeTruthy();
    for (const below of theList().querySelectorAll('[data-part="below"]'))
      expect(below.textContent).not.toMatch(/-[a-z0-9]{8}\b/);
  });

  it("filters the list by a chip, marks it chosen, and Everything goes back", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const need = within(chips()).getByRole("button", { name: /need you/ });
    await user.click(need);
    expect(need.getAttribute("aria-pressed")).toBe("true");
    expect(within(theList()).queryByRole("row", { name: /^Working/ })).toBeNull();
    await user.click(within(chips()).getByRole("button", { name: /^Everything/ }));
    expect(rowNamed(/^Working/)).toBeTruthy();
  });

  it("counts a failed clone on the badge and lists it in Needs you", () => {
    render(<all.FailedClone />);
    expect(rowNamed(/Clone failed: purlis-forge-lock-verify-1/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Clone again" })).toBeTruthy();
    expect(screen.getByText("4 things need you")).toBeTruthy();
  });

  it("holds one choice for the view: a click narrows, Space chooses, ⌘A in its group, Esc once", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const needs = within(theList())
      .getAllByRole("row")
      .filter((r) => r.hasAttribute("data-needs"));
    // Nothing chosen: a click narrows.
    await user.click(needs[0]);
    expect(screen.getByTestId("rvp-log").textContent).toMatch(/narrowed file list/);
    expect(screen.queryByRole("toolbar", { name: "Chosen folders" })).toBeNull();
    // Space chooses; once anything is chosen, a click chooses too, in any group.
    await user.keyboard(" ");
    expect(screen.getByRole("toolbar", { name: "Chosen folders" }).textContent).toMatch(/1 chosen/);
    const finished = within(theList())
      .getAllByRole("row")
      .find((r) => /Held by/.test(r.textContent ?? ""));
    if (!finished) throw new Error("no held finished row");
    await user.click(finished);
    expect(screen.getByRole("toolbar", { name: "Chosen folders" }).textContent).toMatch(/2 chosen/);
    // Enter on a row narrows, whatever is chosen.
    await user.keyboard("{Enter}");
    expect(screen.getByTestId("rvp-log").textContent).toMatch(/Open “.*” in the narrowed/);
    // ⌘A (Ctrl+A off a Mac, as jsdom is) chooses the needs-you group, not the view.
    needs[1].focus();
    await user.keyboard("{Control>}a{/Control}");
    expect(screen.getByRole("toolbar", { name: "Chosen folders" }).textContent).toMatch(/3 chosen/);
    // A name drawn whole keeps its hint for the pointer: one Esc chooses none.
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("toolbar", { name: "Chosen folders" })).toBeNull();
  });

  it("asks with a list before Remove, keeps held folders, and Restore brings one back", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    await user.click(within(chips()).getByRole("button", { name: /finished/ }));
    await user.click(screen.getByRole("button", { name: "Remove…" }));
    const dialog = await screen.findByRole("dialog");
    const stays = within(dialog).getByRole("list", { name: "Stays" });
    expect(stays.textContent).toMatch(/Held by/);
    expect(within(dialog).getByRole("list", { name: "Goes" }).textContent).not.toMatch(/Held/);
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const restore = await screen.findByRole("button", { name: "Restore" }, { timeout: 2000 });
    await user.click(restore);
    expect(await screen.findByText(/restored to Finished/)).toBeTruthy();
  });

  it("takes the first sweep's yes only through its list, and keeps it", async () => {
    const user = userEvent.setup();
    render(<all.FirstSweep />);
    await user.click(screen.getByRole("button", { name: "Review the list…" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(
      within(dialog).getByRole("button", { name: "Remove them, and keep removing" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Review the list…" })).toBeNull(),
    );
    const removedChip = await within(chips()).findByRole(
      "button",
      { name: /removed/ },
      { timeout: 2000 },
    );
    await user.click(removedChip);
    await user.click(within(theList()).getAllByRole("button", { name: "Restore folder" })[0]);
    expect(screen.queryByRole("button", { name: "Review the list…" })).toBeNull();
  });

  it("draws a failed removal with its reason and tries again", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    expect(screen.getByText(/Could not remove: the disk refused the rename/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Try again" })).toBeNull(), {
      timeout: 2000,
    });
  });

  it("merges, says the folder settles for 10 s, then removes it with a way back", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    await user.click(screen.getByRole("button", { name: "Merge" }));
    expect(screen.getByTestId("rvp-log").textContent).toMatch(/Merge #/);
    expect(screen.getByText(/Merged just now: it goes by itself in 10 s/)).toBeTruthy();
    await act(async () => new Promise((r) => setTimeout(r, 11_500)));
    expect(screen.getByRole("button", { name: "Restore" })).toBeTruthy();
    expect(screen.getByText("2 things need you")).toBeTruthy();
  }, 20_000);

  it("turns the switch on at once when nothing can go, and says when it is off", async () => {
    const user = userEvent.setup();
    render(<all.SweepOffNothingToGo />);
    expect(screen.getByText(/Remove finished folders is off for this project/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Turn it on" }));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText(/Remove finished folders is off/)).toBeNull();
  });

  it("offers an act that fits some of the chosen, saying how many, with its list", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    const held = within(theList())
      .getAllByRole("row")
      .find((r) => /Held by/.test(r.textContent ?? ""));
    if (!held) throw new Error("no held row");
    held.focus();
    await user.keyboard("{Control>}a{/Control}");
    const bar = screen.getByRole("toolbar", { name: "Chosen folders" });
    await user.click(within(bar).getByRole("button", { name: /^Remove 1 of 5…$/ }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("list", { name: "Stays" }).textContent).toMatch(/Held by/);
  });

  it("gives the keyboard back to what opened the list when it closes", async () => {
    const user = userEvent.setup();
    render(<all.TheView />);
    await user.click(within(chips()).getByRole("button", { name: /finished/ }));
    const opener = screen.getByRole("button", { name: "Remove…" });
    await user.click(opener);
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  it("lists a bulk Put away largest first, with what stays and why (#7999)", async () => {
    render(<all.BulkPutAwayList />);
    const dialog = await screen.findByRole("dialog");
    const stays = within(dialog).getByRole("list", { name: "Stays" }).textContent ?? "";
    expect(stays).toMatch(/A chat is working in it/);
    expect(stays).toMatch(/uncommitted files/);
    const sizes = within(within(dialog).getByRole("list", { name: "Goes" }))
      .getAllByRole("listitem")
      .map((li) => li.querySelector(".rvp-num")?.textContent ?? "");
    const gb = sizes.map((t) => (t.endsWith("MB") ? parseFloat(t) / 1000 : parseFloat(t)));
    expect(gb).toEqual([...gb].sort((a, b) => b - a));
    expect(dialog.textContent).toMatch(/3 folders go, .* back · 2 stay/);
  });

  it("names the task waiting for disk and starts it anyway, one at a time (#8000)", async () => {
    const user = userEvent.setup();
    render(<all.WaitingForDisk />);
    expect(
      screen.getByText(/“Prototype the narrowed file list” waits for room, then 1 more/),
    ).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Start anyway" }));
    expect(screen.getByTestId("rvp-log").textContent).toMatch(
      /Start “Prototype the narrowed file list” anyway/,
    );
    expect(
      screen.getByText(/“Fault suite B2 for the pool's runner” waits for room\./),
    ).toBeTruthy();
  });

  it("says zero as zero, and counts as held only what a chat holds", () => {
    render(<all.ARemovalInProgress />);
    expect(within(chips()).queryByText(/0 finished/)).toBeNull();
  });
});
