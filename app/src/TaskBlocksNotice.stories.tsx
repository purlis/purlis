// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The one question for several tasks, and its reason box** (#2088): at rest, with **Say why…**
 * open, after a task joined, and after the tasks' connections timed out while the person was
 * answering.
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, userEvent, waitFor, within } from "storybook/test";
import type { ChatBlocked } from "./bindings";
import { TaskBlocksNotice } from "./TaskBlocksNotice";
import type { Member } from "./taskAsks";
import { askOfBlock } from "./test-asks";
import { Button } from "./ui/button/Button";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/plane";

const blocked = (session: number, held: boolean): ChatBlocked => ({
  plane: PLANE,
  session,
  operation: "connect",
  kind: "host",
  ours: false,
  harness: "claude",
  said: "a connection to a host",
  offer: "host",
  target: "registry.npmjs.org",
  route: null,
  levels: ["chat", "you", "project"],
  held,
  ruled: null,
});

const member = (session: number, whose: string, held = false): Member => ({
  session,
  whose,
  block: blocked(session, held),
});

function Question({ joins = false, timedOut = false }: { joins?: boolean; timedOut?: boolean }) {
  const [members, setMembers] = useState(() => [
    member(4, "fetch-a", timedOut),
    member(5, "fetch-b", timedOut),
  ]);
  const asks = members
    .flatMap((one) => askOfBlock(one.block))
    .map((ask) => (timedOut ? { ...ask, held_until: undefined } : ask));
  return (
    <div style={{ inlineSize: 560 }}>
      <TaskBlocksNotice
        plane={PLANE}
        group={{
          key: "host:registry.npmjs.org",
          session: 1,
          offer: "host",
          target: "registry.npmjs.org",
          said: "a connection to a host",
          levels: ["chat", "you", "project"],
          members,
        }}
        asks={asks}
        onAnswered={() => {}}
        onKeepBlocked={() => {}}
      />
      {joins && (
        <Button size="sm" onPress={() => setMembers((was) => [...was, member(6, "fetch-c")])}>
          Block fetch-c too
        </Button>
      )}
    </div>
  );
}

const meta = {
  component: Question,
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "keep_sandbox_block_for_tasks" ? [4, 5] : null));
    return () => clearMocks();
  },
} satisfies Meta<typeof Question>;

export default meta;
type Story = StoryObj<typeof meta>;

const keepIn = (canvas: HTMLElement) =>
  within(canvas).getByRole("button", { name: "Keep blocked" });

/** Tabs until `target` holds the keyboard. */
const tabTo = async (target: HTMLElement) => {
  for (let step = 0; step < 8 && document.activeElement !== target; step++) await userEvent.tab();
  await untilFocused(() => target, `Tab reaches ${target.textContent}`);
  expectFocusInSight();
};

const openWhy = async (canvas: HTMLElement) => {
  const why = within(canvas).getByRole("button", { name: "Say why…" });
  await tabTo(why);
  await userEvent.keyboard("{Enter}");
  await waitFor(() => expect(why).toHaveAttribute("aria-expanded", "true"));
  return why;
};

/** At rest: Keep blocked is one press, and Say why… is closed. */
export const Closed: Story = {};

/** **Say why… opens the box under the answers, so no answer moves**: Keep blocked is where it
 *  was, the box follows the answers in the keyboard's order, and Escape closes it. */
export const Open: Story = {
  play: async ({ canvasElement }) => {
    const was = keepIn(canvasElement).getBoundingClientRect();
    const why = await openWhy(canvasElement);
    const now = keepIn(canvasElement).getBoundingClientRect();
    await expect([now.x, now.y]).toEqual([was.x, was.y]);
    const box = within(canvasElement).getByRole("textbox");
    await untilFocused(() => box, "Say why puts the keyboard in the box");
    expectFocusInSight();
    await userEvent.keyboard("half a thought{Escape}");
    await untilFocused(() => why, "Escape gives the keyboard back to Say why");
    await expect(within(canvasElement).queryByRole("textbox")).toBeNull();
    await userEvent.keyboard("{Enter}");
    await userEvent.type(within(canvasElement).getByRole("textbox"), "use the mirror");
  },
};

/** A task joins while the person types: the text stays, and the question says who joined. */
export const AChangedList: Story = {
  args: { joins: true },
  play: async ({ canvasElement }) => {
    await openWhy(canvasElement);
    await userEvent.type(within(canvasElement).getByRole("textbox"), "use the mirror");
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Block fetch-c too" }));
    await expect(within(canvasElement).getByRole("textbox")).toHaveValue("use the mirror");
    await expect(within(canvasElement).getByRole("status")).toHaveTextContent(
      "fetch-c joined this question",
    );
  },
};

/** The held connections timed out while the person was answering: the question says which
 *  tasks, and that the answer still reaches them. */
export const TimedOut: Story = {
  args: { timedOut: true },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByRole("status")).toHaveTextContent(
      "Nobody answered for fetch-a and fetch-b within a minute",
    );
    await openWhy(canvasElement);
  },
};
