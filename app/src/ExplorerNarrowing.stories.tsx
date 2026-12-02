// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **One narrowing value per workspace** (N1 #8178; design UI.6, UI.9; R-376, R-377, R-378's later
 * part, R-456, R-458): the prototype's `NP:` stories written again on the real Explorer, each over
 * the typed `ReposModel` fixture (`narrowing.testkit.tsx`) and with one fixed outcome. Until X1
 * mounts the Repos view, they narrow through `narrow` on the real Explorer: its Repos part, in the
 * Panel, picks; its Files part, in the sidebar, lists what is narrowed to.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks } from "@tauri-apps/api/mocks";
import { expect, fn, screen, userEvent, waitFor, within } from "storybook/test";
import {
  CUT,
  NarrowingStage,
  aNarrowingCore,
  fileOf,
  twoWorkspaces,
} from "./narrowing.testkit";
import {
  atTwiceTheText,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  untilFocused,
} from "./stories.testkit";

/** The stand-in core of the story running now, for its play to read what was asked. */
let core: ReturnType<typeof aNarrowingCore> | undefined;

const meta = {
  component: NarrowingStage,
  args: { model: twoWorkspaces(), sidebar: "files", onNarrow: fn() },
  beforeEach: () => {
    core = aNarrowingCore();
    return () => {
      core = undefined;
      clearMocks();
    };
  },
} satisfies Meta<typeof NarrowingStage>;

export default meta;
type Story = StoryObj<typeof meta>;
type Canvas = HTMLElement;

const X = { workspace: "smart-ide", repo: "purlis", piece: "narrow-the-explorer-0000" };
const Y = { workspace: "smart-ide", repo: "purlis", piece: "repos-view-rows-0000" };

const sidebar = (canvas: Canvas) => within(canvas).queryByRole("region", { name: "Sidebar" });
const panel = (canvas: Canvas) => within(within(canvas).getByRole("region", { name: "Panel" }));
const repos = (canvas: Canvas) =>
  within(panel(canvas).getByRole("treegrid", { name: "Repos and branches" }));

/** A branch folder's row in Repos, by its branch. */
const rowOf = (canvas: Canvas, branch: string) =>
  repos(canvas).findByRole("row", { name: new RegExp(`^${branch} in `) });

/** **The sidebar shows Files, listing only `piece`'s rows**: its one file, and no other folder's. */
async function files_list_only(canvas: Canvas, repo: string, piece: string | null) {
  await waitFor(() => expect(sidebar(canvas)).not.toBeNull());
  const side = within(sidebar(canvas) as HTMLElement);
  const tree = await side.findByRole("treegrid", { name: /^Files of / });
  await within(tree).findByRole("row", { name: new RegExp(`^${fileOf(repo, piece)}`) });
  for (const other of [X, Y].filter((one) => one.piece !== piece))
    await expect(
      within(tree).queryByRole("row", { name: new RegExp(`^${fileOf(other.repo, other.piece)}`) }),
    ).toBeNull();
  await expect(side.queryByTestId("search-view")).toBeNull();
}

/** **Narrows to `branch` from the keyboard**: onto its Repos row, and Enter. The keyboard stays
 *  on the row (UI.6). */
async function narrow_by_the_keyboard(canvas: Canvas, branch: string) {
  const row = await rowOf(canvas, branch);
  row.focus();
  await untilFocused(() => row, branch);
  expectFocusInSight();
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(row).toHaveAttribute("aria-current", "location"));
  await expect(document.activeElement).toBe(row);
}

/** The calls `spy` hears from now on: each `narrow(ws, place)` of this play's alone. */
function narrowsFrom(spy: ((...args: never[]) => unknown) | undefined) {
  const calls = () => (spy as { mock?: { calls: unknown[][] } } | undefined)?.mock?.calls ?? [];
  const before = calls().length;
  return () => calls().slice(before);
}

/** Two frames on, so what was drawn last is drawn before the picture. */
const settled = () =>
  new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

/** Lets go of the keyboard before the picture, so no ring is in it. */
async function atRest() {
  (document.activeElement as HTMLElement | null)?.blur();
  await settled();
}

/** **`NP:FromAHiddenSidebar`**: the sidebar put away; narrowing to X opens it on Files, listing
 *  X's rows only (`narrowing_from_a_hidden_sidebar_opens_files_on_the_place`, R-376, R-378). */
export const FromAHiddenSidebar: Story = {
  args: { sidebar: "hidden" },
  play: async ({ canvasElement }) => {
    await rowOf(canvasElement, "narrow-the-explorer");
    await expect(sidebar(canvasElement)).toBeNull();
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await files_list_only(canvasElement, X.repo, X.piece);
    await atRest();
  },
};

/** **`NP:FromAnotherView`**: the sidebar on Search; after `narrow`, it is on Files, listing X
 *  (`narrowing_from_another_view_opens_files_on_the_place`, R-376, R-378). */
export const FromAnotherView: Story = {
  args: { sidebar: "search" },
  play: async ({ canvasElement }) => {
    await expect(
      within(sidebar(canvasElement) as HTMLElement).getByTestId("search-view"),
    ).toBeVisible();
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await files_list_only(canvasElement, X.repo, X.piece);
    await atRest();
  },
};

/** **`NP:NarrowedWithTheSidebarElsewhere`**: narrowed by the clone's menu, not a Repos row, and
 *  the sidebar switched to Search: the narrowed place keeps its mark and
 *  `aria-current="location"` (`the_narrowed_place_keeps_its_mark_while_the_sidebar_shows_another_view`,
 *  R-378's later part). */
export const NarrowedWithTheSidebarElsewhere: Story = {
  play: async ({ canvasElement }) => {
    const clone = await repos(canvasElement).findByTestId("clone-site");
    clone.focus();
    await untilFocused(() => clone, "site");
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", undefined, { timeout: 3_000 });
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Focus" }));
    await files_list_only(canvasElement, "site", null);

    await userEvent.click(panel(canvasElement).getByRole("button", { name: "Open Search" }));
    await waitFor(() =>
      expect(
        within(sidebar(canvasElement) as HTMLElement).getByTestId("search-view"),
      ).toBeVisible(),
    );
    const marked = repos(canvasElement).getByTestId("clone-site");
    await expect(marked).toHaveAttribute("aria-current", "location");
    await expect(marked).toHaveAttribute("data-selected", "true");
    await atRest();
  },
};

/** **`NP:FromXToY`**: X, then Y, then the workspace itself, which widens to the whole workspace
 *  and never back to X: there is no stack (`narrowing_x_then_y_keeps_only_y`, R-376, R-378). */
export const FromXToY: Story = {
  play: async ({ canvasElement }) => {
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await files_list_only(canvasElement, X.repo, X.piece);
    await narrow_by_the_keyboard(canvasElement, "repos-view-rows");
    await files_list_only(canvasElement, Y.repo, Y.piece);
    await expect(await rowOf(canvasElement, "narrow-the-explorer")).not.toHaveAttribute(
      "aria-current",
    );

    const whole = repos(canvasElement).getByRole("row", { name: /^smart-ide/ });
    whole.focus();
    await untilFocused(() => whole, "the workspace itself");
    await userEvent.keyboard("{Enter}");
    const side = within(sidebar(canvasElement) as HTMLElement);
    const tree = await side.findByRole("treegrid", { name: "Files of smart-ide" });
    await within(tree).findByRole("row", { name: /^workspace\.md/ });
    for (const one of [X, Y])
      await expect(
        within(tree).queryByRole("row", { name: new RegExp(`^${fileOf(one.repo, one.piece)}`) }),
      ).toBeNull();
    await atRest();
  },
};

/** **`NP:TwoWorkspaces`**: smart-ide narrowed to X, docs to its repo's own folder; after a
 *  relaunch each comes back to its own place, and only the workspace in front is ever handed to
 *  `window_focus` as `focus` (`two_workspaces_each_come_back_narrowed_after_a_relaunch`, R-377). */
export const TwoWorkspaces: Story = {
  play: async ({ canvasElement }) => {
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await userEvent.click(panel(canvasElement).getByRole("button", { name: "Go to docs" }));
    const clone = await repos(canvasElement).findByTestId("clone-handbook");
    clone.focus();
    await untilFocused(() => clone, "handbook");
    await userEvent.keyboard("{Shift>}{F10}{/Shift}");
    const menu = await screen.findByRole("menu", undefined, { timeout: 3_000 });
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Focus" }));
    await files_list_only(canvasElement, "handbook", null);

    await userEvent.click(within(canvasElement).getByRole("button", { name: "Relaunch" }));
    // smart-ide is in front again, narrowed to X; docs comes back to its own folder.
    await files_list_only(canvasElement, X.repo, X.piece);
    await userEvent.click(panel(canvasElement).getByRole("button", { name: "Go to docs" }));
    await files_list_only(canvasElement, "handbook", null);

    const said = core?.said ?? [];
    await expect(said.length).toBeGreaterThan(0);
    for (const told of said)
      await expect(told.focuses.filter((one) => one.workspace === told.focus?.workspace)).toEqual(
        told.focus === null ? [] : [told.focus],
      );
    await expect(said.at(-1)?.focus).toEqual({ workspace: "docs", repo: "handbook", piece: null });
    await expect(said.at(-1)?.focuses).toEqual([
      { workspace: "docs", repo: "handbook", piece: null },
      X,
    ]);
    await atRest();
  },
};

/** **The Explorer's own pick narrows through `narrow`**: picking a branch folder in Repos calls
 *  it once, with that workspace and place, and Files lists it
 *  (`the_explorers_own_pick_narrows_through_narrow`, R-376). */
export const TheExplorersOwnPick: Story = {
  play: async ({ args, canvasElement }) => {
    const narrows = narrowsFrom(args.onNarrow);
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await expect(narrows()).toEqual([["smart-ide", X]]);
    await files_list_only(canvasElement, X.repo, X.piece);
    await atRest();
  },
};

/** **A new branch narrows to its folder through `narrow`**: `worktree_add` answers with the
 *  folder it cut; `narrow` is called once with it, and Files lists the new folder before its
 *  repo's listing names it (`a_new_branch_narrows_to_its_folder_through_narrow`, R-376). */
export const ANewBranch: Story = {
  play: async ({ args, canvasElement }) => {
    const narrows = narrowsFrom(args.onNarrow);
    const cut = panel(canvasElement).getByRole("button", { name: "New branch in purlis" });
    cut.focus();
    await untilFocused(() => cut, "New branch in purlis");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(narrows()).toEqual([
        ["smart-ide", { workspace: "smart-ide", repo: "purlis", piece: CUT.piece }],
      ]),
    );
    const side = within(sidebar(canvasElement) as HTMLElement);
    await side.findByRole("row", { name: new RegExp(`^${fileOf("purlis", CUT.piece)}`) });
    await atRest();
  },
};

/** **Narrowed, at twice the text** (R-464's stand-in, T3's `atTwiceTheText`): Files opened by a
 *  narrow, unbroken, with nothing scrolling sideways. */
export const NarrowedAtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    await narrow_by_the_keyboard(canvasElement, "narrow-the-explorer");
    await files_list_only(canvasElement, X.repo, X.piece);
    expectReadableAtTwiceTheText(
      within(sidebar(canvasElement) as HTMLElement).getAllByRole("row"),
    );
    await atRest();
  },
};
