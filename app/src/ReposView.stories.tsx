// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The unmounted Repos view** (V3, #8135; design UI.2, UI.8, UI.9): one flat list of each
 * branch folder's mark and name, from `repos_model`, with its reading line and its empty lines.
 *
 * The prototype's `S:OneRepo`, `S:Empty` and `S:NoFolders` written again on the real component
 * (R-456), each over the typed fixture (`ReposView.fixtures.ts`) and with one fixed outcome. The
 * core is a stand-in: `repos_model` answers the story's model, and a play says
 * `repos-model-changed` itself.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { REPOS_MODEL_CHANGED, type ReposModel, type ReposModelChanged } from "./bindings";
import { ReposView } from "./ReposView";
import {
  PLANE,
  UNFINISHED,
  WORKSPACE,
  aFolder,
  anEvent,
  noFolders,
  noRepos,
  oneRepo,
  reading,
  smartIde,
} from "./ReposView.fixtures";
import { SETTINGS_LINK, type SettingsLinkAsk } from "./settings/links";
import {
  atTwiceTheText,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  pictureNow,
  tabInto,
  untilFocused,
} from "./stories.testkit";
import { Panel } from "./ui/panel/Panel";

/** The view at the width it is drawn at: the Panel's 260 px, or the sidebar's 300 px. */
function AtItsWidth({ width }: { width: 260 | 300 }) {
  return (
    <Panel variant="side">
      <div style={{ inlineSize: `${width}px`, blockSize: "480px", overflow: "auto" }}>
        <ReposView plane={PLANE} workspace={WORKSPACE} />
      </div>
    </Panel>
  );
}

const meta = {
  component: AtItsWidth,
  args: { width: 260 },
} satisfies Meta<typeof AtItsWidth>;

export default meta;
type Story = StoryObj<typeof meta>;
type Canvas = HTMLElement;

/** A stand-in core whose `repos_model` answers `model`, and which hears and says events. */
function answering(model: () => ReposModel) {
  return () => {
    mockIPC((cmd) => (cmd === "repos_model" ? model() : undefined), { shouldMockEvents: true });
    return () => clearMocks();
  };
}

const said = (event: ReposModelChanged) => emit(REPOS_MODEL_CHANGED, event);

const listIn = (canvas: Canvas) => within(canvas).getByRole("grid", { name: "Branch folders" });

/** Each row of the list that is a folder (not the "N not read yet" line), in order. */
const folderRows = (canvas: Canvas): HTMLElement[] =>
  within(listIn(canvas))
    .getAllByRole("row")
    .filter((row) => row.querySelector('[data-part="label"]') !== null);

const nameOf = (row: HTMLElement) => row.querySelector('[data-part="label"]')?.textContent;

/** The rows of `canvas` whose names are `names`, in that order, once the view has drawn them. */
async function untilRows(canvas: Canvas, names: string[]): Promise<HTMLElement[]> {
  await waitFor(() => expect(folderRows(canvas).map(nameOf)).toEqual(names));
  return folderRows(canvas);
}

// --- S:OneRepo ----------------------------------------------------------------------------------

/** The read rows in the model's order, then the three not read yet. */
const ONE_REPO_ORDER = [
  "repos-model-changed follows as one coalesced, ordered event",
  "A held start's token follows the hold",
  "c1-recently-closed",
  "explorer-narrowed",
  "repos-view-not-read-1",
  "repos-view-not-read-2",
  "repos-view-not-read-3",
];

/** **Each row is its mark, then its name** (R-341): a Finished row's mark is named "Finished",
 *  an Unfinished row's "Not finished", and a row's name is its title, else its branch. */
async function the_list_shows_each_folders_mark_and_name(canvas: Canvas) {
  const rows = await untilRows(canvas, ONE_REPO_ORDER);
  const marks = rows
    .slice(0, 4)
    .map((row) => within(row).getByRole("img").getAttribute("aria-label"));
  await expect(marks).toEqual(["Finished", "Not finished", "Finished", "Not finished"]);
  // A reader hears each row's name, then its mark's word.
  await expect(rows[0]).toHaveAccessibleName(
    "repos-model-changed follows as one coalesced, ordered event",
  );
  await expect(rows[0]).toHaveAccessibleDescription("Finished");
  await expect(rows[1]).toHaveAccessibleDescription("Not finished");
  for (const row of rows.slice(0, 4)) {
    const mark = within(row).getByRole("img");
    const name = row.querySelector('[data-part="label"]');
    if (name === null) throw new Error("a folder's row has no name");
    // The mark comes before the name.
    await expect(
      mark.compareDocumentPosition(name) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  }
}

/** **A NotRead row is drawn last, under "3 not read yet", with no mark, act or menu** (R-347,
 *  R-408). */
async function a_not_read_row_is_drawn_last_with_no_mark_act_or_menu(canvas: Canvas) {
  const rows = await untilRows(canvas, ONE_REPO_ORDER);
  const all = within(listIn(canvas)).getAllByRole("row");
  const line = within(listIn(canvas)).getByText("3 not read yet");
  const lineRow = all.findIndex((row) => row.contains(line));
  await expect(lineRow).toBe(all.indexOf(rows[4]) - 1);
  for (const row of rows.slice(4)) {
    await expect(within(row).queryAllByRole("img")).toEqual([]);
    await expect(within(row).queryAllByRole("button")).toEqual([]);
    await expect(row).not.toHaveAttribute("aria-haspopup");
  }
}

/** **The keyboard walks the rows** (UI.10's keyboard stand-in): Tab lands on the list's first
 *  row, ↓ goes to each next row in sight, End reaches the last. */
async function the_keyboard_walks_the_rows(canvas: Canvas) {
  const rows = await untilRows(canvas, ONE_REPO_ORDER);
  await tabInto(() => listIn(canvas));
  await untilFocused(() => rows[0], "the first row");
  expectFocusInSight();
  await userEvent.keyboard("{ArrowDown}");
  await untilFocused(() => rows[1], "the second row");
  expectFocusInSight();
  await userEvent.keyboard("{End}");
  await untilFocused(() => folderRows(canvas).at(-1) ?? null, "the last row");
  expectFocusInSight();
}

/** **`S:OneRepo`**: one repo, two Finished rows, two Unfinished and three not read yet. */
export const OneRepo: Story = {
  beforeEach: answering(() => oneRepo()),
  play: async ({ canvasElement }) => {
    await the_list_shows_each_folders_mark_and_name(canvasElement);
    await a_not_read_row_is_drawn_last_with_no_mark_act_or_menu(canvasElement);
    await the_keyboard_walks_the_rows(canvasElement);
  },
};

// --- Reading ------------------------------------------------------------------------------------

const readLine = (canvas: Canvas) => within(canvas).queryByTestId("repos-reading");

/** The 133 folders `reading()` lists, `done` of them read: the event that reads up to `done`. */
function readUpTo(generation: number, was: number, done: number, of = 133): ReposModelChanged {
  const now = reading({ done, of });
  const upserted = now.workspaces[0].repos[0].folders.slice(was, done);
  return anEvent(generation, now, { upserted });
}

/** **While the branches are read, the list says so and is busy** (R-341, R-408); with one
 *  branch it says "branch"; once read, the line and `aria-busy` are gone. */
async function the_list_is_busy_while_the_branches_are_read(canvas: Canvas, generation: number) {
  const lastRows = reading({ done: 0, of: 1 }).workspaces[0].repos[0].folders;
  const gone = reading()
    .workspaces[0].repos[0].folders.slice(1)
    .map((row) => row.id);
  await said(anEvent(generation, reading({ done: 0, of: 1 }), { upserted: lastRows, gone }));
  await waitFor(() => expect(readLine(canvas)).toHaveTextContent(/^Reading 0 of 1 branch…$/));
  await expect(listIn(canvas)).toHaveAttribute("aria-busy", "true");

  const read = reading({ done: 1, of: 1 });
  const done: ReposModel = {
    ...read,
    workspaces: [{ ...read.workspaces[0], read: { kind: "read", at: "2026-11-28T09:00:00Z" } }],
  };
  await said(
    anEvent(generation + 1, done, { upserted: [aFolder("purlis", "branch-000", UNFINISHED)] }),
  );
  await waitFor(() => expect(readLine(canvas)).toBeNull());
  await expect(listIn(canvas)).not.toHaveAttribute("aria-busy", "true");
}

/** **"N not read yet" counts the folders not read** (R-031's line): 93 of 133, then 90 after
 *  three more are read; none left, no line. */
async function the_not_read_line_counts_unread_folders(canvas: Canvas) {
  await waitFor(() => expect(within(listIn(canvas)).getByText("93 not read yet")).toBeVisible());
  await said(readUpTo(1, 40, 43));
  await waitFor(() => expect(within(listIn(canvas)).getByText("90 not read yet")).toBeVisible());
  await expect(readLine(canvas)).toHaveTextContent(/^Reading 43 of 133 branches…$/);
}

/** **Reading 40 of 133 branches**: 40 read, 93 not, the list busy. Pictured as it opens. */
export const Reading: Story = {
  beforeEach: answering(() => reading()),
  play: async ({ canvasElement }) => {
    await waitFor(() =>
      expect(readLine(canvasElement)).toHaveTextContent(/^Reading 40 of 133 branches…$/),
    );
    await expect(listIn(canvasElement)).toHaveAttribute("aria-busy", "true");
    await pictureNow();
    await the_not_read_line_counts_unread_folders(canvasElement);
    await the_list_is_busy_while_the_branches_are_read(canvasElement, 2);
    await waitFor(() =>
      expect(within(listIn(canvasElement)).queryByText(/not read yet$/)).toBeNull(),
    );
  },
};

// --- S:Empty and S:NoFolders --------------------------------------------------------------------

/** **With no repos, the view says so and offers Add a repo…** (R-341, R-436): both lines word
 *  for word, and the button, reached by the keyboard, opens the workspace's Repos settings. */
async function with_no_repos_the_view_offers_add_a_repo(canvas: Canvas) {
  const story = within(canvas);
  await waitFor(() => expect(story.getByText("No repos in this workspace")).toBeVisible());
  await expect(story.getByText("Add a repo and its branch folders are listed here.")).toBeVisible();
  const asked: SettingsLinkAsk[] = [];
  const hear = (event: Event) => asked.push((event as CustomEvent<SettingsLinkAsk>).detail);
  window.addEventListener(SETTINGS_LINK, hear);
  try {
    const add = story.getByRole("button", { name: "Add a repo…" });
    await tabInto(() => add);
    await untilFocused(() => add, "Add a repo…");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(asked).toEqual([
        { plane: PLANE, link: { group: "workspace.repos", workspace: WORKSPACE } },
      ]),
    );
  } finally {
    window.removeEventListener(SETTINGS_LINK, hear);
  }
}

/** **`S:Empty`**: a workspace with no repos. */
export const Empty: Story = {
  beforeEach: answering(noRepos),
  play: async ({ canvasElement }) => with_no_repos_the_view_offers_add_a_repo(canvasElement),
};

/** **With repos and no branch folders, the view says chats cut them** (R-341, R-436). */
async function with_no_folders_the_view_says_chats_cut_them(canvas: Canvas) {
  const story = within(canvas);
  await waitFor(() => expect(story.getByTestId("repos-empty")).toBeVisible());
  await expect(story.getByTestId("repos-empty")).toHaveTextContent(
    /^No branch folders\. ?Chats cut one as they start\.$/,
  );
  await expect(story.queryByRole("button")).toBeNull();
  await expect(story.queryByText("No repos in this workspace")).toBeNull();
}

/** **`S:NoFolders`**: two repos, no branch folder in either. */
export const NoFolders: Story = {
  beforeEach: answering(noFolders),
  play: async ({ canvasElement }) => with_no_folders_the_view_says_chats_cut_them(canvasElement),
};

// --- At twice the text --------------------------------------------------------------------------

/** **At twice the text, in the Panel and the sidebar** (R-464's stand-in, T3's
 *  `atTwiceTheText`): the smart-ide workspace's 168 folders, long names among them and the last
 *  ten not read yet; nothing scrolls sideways and no row lies over another. */
async function at_twice_the_text_nothing_scrolls_sideways(canvas: Canvas) {
  await expect(getComputedStyle(document.documentElement).fontSize).toBe("28px");
  await waitFor(() => expect(folderRows(canvas)).toHaveLength(168));
  expectReadableAtTwiceTheText(within(listIn(canvas)).getAllByRole("row").slice(0, 12));
}

/** **The 168 folders in the Panel, at twice the text.** */
export const AtTwiceTheTextInThePanel: Story = {
  decorators: [atTwiceTheText],
  beforeEach: answering(() => smartIde({ notRead: 10 })),
  play: async ({ canvasElement }) => at_twice_the_text_nothing_scrolls_sideways(canvasElement),
};

/** **The 168 folders in the sidebar, at twice the text.** */
export const AtTwiceTheTextInTheSidebar: Story = {
  args: { width: 300 },
  decorators: [atTwiceTheText],
  beforeEach: answering(() => smartIde({ notRead: 10 })),
  play: async ({ canvasElement }) => at_twice_the_text_nothing_scrolls_sideways(canvasElement),
};
