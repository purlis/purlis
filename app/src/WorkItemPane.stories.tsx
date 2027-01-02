// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A work item's detail pane** (W12, #738): each state it draws, from stand-ins
 * (`workRows.fixtures.ts`). Reading, a refused read, an item the person may change nothing of (no
 * Edit and no label control), one they may change, its edit, triage rights alone (no description
 * box), a save on its way and a refused save. Drawn in every cell of the theme matrix.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useId } from "react";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { expectFocusInSight, tabInto, untilFocused } from "./stories.testkit";
import { WorkItemPane, type SaveAnswer } from "./WorkItemPane";
import { MAY_NOTHING, MAY_TRIAGE, PICKER_DETAIL, SOME_WORK } from "./workRows.fixtures";

const ROW = SOME_WORK.rows[0];

function Stage(props: Omit<Parameters<typeof WorkItemPane>[0], "holdAs">) {
  // A name of its own for each story drawn: one story's edit never opens the next in it.
  const holdAs = useId();
  return (
    <section className="view-pane view-alone" aria-label="Work · alpha">
      <div className="view-body work-split">
        <WorkItemPane {...props} holdAs={holdAs} />
      </div>
    </section>
  );
}

const meta = {
  component: Stage,
  args: {
    row: ROW,
    said: { read: PICKER_DETAIL },
    onSave: fn(async (): Promise<SaveAnswer> => ({ saved: PICKER_DETAIL.item })),
    onClose: fn(),
    onOpen: fn(),
    onShowChat: fn(),
    onAgain: fn(),
  },
} satisfies Meta<typeof Stage>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Presses Edit from the keyboard: the form opens. */
async function edit(canvasElement: HTMLElement) {
  const button = within(canvasElement).getByRole("button", { name: "Edit" });
  await tabInto(() => button);
  await untilFocused(() => button, "Edit");
  expectFocusInSight();
  await userEvent.keyboard("{Enter}");
  await within(canvasElement).findByRole("group", { name: "Edit acme/api#12" });
}

/** Types a label onto the end of the labels box. */
async function addLabel(canvasElement: HTMLElement) {
  const labels = within(canvasElement).getByRole("textbox", { name: "Labels" });
  await userEvent.click(labels);
  await userEvent.keyboard("{End}, bug");
}

/** Not read yet: it says it is reading, from which forge. */
export const Reading: Story = {
  args: { said: undefined },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText("Reading acme/api#12 from GitHub…")).toBeVisible();
  },
};

/** The forge refused the read: its words, with Try again. */
export const ReadRefused: Story = {
  args: { said: { trouble: "The item could not be read from the forge: 404 Not Found" } },
  play: async ({ canvasElement, args }) => {
    const again = within(canvasElement).getByRole("button", { name: "Try again" });
    await tabInto(() => again);
    await untilFocused(() => again, "Try again");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(args.onAgain).toHaveBeenCalledOnce());
  },
};

/** **No rights**: the item is read, and no Edit nor any label control is drawn. */
export const NoRights: Story = {
  args: { row: { ...ROW, may: MAY_NOTHING } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("The picker still draws its own list.")).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Edit" })).toBeNull();
    await expect(canvas.queryByRole("textbox", { name: "Labels" })).toBeNull();
  },
};

/** **Editable**: the item read, its description as Markdown, and Edit. Open on GitHub from Tab. */
export const Editable: Story = {
  play: async ({ canvasElement, args }) => {
    const open = within(canvasElement).getByRole("button", { name: "Open on GitHub" });
    await tabInto(() => open);
    await untilFocused(() => open, "Open on GitHub");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(args.onOpen).toHaveBeenCalledWith("https://github.com/acme/api/issues/12"),
    );
  },
};

/** **The edit**: labels, milestone and description, Save waiting for a change. */
export const Editing: Story = {
  play: async ({ canvasElement }) => {
    await edit(canvasElement);
    const canvas = within(canvasElement);
    await expect(canvas.getByRole("textbox", { name: "Labels" })).toHaveValue("ui, picker");
    await expect(canvas.getByRole("textbox", { name: "Description" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Save to GitHub" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  },
};

/** **Triage rights alone**: labels and milestone, and no description box. */
export const TriageOnly: Story = {
  args: { row: { ...ROW, may: MAY_TRIAGE } },
  play: async ({ canvasElement }) => {
    await edit(canvasElement);
    const canvas = within(canvasElement);
    await expect(canvas.getByRole("textbox", { name: "Labels" })).toBeVisible();
    await expect(canvas.queryByRole("textbox", { name: "Description" })).toBeNull();
  },
};

/** **Saving**: the forge has not answered yet, and the form holds still. */
export const Saving: Story = {
  args: { onSave: fn(() => new Promise<SaveAnswer>(() => undefined)) },
  play: async ({ canvasElement, args }) => {
    await edit(canvasElement);
    await addLabel(canvasElement);
    const save = within(canvasElement).getByRole("button", { name: "Save to GitHub" });
    await tabInto(() => save);
    await untilFocused(() => save, "Save to GitHub");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(args.onSave).toHaveBeenCalledWith({
        body: null,
        labels: ["ui", "picker", "bug"],
        milestone: null,
      }),
    );
    await expect(
      await within(canvasElement).findByRole("button", { name: "Saving…" }),
    ).toHaveAttribute("aria-disabled", "true");
  },
};

/** **A refused save**: the core's words, and the edit kept to try again. */
export const SaveRefused: Story = {
  args: {
    onSave: fn(async (): Promise<SaveAnswer> => ({
      trouble: "The change was not saved: GitHub said 403 Forbidden",
    })),
  },
  play: async ({ canvasElement }) => {
    await edit(canvasElement);
    await addLabel(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Save to GitHub" }));
    await expect(
      await within(canvasElement).findByText(
        "Not saved. The change was not saved: GitHub said 403 Forbidden",
      ),
    ).toBeVisible();
    await expect(within(canvasElement).getByRole("textbox", { name: "Labels" })).toHaveValue(
      "ui, picker, bug",
    );
  },
};
