// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The narrowed head** (N2.1 #8179; design UI.6, UI.8, UI.9; R-380, R-381, R-382, R-438,
 * R-439, R-440's later part, R-470, R-471, R-464's stand-ins): the prototype's `NP:WaysBackOut`
 * and `NP:KeyboardOnly`, and the head's own stories, on the real Explorer over the typed
 * `ReposModel` fixture (`narrowing.testkit.tsx`), each starting narrowed from the record.
 * Every story is pictured in every cell of the matrix, both densities among them.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks } from "@tauri-apps/api/mocks";
import { expect, userEvent, waitFor, within } from "storybook/test";
import {
  NarrowingStage,
  aChatIn,
  aNarrowingCore,
  fileOf,
  pathIn,
  STAGE_PLANE,
  twoWorkspaces,
} from "./narrowing.testkit";
import type { Place } from "./pieceViews";
import { aFolder, aModel, aRepo, aWorkspace, FINISHED } from "./ReposView.fixtures";
import { atTwiceTheText, tabInto, untilFocused } from "./stories.testkit";
import { A_VERY_LONG_BRANCH_NAME } from "./ui/list/cutWords.testkit";
import { expectCutAtWords, untilFitted } from "./ui/list/cutAtWords.testkit";
import { ELLIPSIS } from "./ui/list/wordCut";
// Written by core's `the_narrowed_head_s_story_reads_the_long_branch_s_name_as_core_makes_it`:
// the name is core's, never cleaned here (#8804).
import A_LONG_BRANCH from "./aLongBranchNamed.json";

const X = { workspace: "smart-ide", repo: "purlis", piece: "narrow-the-explorer-0000" };
const Y = { workspace: "smart-ide", repo: "purlis", piece: "repos-view-rows-0000" };
const SITE = { workspace: "smart-ide", repo: "site", piece: null };
const LONG = { workspace: "smart-ide", repo: "purlis", piece: `${A_VERY_LONG_BRANCH_NAME}-0000` };
const HYPHENATED = {
  workspace: "smart-ide",
  repo: "purlis",
  piece: `${A_LONG_BRANCH.branch}-0000`,
};

/** The sidebar's width the design draws the head at (UI.6). */
const SIDE = 276;

/** Where each story starts narrowed, as the record keeps it; set by the story's `parameters`. */
const startOf = (parameters: Record<string, unknown>): Place =>
  (parameters.narrowedTo as Place | undefined) ?? X;

const meta = {
  component: NarrowingStage,
  args: {
    model: twoWorkspaces(),
    sidebar: "files",
    sideWidth: SIDE,
    chats: [aChatIn("smart-ide", "purlis", "narrow-the-explorer", 3, "steward 3")],
  },
  beforeEach: ({ parameters }) => {
    aNarrowingCore([startOf(parameters)]);
    return () => clearMocks();
  },
} satisfies Meta<typeof NarrowingStage>;

export default meta;
type Story = StoryObj<typeof meta>;
type Canvas = HTMLElement;

/** The long branch's model: `smart-ide` with the very long branch in words, and X beside it. */
function withTheLongName() {
  const folder = (branch: string) => ({
    ...aFolder("purlis", branch, FINISHED),
    path: pathIn("smart-ide", "purlis", branch),
  });
  return aModel([
    aWorkspace(
      [aRepo("purlis", [folder(A_VERY_LONG_BRANCH_NAME), folder("narrow-the-explorer")])],
      undefined,
      "smart-ide",
    ),
  ]);
}

/** **A 120-character hyphenated branch** (#8804): its row named as core names it, beside X. */
function withTheHyphenatedBranch() {
  const folder = (branch: string, name = "") => {
    const row = {
      ...aFolder("purlis", branch, FINISHED),
      path: pathIn("smart-ide", "purlis", branch),
    };
    return { ...row, words: { ...row.words, name } };
  };
  return aModel([
    aWorkspace(
      [
        aRepo("purlis", [
          folder(A_LONG_BRANCH.branch, A_LONG_BRANCH.name),
          folder("narrow-the-explorer"),
        ]),
      ],
      undefined,
      "smart-ide",
    ),
  ]);
}

const sidebar = (canvas: Canvas) => within(canvas).getByRole("region", { name: "Sidebar" });
const sidebarBox = (canvas: Canvas) => within(canvas).getByTestId("sidebar-box");

/** **The head, once its place is read**: its region, by "Only <name>" and its repo. */
async function headOf(canvas: Canvas, label: string) {
  const head = await within(sidebar(canvas)).findByRole("region", { name: label });
  await within(head).findByText(/·/);
  return head;
}

/** The head's buttons, as a person reads them: the count, Collapse all, Merge into main, Mark
 *  done, Copy branch name, New chat here and Whole workspace, those it draws. */
const pressables = (head: HTMLElement) => within(head).getAllByRole("button");

/** **Every head pressable is at least 24 px**, or as far from its neighbours (WCAG 2.5.8). */
async function every_head_pressable_is_at_least_24_px_in_both_densities(head: HTMLElement) {
  for (const button of pressables(head)) {
    const box = button.getBoundingClientRect();
    await expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(24);
  }
}

/** **The first file row sits about 135 px down**, and no lower than wide Files' first row
 *  (R-382, D13.3): its top, from the top of the sidebar's own box. */
const firstRowTop = (canvas: Canvas) => {
  const row = within(sidebar(canvas)).getAllByRole("row")[0];
  return row.getBoundingClientRect().top - sidebarBox(canvas).getBoundingClientRect().top;
};

async function the_first_file_row_sits_about_135_px_down(canvas: Canvas, file: string) {
  const tree = await within(sidebar(canvas)).findByRole("treegrid", { name: /^Files of / });
  await within(tree).findByRole("row", { name: new RegExp(`^${file}`) });
  // No lone Files row: the folder's own row is the first.
  await expect(within(tree).getAllByRole("row")[0]).toHaveAccessibleName(new RegExp(`^${file}`));
  const narrowed = firstRowTop(canvas);
  // The design's band is drawn in the comfortable density; the compact one only draws it higher.
  if (document.documentElement.dataset.density === "compact")
    await expect(narrowed).toBeLessThanOrEqual(135 + 4);
  else {
    await expect(narrowed).toBeGreaterThanOrEqual(135 - 4);
    await expect(narrowed).toBeLessThanOrEqual(135 + 4);
  }
  return narrowed;
}

/** A drawn colour's relative luminance (WCAG 2.2), from the `rgb()` the engine computes. */
function luminance(colour: string): number {
  const [r, g, b] = (colour.match(/[\d.]+/g) ?? []).slice(0, 3).map((one) => {
    const c = Number(one) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Two drawn colours' contrast ratio. */
function contrastOf(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** **The step under the pointer**: each enabled head button, hovered, draws its edge at least
 *  3:1 against the head's role, in the appearance this cell draws: every shipped one across the
 *  matrix (R-382, R-470's stand-in, D28.29). */
async function hovering_each_head_button_shows_its_hover_step(head: HTMLElement) {
  const role = getComputedStyle(head).backgroundColor;
  for (const button of pressables(head).filter(
    (one) => one.getAttribute("aria-disabled") !== "true",
  )) {
    await userEvent.hover(button);
    await waitFor(() => expect(button).toHaveAttribute("data-hovered"));
    const edge = getComputedStyle(button);
    await expect(edge.borderTopWidth).toBe("1px");
    await expect(contrastOf(edge.borderTopColor, role)).toBeGreaterThanOrEqual(3);
    await userEvent.unhover(button);
  }
}

/** **Line three keeps the cap's room**: Whole workspace's cap drawn empty with its room kept
 *  (R-471's stand-in; N2.2 draws it), and neither button's label clipped (WCAG 1.4.4, 1.4.10,
 *  D28.30): each lies whole inside the head. At the text's own size the two share one line; at
 *  twice it, line three may wrap to a second. */
async function line_three_keeps_the_caps_room_at_276_px_and_200_percent(
  head: HTMLElement,
  { oneLine }: { oneLine: boolean },
) {
  const newChat = within(head).getByRole("button", { name: "New chat here" });
  const whole = within(head).getByRole("button", { name: "Whole workspace" });
  const a = newChat.getBoundingClientRect();
  const b = whole.getBoundingClientRect();
  if (oneLine) await expect(Math.abs(a.top - b.top)).toBeLessThanOrEqual(1);
  const room = head.getBoundingClientRect();
  for (const [name, button, box] of [
    ["New chat here", newChat, a],
    ["Whole workspace", whole, b],
  ] as const) {
    await expect(box.left, `${name} starts inside the head`).toBeGreaterThanOrEqual(
      room.left - 0.5,
    );
    await expect(box.right, `${name} ends inside the head`).toBeLessThanOrEqual(room.right + 0.5);
    await expect(button.scrollWidth, `${name}'s label is drawn whole`).toBeLessThanOrEqual(
      button.clientWidth + 1,
    );
  }
  const cap = whole.querySelector<HTMLElement>('[data-part="shortcut"]');
  await expect(cap).not.toBeNull();
  await expect(cap).toHaveAttribute("data-off");
  await expect(cap?.getBoundingClientRect().width ?? 0).toBeGreaterThan(0);
  // At twice the text the line may run past the sidebar's edge, which the Explorer scrolls
  // sideways to (D28.26, #1796): one line, not wrapped, is what is held.
}

/** **The count keeps one room**, whatever it holds and with none: so the title is cut the same
 *  with none, one and two chats (`the_title_is_cut_the_same_with_one_and_two_chats`, R-439,
 *  R-471). Each story's count is held to the same width, one chat, two, or none. */
async function the_title_is_cut_the_same_with_one_and_two_chats(head: HTMLElement) {
  const count = head.querySelector<HTMLElement>('[data-scope="explorer-head"][data-part="count"]');
  await expect(count).not.toBeNull();
  const room = parseFloat(getComputedStyle(count as HTMLElement).inlineSize);
  await expect(count?.getBoundingClientRect().width).toBeCloseTo(room, 0);
  const button = count?.querySelector("button");
  if (button) await expect(button.getBoundingClientRect().width).toBeLessThanOrEqual(room + 0.5);
}

/** **Tab out of the head**, let go of the keyboard and wait for every tooltip to be gone before
 *  the picture, so no ring and no hint is in it: a tooltip a hover opened stays its close delay
 *  and then fades, so a picture taken at once catches it or its fade, run to run (#8977). */
async function atRest() {
  (document.activeElement as HTMLElement | null)?.blur();
  await waitFor(
    () => expect(document.querySelector('[data-scope="tooltip"][data-part="root"]')).toBeNull(),
    { timeout: 3_000 },
  );
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
}

/** **`NP:WaysBackOut`**: narrowed to X, the title row reads "Only narrow-the-explorer" after
 *  the branch mark, line two its facts, and every way out is drawn: Whole workspace with its
 *  cap's room (`ways_back_out_shows_only_the_name_after_its_mark`, R-380, R-438, R-440). */
export const WaysBackOut: Story = {
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, "Explorer: only narrow-the-explorer, purlis");
    // ways_back_out_shows_only_the_name_after_its_mark
    const title = within(head).getByRole("heading", {
      name: "Explorer: only narrow-the-explorer, purlis",
    });
    // What a sighted person reads: "Only", then the name's drawn words (its whole is heard).
    await expect(
      title.querySelector('[data-part="name"] > [aria-hidden="true"]'),
    ).toHaveTextContent("Only");
    await expect(
      title.querySelector('[data-part="cut-words"] [aria-hidden="true"]'),
    ).toHaveTextContent(/^narrow-the-explorer$/);
    await expect(title.querySelector('[data-mark="branch"]')).not.toBeNull();
    // The sidebar's own title gives way to it: the place is named once.
    await expect(within(sidebar(canvasElement)).getAllByRole("heading", { level: 2 })).toHaveLength(
      1,
    );
    // line_two_reads_the_repo_its_counts_and_changes
    await expect(head.querySelector('[data-part-of="facts"]')).toHaveTextContent(
      "purlis · ↑0 ↓0 · 0 changes",
    );
    // the_chat_count_says_in_this_folder_for_a_repos_own_folder (its branch half)
    await expect(within(head).getByRole("button", { name: "1 chat in this branch" })).toBeVisible();
    for (const name of ["Merge into main…", "Mark done", "Copy branch name", "New chat here"])
      await expect(within(head).getByRole("button", { name })).toBeVisible();
    await line_three_keeps_the_caps_room_at_276_px_and_200_percent(head, { oneLine: true });
    await every_head_pressable_is_at_least_24_px_in_both_densities(head);
    await the_title_is_cut_the_same_with_one_and_two_chats(head);

    // the_first_file_row_sits_about_135_px_down: X, then Y, then no lower than wide Files'.
    const atX = await the_first_file_row_sits_about_135_px_down(
      canvasElement,
      fileOf(X.repo, X.piece),
    );
    await userEvent.click(within(head).getByRole("button", { name: "Whole workspace" }));
    const tree = await within(sidebar(canvasElement)).findByRole("treegrid", {
      name: "Files of smart-ide",
    });
    await within(tree).findByRole("row", { name: /^workspace\.md/ });
    await expect(atX).toBeLessThanOrEqual(firstRowTop(canvasElement));
    await atRest();
  },
};

/** **`NP:WaysBackOut` at Y, with no chat there**: no count, its room kept, and the first file
 *  row in the same band (R-382, R-439). */
export const NarrowedToY: Story = {
  parameters: { narrowedTo: Y },
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, "Explorer: only repos-view-rows, purlis");
    // No chat works in Y: no count is drawn, and its room is kept (R-439).
    await expect(within(head).queryByRole("button", { name: /chats? in this/ })).toBeNull();
    await the_title_is_cut_the_same_with_one_and_two_chats(head);
    await the_first_file_row_sits_about_135_px_down(canvasElement, fileOf(Y.repo, Y.piece));
    await atRest();
  },
};

/** **`NP:KeyboardOnly`**: Tab from the title row passes the chat count, Collapse all, Merge,
 *  Done, Copy branch name, New chat here and Whole workspace, in that order
 *  (`the_keyboard_reaches_every_head_control_in_reading_order`, R-381). */
export const KeyboardOnly: Story = {
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, "Explorer: only narrow-the-explorer, purlis");
    const order = [
      "1 chat in this branch",
      "Collapse all folders",
      "Merge into main…",
      "Mark done",
      "Copy branch name",
      "New chat here",
      "Whole workspace",
    ];
    const first = within(head).getByRole("button", { name: order[0] });
    await tabInto(() => first);
    await untilFocused(() => first, order[0]);
    for (const name of order.slice(1)) {
      await userEvent.tab();
      await untilFocused(() => within(head).getByRole("button", { name }), name);
    }
    await atRest();
  },
};

/** **A repo's own folder's head**: line two reads "on main", with no Merge, Done or Copy branch
 *  name; its count says "in this folder"
 *  (`a_repos_own_folder_says_on_main_with_no_merge_or_done`, R-381, R-439, R-440). */
export const OwnFolderHead: Story = {
  parameters: { narrowedTo: SITE },
  args: {
    chats: [
      aChatIn("smart-ide", "site", "", 3, "steward 3"),
      aChatIn("smart-ide", "site", "", 4, "steward 4"),
    ].map((one) => ({ ...one, cwd: `${STAGE_PLANE}/workspaces/smart-ide/repos/site/src` })),
  },
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, "Explorer: only site");
    await expect(within(head).getByRole("heading", { name: "Explorer: only site" })).toBeVisible();
    await expect(head.querySelector('[data-part-of="facts"]')).toHaveTextContent(/^site · on main/);
    await expect(
      within(head).getByRole("button", { name: "2 chats in this folder" }),
    ).toBeVisible();
    for (const name of ["Merge into main…", "Mark done", "Copy branch name"])
      await expect(within(head).queryByRole("button", { name })).toBeNull();
    await every_head_pressable_is_at_least_24_px_in_both_densities(head);
    await the_title_is_cut_the_same_with_one_and_two_chats(head);
    await hovering_each_head_button_shows_its_hover_step(head);
    await atRest();
  },
};

/** **The long name with two chats**: the drawn name ends at a word boundary, the chat count's
 *  room the same with one chat and two, and the first file row in its band
 *  (`the_head_name_is_cut_at_a_word_end_by_measured_width`'s play half,
 *  `the_title_is_cut_the_same_with_one_and_two_chats`, R-380, R-471). */
export const TheLongNameInTheHead: Story = {
  parameters: { narrowedTo: LONG },
  args: {
    model: withTheLongName(),
    chats: [
      aChatIn("smart-ide", "purlis", A_VERY_LONG_BRANCH_NAME, 3, "steward 3"),
      aChatIn("smart-ide", "purlis", A_VERY_LONG_BRANCH_NAME, 4, "steward 4"),
    ],
  },
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, `Explorer: only ${A_VERY_LONG_BRANCH_NAME}, purlis`);
    const name = head.querySelector<HTMLElement>('[data-scope="explorer-head"][data-part="name"]');
    await expect(name).not.toBeNull();
    await untilFitted(name as HTMLElement);
    expectCutAtWords(name as HTMLElement, "the head's long name");
    await expect(name?.querySelector('[data-part="cut-words"]')).toHaveAttribute("data-cut");

    await the_title_is_cut_the_same_with_one_and_two_chats(head);
    await expect(
      within(head).getByRole("button", { name: "2 chats in this branch" }),
    ).toBeVisible();
    await the_first_file_row_sits_about_135_px_down(canvasElement, fileOf(LONG.repo, LONG.piece));
    await hovering_each_head_button_shows_its_hover_step(head);
    await atRest();
  },
};

/** **A long hyphenated branch's head ends at a word** (#8804, D28.29, D28.37): the head draws
 *  the folder's name as core makes it, in words, so its cut ends at a word, never inside the
 *  branch by characters; the whole name is the head's name. */
export const TheHyphenatedBranchInTheHead: Story = {
  parameters: { narrowedTo: HYPHENATED },
  args: { model: withTheHyphenatedBranch(), chats: [] },
  play: async ({ canvasElement }) => {
    const head = await headOf(canvasElement, `Explorer: only ${A_LONG_BRANCH.name}, purlis`);
    const name = head.querySelector<HTMLElement>('[data-scope="explorer-head"][data-part="name"]');
    await expect(name).not.toBeNull();
    await untilFitted(name as HTMLElement);
    expectCutAtWords(name as HTMLElement, "the hyphenated branch's name");
    const drawn =
      name?.querySelector('[data-part="cut-words"] [aria-hidden="true"]')?.textContent ?? "";
    await expect(drawn.endsWith(ELLIPSIS)).toBe(true);
    const kept = drawn.slice(0, -ELLIPSIS.length).split(" ");
    // Whole words of the name, more than its first: cut at a word, not by characters.
    await expect(kept.length).toBeGreaterThan(1);
    await expect(A_LONG_BRANCH.name.split(" ").slice(0, kept.length)).toEqual(kept);
    await atRest();
  },
};

/** **The head at twice the text** (R-464's and R-471's 200% stand-ins, T3's `atTwiceTheText`,
 *  as D28.26 holds it): the page does not scroll sideways, the Explorer's rows do not overlap,
 *  the narrowed row is marked, and line three keeps the cap's room. The Explorer's own sideways
 *  scroll stays (#1796). */
export const HeadAtTwiceTheText: Story = {
  decorators: [atTwiceTheText],
  play: async ({ canvasElement }) => {
    await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
    const head = await headOf(canvasElement, "Explorer: only narrow-the-explorer, purlis");
    const faults: string[] = [];
    const page = document.scrollingElement ?? document.documentElement;
    if (page.scrollWidth > page.clientWidth)
      faults.push(`the page scrolls sideways (${page.scrollWidth} px in ${page.clientWidth} px)`);
    const boxes = within(sidebar(canvasElement))
      .getAllByRole("row")
      .map((row) => row.getBoundingClientRect());
    boxes.forEach((one, i) =>
      boxes.slice(i + 1).forEach((other, j) => {
        if (one.bottom > other.top && other.bottom > one.top)
          faults.push(`row ${i + 1} lies over row ${i + j + 2}`);
      }),
    );
    await expect(faults).toEqual([]);
    const narrowed = within(within(canvasElement).getByRole("region", { name: "Panel" })).getByRole(
      "row",
      { name: /^narrow-the-explorer in / },
    );
    await expect(narrowed).toHaveAttribute("aria-current", "location");
    // The name is never drawn empty (D28.30): its start and "…", however little room is left.
    const name = head.querySelector<HTMLElement>('[data-scope="explorer-head"][data-part="name"]');
    await untilFitted(name as HTMLElement);
    const drawn =
      name?.querySelector('[data-part="cut-words"] [aria-hidden="true"]')?.textContent ?? "";
    await expect(drawn.replace(ELLIPSIS, "")).not.toBe("");
    expectCutAtWords(name as HTMLElement, "the head's name at twice the text");
    await line_three_keeps_the_caps_room_at_276_px_and_200_percent(head, { oneLine: false });
    await atRest();
  },
};
