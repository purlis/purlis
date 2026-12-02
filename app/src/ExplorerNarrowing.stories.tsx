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
import { CUT, NarrowingStage, aNarrowingCore, fileOf, twoWorkspaces } from "./narrowing.testkit";
import {
  atTwiceTheText,
  expectFocusInSight,
  tabInto,
  untilFocused,
  untilFocusWithin,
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
async function filesListOnly(canvas: Canvas, repo: string, piece: string | null) {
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

/** **The keyboard onto `row` of Repos**: Tab into the tree, then onto the row, as the
 *  Explorer's own stories walk a tree (`Explorer.stories.tsx`'s `WorkspaceFolder`). */
async function onTheRow(canvas: Canvas, row: HTMLElement, where: string) {
  await tabInto(() => panel(canvas).getByRole("treegrid", { name: "Repos and branches" }));
  row.focus();
  await untilFocused(() => row, where);
  expectFocusInSight();
}

/** **Narrows to `branch` from the keyboard**: onto its Repos row, and Enter. The keyboard stays
 *  on the row (UI.6). */
async function narrowByTheKeyboard(canvas: Canvas, branch: string) {
  const row = await rowOf(canvas, branch);
  await onTheRow(canvas, row, branch);
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(row).toHaveAttribute("aria-current", "location"));
  await untilFocused(() => row, `${branch}, after Enter`);
}

/** **Presses the stage's button `name` by keys**: Tab to it, and Enter. */
async function press(canvas: Canvas, name: string) {
  const button = within(canvas).getByRole("button", { name });
  await tabInto(() => button);
  await untilFocused(() => button, name);
  await userEvent.keyboard("{Enter}");
}

/** **Focus on a clone's own folder from its menu, by keys**: onto its row, Shift+F10, Focus. */
async function focusTheClone(canvas: Canvas, repo: string) {
  const clone = await repos(canvas).findByTestId(`clone-${repo}`);
  await onTheRow(canvas, clone, repo);
  await userEvent.keyboard("{Shift>}{F10}{/Shift}");
  const menu = await screen.findByRole("menu", undefined, { timeout: 3_000 });
  await untilFocusWithin(() => menu, `${repo}'s menu`);
  const item = within(menu).getByRole("menuitem", { name: "Focus" });
  for (let step = 0; step < 10 && document.activeElement !== item; step++)
    await userEvent.keyboard("{ArrowDown}");
  await untilFocused(() => item, "Focus");
  await userEvent.keyboard("{Enter}");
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

/** **Tab out again**, onto the stage's Relaunch, then let go of the keyboard before the
 *  picture, so no ring is in it. */
async function atRest(canvas: Canvas) {
  const relaunch = within(canvas).getByRole("button", { name: "Relaunch" });
  await tabInto(() => relaunch);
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
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await filesListOnly(canvasElement, X.repo, X.piece);
    await atRest(canvasElement);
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
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await filesListOnly(canvasElement, X.repo, X.piece);
    await atRest(canvasElement);
  },
};

/** **`NP:NarrowedWithTheSidebarElsewhere`**: narrowed by the clone's menu, not a Repos row, and
 *  the sidebar switched to Search: the narrowed place keeps its mark and
 *  `aria-current="location"` (`the_narrowed_place_keeps_its_mark_while_the_sidebar_shows_another_view`,
 *  R-378's later part). */
export const NarrowedWithTheSidebarElsewhere: Story = {
  play: async ({ canvasElement }) => {
    await focusTheClone(canvasElement, "site");
    await filesListOnly(canvasElement, "site", null);

    await press(canvasElement, "Show the search view");
    await waitFor(() =>
      expect(
        within(sidebar(canvasElement) as HTMLElement).getByTestId("search-view"),
      ).toBeVisible(),
    );
    const marked = repos(canvasElement).getByTestId("clone-site");
    await expect(marked).toHaveAttribute("aria-current", "location");
    await expect(marked).toHaveAttribute("data-selected", "true");
    await atRest(canvasElement);
  },
};

/** **`NP:FromXToY`**: X, then Y, then the workspace itself, which widens to the whole workspace
 *  and never back to X: there is no stack (`narrowing_x_then_y_keeps_only_y`, R-376, R-378). */
export const FromXToY: Story = {
  play: async ({ canvasElement }) => {
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await filesListOnly(canvasElement, X.repo, X.piece);
    await narrowByTheKeyboard(canvasElement, "repos-view-rows");
    await filesListOnly(canvasElement, Y.repo, Y.piece);
    await expect(await rowOf(canvasElement, "narrow-the-explorer")).not.toHaveAttribute(
      "aria-current",
    );

    const whole = repos(canvasElement).getByRole("row", { name: /^smart-ide/ });
    await onTheRow(canvasElement, whole, "the workspace itself");
    await userEvent.keyboard("{Enter}");
    const side = within(sidebar(canvasElement) as HTMLElement);
    const tree = await side.findByRole("treegrid", { name: "Files of smart-ide" });
    await within(tree).findByRole("row", { name: /^workspace\.md/ });
    for (const one of [X, Y])
      await expect(
        within(tree).queryByRole("row", { name: new RegExp(`^${fileOf(one.repo, one.piece)}`) }),
      ).toBeNull();
    await atRest(canvasElement);
  },
};

/** **`NP:TwoWorkspaces`**: smart-ide narrowed to X, docs to its repo's own folder; after a
 *  relaunch each comes back to its own place, and only the workspace in front is ever handed to
 *  `window_focus` as `focus` (`two_workspaces_each_come_back_narrowed_after_a_relaunch`, R-377). */
export const TwoWorkspaces: Story = {
  play: async ({ canvasElement }) => {
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await press(canvasElement, "Go to docs");
    // docs is in front on its whole: no narrowing feeds the watch, and smart-ide's is kept.
    await waitFor(() => expect(core?.said.at(-1)).toEqual({ focus: null, focuses: [X] }));
    await focusTheClone(canvasElement, "handbook");
    await filesListOnly(canvasElement, "handbook", null);

    const before = core?.said.length ?? 0;
    await press(canvasElement, "Relaunch");
    // smart-ide is in front again, narrowed to X, which is the first thing the launch says.
    await waitFor(() => expect(core?.said.length).toBeGreaterThan(before));
    await expect(core?.said[before]?.focus).toEqual(X);
    await filesListOnly(canvasElement, X.repo, X.piece);
    await press(canvasElement, "Go to docs");
    await filesListOnly(canvasElement, "handbook", null);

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
    await atRest(canvasElement);
  },
};

/** **The Explorer's own pick narrows through `narrow`**: picking a branch folder in Repos calls
 *  it once, with that workspace and place, and Files lists it
 *  (`the_explorers_own_pick_narrows_through_narrow`, R-376). */
export const TheExplorersOwnPick: Story = {
  play: async ({ args, canvasElement }) => {
    const narrows = narrowsFrom(args.onNarrow);
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await expect(narrows()).toEqual([["smart-ide", X]]);
    await filesListOnly(canvasElement, X.repo, X.piece);
    await atRest(canvasElement);
  },
};

/** **A new branch narrows to its folder through `narrow`**: `worktree_add` answers with the
 *  folder it cut; the window's `newBranch` narrows to it once, the sidebar leaving Search for
 *  Files, and Files lists the new folder before its repo's listing names it
 *  (`a_new_branch_narrows_to_its_folder_through_narrow`, R-376). */
export const ANewBranch: Story = {
  args: { sidebar: "search" },
  play: async ({ canvasElement }) => {
    await press(canvasElement, "New branch in purlis");
    // Narrowed once to the folder it cut, through `narrow`: the record is told it once, and the
    // sidebar leaves Search for Files, which only `narrow` does.
    const cutPlace = { workspace: "smart-ide", repo: "purlis", piece: CUT.piece };
    await waitFor(() => expect(core?.said.at(-1)?.focus).toEqual(cutPlace));
    await expect(core?.said.filter((one) => one.focus?.piece === CUT.piece)).toHaveLength(1);
    await waitFor(() =>
      expect(within(sidebar(canvasElement) as HTMLElement).queryByTestId("search-view")).toBeNull(),
    );
    const side = within(sidebar(canvasElement) as HTMLElement);
    await side.findByRole("row", { name: new RegExp(`^${fileOf("purlis", CUT.piece)}`) });
    await atRest(canvasElement);
  },
};

/**
 * **What N1 owns is readable at twice the text** (D28.26): the page does not scroll sideways, and
 * no two of `rows`' boxes intersect. The Explorer itself scrolls sideways by design, its rows as
 * wide as their words so a long name's pill and ring reach its end (#1796, `fit="content"`), so
 * its own views are not held to T3's "nothing scrolls sideways" here.
 */
function expectNarrowedReadable(rows: readonly Element[]) {
  const faults: string[] = [];
  const page = document.scrollingElement ?? document.documentElement;
  if (page.scrollWidth > page.clientWidth)
    faults.push(`the page scrolls sideways (${page.scrollWidth} px in ${page.clientWidth} px)`);
  const boxes = rows.map((row) => row.getBoundingClientRect());
  boxes.forEach((one, i) =>
    boxes.slice(i + 1).forEach((other, j) => {
      const apart =
        one.right <= other.left ||
        other.right <= one.left ||
        one.bottom <= other.top ||
        other.bottom <= one.top;
      if (!apart) faults.push(`row ${i + 1} lies over row ${i + j + 2}`);
    }),
  );
  if (faults.length > 0) throw new Error(`at twice the text: ${faults.join("; ")}`);
}

/** **Narrowed, at twice the text** (R-464's stand-in, T3's `atTwiceTheText`, as D28.26 holds it):
 *  Files opened by a narrow, its rows apart, the page not scrolling sideways, and the narrowed
 *  row drawn and marked. The Explorer's own sideways scroll stays (#1796). */
export const NarrowedAtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    await narrowByTheKeyboard(canvasElement, "narrow-the-explorer");
    await filesListOnly(canvasElement, X.repo, X.piece);
    expectNarrowedReadable(within(sidebar(canvasElement) as HTMLElement).getAllByRole("row"));
    const narrowed = await rowOf(canvasElement, "narrow-the-explorer");
    await expect(narrowed).toBeVisible();
    await expect(narrowed).toHaveAttribute("aria-current", "location");
    await atRest(canvasElement);
  },
};
