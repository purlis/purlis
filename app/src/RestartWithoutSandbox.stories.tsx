// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat's sandbox, switched by a restart** (#7612): the chat's list in each state (offered,
 * held with its reason, and the way back for a chat that runs without it), and the one question
 * before a chat restarts without the sandbox, walked by the keyboard. The core is faked at its
 * command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { mockIPC } from "@tauri-apps/api/mocks";
import { expect, fn, screen, userEvent, waitFor, within } from "storybook/test";
import type { Catalogued, Offer } from "./actions";
import { ChatMenuButton } from "./Menus";
import { RestartWithoutSandbox } from "./RestartWithoutSandbox";
import { HELD_SAID } from "./sandboxSwitch";
import { untilFocused, untilFocusWithin, untilSettled, untilVisible } from "./stories.testkit";

/** What the faked core was asked to restart, since the story began. */
const asked = fn();

const meta: Meta<typeof RestartWithoutSandbox> = {
  title: "RestartWithoutSandbox",
  component: RestartWithoutSandbox,
  // The dialog and the menus draw over the page, outside the story's frame.
  parameters: { screenshot: "page" },
  args: {
    plane: "/stories/restart-without-the-sandbox",
    session: 4,
    name: "steward 4",
    onRestarted: fn(),
    onCancel: fn(),
  },
  beforeEach: () => {
    asked.mockClear();
    mockIPC((cmd) => {
      if (cmd !== "restart_chat_without_sandbox") return null;
      asked();
      throw "Policy forbids starting a chat without the sandbox. Set by IT.";
    });
  },
};
export default meta;
type Story = StoryObj<typeof RestartWithoutSandbox>;

const page = (canvasElement: HTMLElement) => within(canvasElement.ownerDocument.body);

/** It opens on Cancel; Tab reaches Why, and Return there asks the core nothing. */
export const Asked: Story = {
  play: async ({ canvasElement }) => {
    const on = page(canvasElement);
    const cancel = await on.findByRole("button", { name: "Cancel" });
    await untilFocused(() => cancel, "It starts on Cancel");
    const why = on.getByLabelText("Why (optional)");
    for (let step = 0; step < 5 && document.activeElement !== why; step++) await userEvent.tab();
    await untilFocused(() => why, "Tab reaches Why");
    await userEvent.keyboard("the simulator{Enter}");
    await expect(why).toHaveValue("the simulator");
    await expect(asked).not.toHaveBeenCalled();
  },
};

/** The core's refusal is said in the question, which keeps what was typed. */
export const Refused: Story = {
  play: async ({ canvasElement }) => {
    const on = page(canvasElement);
    await userEvent.type(await on.findByLabelText("Why (optional)"), "the simulator");
    const restart = on.getByRole("button", { name: "Restart without the sandbox" });
    restart.focus();
    await userEvent.keyboard("{Enter}");
    await expect(await on.findByRole("alert")).toHaveTextContent("Policy forbids");
    await waitFor(() => expect(restart).not.toHaveAttribute("aria-disabled"));
    await untilFocused(() => restart, "The keyboard is still on the answer that was refused");
    await expect(on.getByLabelText("Why (optional)")).toHaveValue("the simulator");
  },
};

const row = (id: string, title: string, over: Partial<Offer> = {}): [string, Offer] => [
  `${id}:4`,
  {
    id: `${id}:4`,
    title,
    name: "steward 4",
    available: true,
    reason: "",
    does: { verb: "nothing" },
    ...over,
  },
];
const listed = (sandbox: [string, Offer]): Catalogued =>
  new Map([
    row("chat.rename", "Rename chat steward 4…"),
    row("chat.restart", "Restart chat steward 4"),
    sandbox,
    row("chat.end", "End chat steward 4…", { note: "Ends the program it runs." }),
  ]);
const WITHOUT = "Restart chat steward 4 without the sandbox…";

/** The chat's … and its Restart ▸, opened by the keyboard, with the row `named` found in it. */
const opened = (named: string) => async () => {
  screen.getByRole("button", { name: "More for steward 4" }).focus();
  await userEvent.keyboard("{Enter}");
  await untilFocusWithin(() => screen.queryByRole("menu"), "The menu takes the keyboard");
  // Settled before Restart opens: its submenu is placed beside the row where the row then is, and
  // a row still sliding in leaves it a part of a pixel off, so its words a pixel higher or lower.
  await untilSettled(screen.getByRole("menu"));
  const restarts = () => screen.queryByRole("menuitem", { name: "Restart" });
  await userEvent.keyboard("{ArrowDown}");
  await untilFocused(restarts, "The arrow reaches Restart");
  await userEvent.keyboard("{ArrowRight}");
  const first = () => screen.queryByRole("menuitem", { name: "Restart chat" });
  await untilFocused(first, "Restart opens on its first row");
  await untilVisible(() => screen.queryByRole("menuitem", { name: named }), "its row is shown");
  await untilSettled(screen.getByRole("menuitem", { name: named }));
};

/** A chat in the sandbox. */
export const InItsList: Story = {
  render: () => (
    <ChatMenuButton session={4} offers={listed(row("chat.unsandbox", WITHOUT))} onPress={fn()} />
  ),
  play: opened("Restart without the sandbox…"),
};

/** A chat policy keeps in the sandbox: the row is off, and says why and where to look. */
export const HeldByPolicy: Story = {
  render: () => (
    <ChatMenuButton
      session={4}
      offers={listed(
        row("chat.unsandbox", WITHOUT, { available: false, reason: HELD_SAID.policy }),
      )}
      onPress={fn()}
    />
  ),
  play: opened("Restart without the sandbox…"),
};

/** A chat that runs without the sandbox: the way back, in the same place. */
export const RunningWithout: Story = {
  render: () => (
    <ChatMenuButton
      session={4}
      offers={listed(row("chat.sandbox", "Restart chat steward 4 in the sandbox"))}
      onPress={fn()}
    />
  ),
  play: opened("Restart in the sandbox"),
};
