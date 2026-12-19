// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The one question before a chat's tasks are passed its start without the sandbox** (#7612
 * part 2): asked, with its confirm open, after a task joined, unanswered for ten minutes, and a
 * task named with a chat's own marks, drawn inertly.
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, userEvent, waitFor, within } from "storybook/test";
import type { PassOnShown, WaitingShown } from "./bindings";
import { PassOnNotice } from "./PassOnNotice";
import { Button } from "./ui/button/Button";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/plane";

/** Tasks by their names, numbered in order, with no brief to tell them apart unless given. */
const tasksNamed = (names: readonly string[], briefs: readonly string[] = []): WaitingShown[] =>
  names.map((name, id) => ({ id, name, brief: briefs[id] ?? "" }));

const root = (waiting: WaitingShown[], state: PassOnShown["state"] = "asked"): PassOnShown => ({
  session: 3,
  name: "steward 3",
  persona: "steward",
  state,
  waiting,
  held: null,
});

function Question({
  joins = false,
  lapsed = false,
  waiting = ["measure the fetch", "read the CI log", "tidy the docs"],
  briefs = [],
}: {
  joins?: boolean;
  lapsed?: boolean;
  waiting?: string[];
  /** The start of each task's brief, in order: none by default. */
  briefs?: string[];
}) {
  const [tasks, setTasks] = useState(lapsed ? [] : tasksNamed(waiting, briefs));
  return (
    <div style={{ inlineSize: 560 }}>
      <PassOnNotice plane={PLANE} root={root(tasks, lapsed ? "lapsed" : "asked")} />
      {joins && (
        <Button
          size="sm"
          onPress={() =>
            setTasks((was) => [...was, { id: was.length, name: "check the queue", brief: "" }])
          }
        >
          Dispatch check the queue too
        </Button>
      )}
    </div>
  );
}

const meta = {
  component: Question,
  beforeEach: () => {
    mockIPC((cmd) =>
      cmd === "answer_pass_on"
        ? "3 tasks start without the sandbox."
        : cmd === "cancel_pass_on_task"
          ? "'tidy the docs' will not start. The chat that asked for it is told on its next turn."
          : null,
    );
    return () => clearMocks();
  },
} satisfies Meta<typeof Question>;

export default meta;
type Story = StoryObj<typeof meta>;

const runIn = (canvas: HTMLElement) =>
  within(canvas).getByRole("button", { name: "Run its steward tasks without it…" });

/** Tabs until `target` holds the keyboard. */
const tabTo = async (target: HTMLElement) => {
  for (let step = 0; step < 8 && document.activeElement !== target; step++) await userEvent.tab();
  await untilFocused(() => target, `Tab reaches ${target.textContent}`);
  expectFocusInSight();
};

/** Asked: its two answers, and the tasks waiting on it. */
export const Asked: Story = {};

/** **Run asks twice**: its first press opens the confirm under the answers, which starts on
 *  Cancel; the grant is a Shift+Tab away, pressed on purpose. Cancel gives the keyboard back to
 *  Run. */
export const Confirming: Story = {
  play: async ({ canvasElement }) => {
    const run = runIn(canvasElement);
    await tabTo(run);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(run).toHaveAttribute("aria-expanded", "true"));
    const cancel = within(canvasElement).getByRole("button", { name: "Cancel" });
    await untilFocused(() => cancel, "the confirm starts on Cancel");
    expectFocusInSight();
    await userEvent.tab({ shift: true });
    await untilFocused(
      () => within(canvasElement).getByRole("button", { name: "Run them without the sandbox" }),
      "Shift+Tab reaches the grant",
    );
    await userEvent.tab();
    await untilFocused(() => cancel, "Tab comes back to Cancel");
    await userEvent.keyboard("{Enter}");
    await untilFocused(() => run, "Cancel gives the keyboard back to Run");
    await expect(run).toHaveAttribute("aria-expanded", "false");
  },
};

/** A task joins: the list names it as new, and the sentence counts it. */
export const AChangedList: Story = {
  args: { joins: true },
  play: async ({ canvasElement }) => {
    await userEvent.click(
      within(canvasElement).getByRole("button", { name: "Dispatch check the queue too" }),
    );
    const list = within(canvasElement).getByRole("list");
    await expect(list).toHaveTextContent("check the queue (new)");
    const status = within(canvasElement).getByRole("status");
    await expect(status).toHaveTextContent("1 task joined this question");
    // A task's name is never part of the Ask's own sentence, only of its list.
    await expect(status.textContent?.replace(list.textContent ?? "", "")).not.toContain(
      "check the queue",
    );
  },
};

/** Nobody answered within ten minutes: its tasks started sandboxed, and it is still asked. */
export const Lapsed: Story = {
  args: { lapsed: true },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("status")).toHaveTextContent(
      "Nobody answered within 10 minutes",
    );
    await tabTo(runIn(canvasElement));
  },
};

/** A task's name is a chat's words: drawn as they are, never as markup. */
export const ANameWithMarks: Story = {
  args: { waiting: ["<b>tidy</b> ⟦up⟧"] },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("list").querySelector("b")).toBeNull();
  },
};

/** **Two tasks of one name** (#9842): each says the start of its brief, so the person can tell
 *  them apart. */
export const TwoTasksOfOneName: Story = {
  args: {
    waiting: ["tidy up", "tidy up"],
    briefs: ["Tidy the code in the parser.", "Tidy the docs, not the code."],
  },
  play: async ({ canvasElement }) => {
    const items = within(within(canvasElement).getByRole("list")).getAllByRole("listitem");
    await expect(items.map((one) => one.textContent)).toEqual([
      "tidy up (Tidy the code in the parser.) Cancel task",
      "tidy up (Tidy the docs, not the code.) Cancel task",
    ]);
  },
};

/** **One task cancelled** (#9842): each task has its own Cancel task, reached by Tab, which lets
 *  that one task go unstarted and answers nothing else. The core's word is said in the Notice,
 *  and the keyboard stays on the Cancel task pressed, available again once the core answered. */
export const CancelATask: Story = {
  play: async ({ canvasElement }) => {
    const cancel = within(canvasElement).getByRole("button", {
      name: "Cancel task tidy the docs",
    });
    await tabTo(cancel);
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(within(canvasElement).getByRole("status")).toHaveTextContent(
        "'tidy the docs' will not start.",
      ),
    );
    await waitFor(() => expect(cancel).not.toHaveAttribute("aria-disabled"));
    await untilFocused(() => cancel, "the keyboard stays on the Cancel task pressed");
    // Run and Keep are still there to answer for the others.
    await expect(runIn(canvasElement)).toBeVisible();
  },
};
