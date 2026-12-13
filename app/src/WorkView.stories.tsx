// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A workspace's Work view** (W6, #737): each state it draws, from the Work model's stand-ins
 * (`workRows.fixtures.ts`). Loading, a refusal, a tracker the forge never answered for, an empty
 * one, the list, the list past its cap and the closed list. Drawn in every cell of the theme
 * matrix; no story draws an age, so none pins a clock.
 *
 * **W15** (#739) adds Start a chat on this, on an open issue's row, and each state a linked chat's
 * card shows: running, needs you, a pull request open, CI failing and a merge request open.
 * **W17a** (#740) draws each on GitLab too, in GitLab's words: running, needs you, a merge request
 * open and its pipeline failed.
 *
 * **W7** (#737) adds Group by: the board (Open and Closed side by side) and the milestones, each
 * with its progress and due day.
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { expectFocusInSight, tabInto, untilFocused } from "./stories.testkit";
import { WorkList, type WorkSaid } from "./WorkView";
import type { WorkModel } from "./bindings";
import type { WorkGroupBy, WorkShown } from "./workRows";
import {
  CAPPED_WORK,
  LIVE_WORK,
  MILESTONE_WORK,
  NO_WORK,
  PAST_CAP_MILESTONE_WORK,
  SOME_WORK,
  UNREAD_WORK,
  withGroups,
} from "./workRows.fixtures";

/** The view as its tab draws it, holding which list is shown so the keyboard can change it. */
function Stage({
  said,
  first = "open",
  firstGroup = "none",
  onOpen,
  onShowChat,
  onStartChat,
  onAgain,
}: {
  said: WorkSaid;
  first?: WorkShown;
  firstGroup?: WorkGroupBy;
  onOpen: (url: string) => void;
  onShowChat: (session: number) => void;
  onStartChat: (key: string) => void;
  onAgain: () => void;
}) {
  const [shown, setShown] = useState<WorkShown>(first);
  const [groupBy, setGroupBy] = useState<WorkGroupBy>(firstGroup);
  return (
    <section className="view-pane view-alone" aria-label="Work · alpha">
      <div className="view-body">
        <WorkList
          workspace="alpha"
          said={said}
          shown={shown}
          onShown={setShown}
          groupBy={groupBy}
          onGroupBy={setGroupBy}
          onOpen={onOpen}
          onShowChat={onShowChat}
          onStartChat={onStartChat}
          onAgain={onAgain}
        />
      </div>
    </section>
  );
}

const meta = {
  component: Stage,
  args: {
    said: { read: SOME_WORK },
    onOpen: fn(),
    onShowChat: fn(),
    onStartChat: fn(),
    onAgain: fn(),
  },
} satisfies Meta<typeof Stage>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Not asked yet: it says it is reading, never an empty list. */
export const Loading: Story = {
  args: { said: undefined },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText("Reading this workspace's work…")).toBeVisible();
    await expect(within(canvasElement).queryByRole("grid")).toBeNull();
  },
};

/** The core refused: its sentence, with Try again. */
export const Refused: Story = {
  args: { said: { trouble: "The workspace alpha is not in this project." } },
  play: async ({ canvasElement, args }) => {
    const again = within(canvasElement).getByRole("button", { name: "Try again" });
    await tabInto(() => again);
    await untilFocused(() => again, "Try again");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(args.onAgain).toHaveBeenCalledOnce());
  },
};

/** No repo of the workspace has been read from its forge yet: said so, not "no issues". */
export const NotReadYet: Story = {
  args: { said: { read: UNREAD_WORK } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText("Not read from the forge yet")).toBeVisible();
    await expect(within(canvasElement).queryByText(/No issues/)).toBeNull();
  },
};

/** The forge answered for every repo, and none has an item. */
export const Empty: Story = {
  args: { said: { read: NO_WORK } },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText("No issues in this workspace's repos"),
    ).toBeVisible();
  },
};

/**
 * **The open list**: each item's key, who can read its repo (unknown said as unknown), its
 * labels, milestone, assignees and linked chats. Enter on a row opens its detail pane (W12); a linked chat
 * open here is a button that brings it to the front.
 */
export const List: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const grid = canvas.getByRole("grid", { name: "Work in alpha" });
    await expect(within(grid).getAllByRole("row")).toHaveLength(4);
    await expect(within(grid).getByText("visibility unknown")).toBeVisible();
    await expect(within(grid).getByText("a chat not open here")).toBeVisible();

    // Tab lands on the first row, the latest changed open item: Enter opens its detail pane.
    const first = () => within(grid).getAllByRole("row")[1];
    await tabInto(() => first());
    await untilFocused(() => first(), "the first row");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(args.onOpen).toHaveBeenCalledWith("github:github.com/acme/api#12"));

    const chat = canvas.getByRole("button", {
      name: "Show the chat Port the picker (port-the-picker)",
    });
    await tabInto(() => chat);
    await untilFocused(() => chat, "the linked chat");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(args.onShowChat).toHaveBeenCalledWith(4));
  },
};

/** **Past the cap**: 200 of each state, and how many there were. In a tab's height, as the
 *  window draws it, so the list scrolls inside the view: 200 rows at full length are a picture
 *  taller than a baseline may be. */
export const Capped: Story = {
  args: { said: { read: CAPPED_WORK } },
  decorators: [
    (Story) => (
      <div style={{ display: "flex", flexDirection: "column", blockSize: 640 }}>
        <Story />
      </div>
    ),
  ],
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByTestId("work-capped")).toHaveTextContent(
      "Showing 200 of 431, the latest changed first",
    );
  },
};

/** **The closed list**, reached from the open one with the arrow keys. */
export const Closed: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const open = canvas.getByRole("radio", { name: /Open/ });
    await tabInto(() => open);
    await untilFocused(() => open, "Open");
    expectFocusInSight();
    await userEvent.keyboard("{ArrowRight}");
    const closed = canvas.getByRole("radio", { name: /Closed/ });
    await untilFocused(() => closed, "Closed");
    expectFocusInSight();
    await waitFor(() => expect(closed).toBeChecked());
    const grid = canvas.getByRole("grid", { name: "Work in alpha" });
    await expect(within(grid).getByText("Drop the old setting")).toBeVisible();
    await expect(within(grid).queryByText("Port the picker")).toBeNull();
  },
};

/** **Start a chat on this** (W15), reached by Tab on an open issue's row: Enter asks for the
 *  picker for that item. */
export const StartAChat: Story = {
  play: async ({ canvasElement, args }) => {
    const start = within(canvasElement).getByRole("button", {
      name: "Start a chat on this: acme/api#14",
    });
    await tabInto(() => start);
    await untilFocused(() => start, "Start a chat on this: acme/api#14");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(args.onStartChat).toHaveBeenCalledWith("github:github.com/acme/api#14"),
    );
  },
};

/** The one row of {@link LIVE_WORK} titled `title`, as a model of its own. */
function oneRow(title: string): WorkModel {
  const rows = LIVE_WORK.rows.filter((row) => row.title === title);
  return withGroups({ rows, open_total: rows.length, closed_total: 0, unread: [] });
}

/** A story of one card state: the row titled `title`, whose chat shows `said`. */
function cardState(title: string, said: string[]): Story {
  return {
    args: { said: { read: oneRow(title) } },
    play: async ({ canvasElement }) => {
      const grid = within(canvasElement).getByRole("grid", { name: "Work in alpha" });
      for (const words of said) await expect(within(grid).getByText(words)).toBeVisible();
      // The chat on the card is still a button that brings it to the front.
      const chat = within(grid).getAllByRole("button", { name: /^Show the chat / })[0];
      await tabInto(() => chat);
      await untilFocused(() => chat, "the linked chat");
      expectFocusInSight();
    },
  };
}

/** A linked chat whose turn is in flight. */
export const ChatRunning: Story = cardState("Speed up the search", ["Running"]);

/** A linked chat in the needs-you queue: an ask or a notice waits on the person. */
export const ChatNeedsYou: Story = cardState("Choose a default theme", ["Needs you"]);

/** A linked chat whose branch has a pull request open. */
export const ChatPullRequestOpen: Story = cardState("Add the export button", ["PR #41 open"]);

/** A linked chat whose pull request's CI failed. */
export const ChatCiFailing: Story = cardState("Fix the flaky upload", [
  "PR #42 open",
  "CI failing",
]);

/** A linked chat on GitLab, whose branch has a merge request open: said in GitLab's words. */
export const ChatMergeRequestOpen: Story = cardState("Rename the settings page", ["MR !7 open"]);

/**
 * **Grouped by state: the board** (W7), reached from the list with the arrow keys on Group by:
 * Open and Closed side by side, each with its count and its rows.
 */
export const Board: Story = {
  args: { said: { read: MILESTONE_WORK } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const list = canvas.getByRole("radio", { name: "List" });
    await tabInto(() => list);
    await untilFocused(() => list, "List");
    expectFocusInSight();
    await userEvent.keyboard("{ArrowRight}");
    const board = canvas.getByRole("radio", { name: "Board" });
    await untilFocused(() => board, "Board");
    await waitFor(() => expect(board).toBeChecked());
    const open = canvas.getByRole("group", { name: "Open" });
    const closed = canvas.getByRole("group", { name: "Closed" });
    await expect(within(open).getByText("Ship the board")).toBeVisible();
    await expect(within(closed).getByText("Drop the old list")).toBeVisible();
    await expect(within(open).queryByText("Drop the old list")).toBeNull();
    // The list's open/closed choice is not drawn: the board shows both.
    await expect(canvas.queryByRole("radio", { name: /^Open/ })).toBeNull();
  },
};

/**
 * **Grouped by milestone** (W7): a group per milestone, those with open items first and the soonest
 * due first, each with its due day, its count said in words and its progress (closed of all its
 * items) as a meter, then the items in no milestone. `1.0` is shared by title across two repos and
 * names both (#9510). The groups are named groups, never landmarks. Tab reaches the first
 * milestone's first row.
 */
export const Milestones: Story = {
  args: { said: { read: MILESTONE_WORK }, firstGroup: "milestone" },
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const due = canvas.getByRole("group", { name: "1.0, due 2026-12-31" });
    await expect(within(due).getByRole("meter", { name: "Progress of 1.0" })).toHaveAttribute(
      "aria-valuetext",
      "2 of 3 closed",
    );
    await expect(within(due).getByText("In acme/api and team/app")).toBeVisible();
    await expect(canvas.getByRole("group", { name: "1.1" })).toBeVisible();
    await expect(canvas.getByRole("group", { name: "No milestone" })).toBeVisible();
    const groups = within(canvas.getByTestId("work-by-milestone"));
    await expect(groups.getAllByRole("heading").map((heading) => heading.textContent)).toEqual([
      "1.0, due 2026-12-31",
      "1.1",
      "No milestone",
    ]);
    await expect(groups.queryAllByRole("region")).toEqual([]);

    const first = () => within(due).getAllByRole("row")[1];
    await tabInto(() => first());
    await untilFocused(() => first(), "the first row of 1.0");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(args.onOpen).toHaveBeenCalledWith("github:github.com/acme/api#31"));
  },
};

/**
 * **A milestone none of whose items is shown** (W7): `0.9`'s twelve items are all closed and older
 * than the latest 200 the model keeps, so its group has its count and full progress, and says none
 * of its items is among those shown, never that it has none.
 */
export const MilestonePastTheCap: Story = {
  args: { said: { read: PAST_CAP_MILESTONE_WORK }, firstGroup: "milestone" },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const past = canvas.getByRole("group", { name: "0.9" });
    await expect(within(past).getByRole("meter", { name: "Progress of 0.9" })).toHaveAttribute(
      "aria-valuetext",
      "12 of 12 closed",
    );
    await expect(
      within(past).getByText("None of its items is among the latest 200 shown"),
    ).toBeVisible();
    await expect(within(past).queryByText("No items in 0.9")).toBeNull();
  },
};

/** A linked chat on GitLab whose turn is in flight. */
export const GitLabChatRunning: Story = cardState("Trim the release notes", ["Running"]);

/** A linked chat on GitLab in the needs-you queue. */
export const GitLabChatNeedsYou: Story = cardState("Pick the icon set", ["Needs you"]);

/** A linked chat on GitLab whose merge request's pipeline failed: GitLab's words, never CI's. */
export const GitLabChatPipelineFailed: Story = cardState("Mend the nightly build", [
  "MR !11 open",
  "Pipeline failed",
]);
