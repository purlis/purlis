// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Your answers about the personas could not be read** (#10239): the Notice in the project's view
 * and in Settings › Sandbox, which says every host and tool waits to be answered again, with Open
 * Sandbox settings. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PersonaHosts, SandboxState } from "./bindings";
import { PersonaAnswersUnreadNotice } from "./PersonaAnswersUnreadNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const DEVOPS: PersonaHosts = {
  persona: "devops",
  hosts: ["10.0.0.5:6443"],
  reached: ["10.0.0.5:6443"],
  tools: [],
  digest: "d1",
  allowed: false,
  default: false,
  waiting: false,
};

const UNREAD: SandboxState = {
  on: true,
  offer: false,
  said: null,
  never: [],
  hosts_changed: null,
  presets_changed: null,
  presets: [],
  persona_hosts: [DEVOPS],
  persona_answers_unread: true,
  besides: { project_hosts: 0, your_hosts: 0, folders: 0 },
  policy: null,
};

const meta = {
  component: PersonaAnswersUnreadNotice,
  args: { plane: "/Users/you/work/shop", at: "pane" },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 720 }}>
        <Story />
      </div>
    ),
  ],
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "sandbox_state" ? structuredClone(UNREAD) : null));
    return () => clearMocks();
  },
} satisfies Meta<typeof PersonaAnswersUnreadNotice>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **They must be given again**: it offers no Allow, and Tab reaches Open Sandbox settings. */
export const AnswerThemAgain: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("status", { name: "Your answers about personas could not be read" });
    await expect(canvas.queryByRole("button", { name: /Allow/ })).toBeNull();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open Sandbox settings" }),
      "Tab reaches Open Sandbox settings",
    );
    expectFocusInSight();
  },
};
