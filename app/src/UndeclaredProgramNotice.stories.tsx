// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A program a chat's runner refused to run, which its persona declares no tool for** (#9736):
 * the Notice on the chat's pane with the line that declares it, where it goes, Copy the line and
 * Open Sandbox settings, the same Notice where the core had no line to show, and the one that says
 * only the Allow is left once the line is in place (#10050), or that you refused it (#10177).
 * Drawn in every cell of the theme matrix, light and dark among them.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import type { UndeclaredProgram } from "./bindings";
import { UndeclaredProgramLine } from "./UndeclaredProgramNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/home/op/project";

const PSQL: UndeclaredProgram = {
  persona: "devops",
  program: "psql",
  line: 'psql = { vault = "db", as = "PGPASSWORD env", key = "pass" }',
  table: "[sandbox.personas.devops.tools]",
  file: "purlis.toml",
  dropped: [],
  waits_for_the_allow: false,
  refused_here: false,
};

function Pane({ undeclared }: { undeclared: UndeclaredProgram }) {
  return (
    <div style={{ inlineSize: 720 }}>
      <UndeclaredProgramLine plane={PLANE} session={3} undeclared={undeclared} />
    </div>
  );
}

const meta = {
  component: Pane,
  args: { undeclared: PSQL },
} satisfies Meta<typeof Pane>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **The line that declares it**: Tab reaches Copy the line first. */
export const WithTheLine: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/did not run psql/);
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Copy the line" }),
      "Tab reaches Copy the line",
    );
    expectFocusInSight();
    await expect(canvas.getByRole("button", { name: "Open Sandbox settings" })).toBeVisible();
  },
};

/** **No line to show**: the core left the program out, and says why; Sandbox settings stays. */
export const NoLineToShow: Story = {
  args: {
    undeclared: {
      ...PSQL,
      program: null,
      line: null,
      dropped: [
        "The runner named a program that is not a plain program name, so there is no line to show.",
      ],
    },
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/did not run a program/);
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open Sandbox settings" }),
      "Tab reaches Open Sandbox settings",
    );
    expectFocusInSight();
    await expect(canvas.queryByRole("button", { name: "Copy the line" })).toBeNull();
  },
};

/** **Only the Allow is left** (#10050): the line is in place, so nothing to copy; Tab reaches
 *  Open Sandbox settings first. */
export const WaitsForTheAllow: Story = {
  args: { undeclared: { ...PSQL, waits_for_the_allow: true } },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/only the Allow is left/);
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open Sandbox settings" }),
      "Tab reaches Open Sandbox settings",
    );
    expectFocusInSight();
    await expect(canvas.queryByRole("button", { name: "Copy the line" })).toBeNull();
  },
};

/** **You refused the line** (#10177): it says so, never that the Allow is left; Tab reaches Open
 *  Sandbox settings first. */
export const YouRefusedTheLine: Story = {
  args: { undeclared: { ...PSQL, refused_here: true } },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/you refused that line on this machine/);
    await expect(canvas.queryByText(/only the Allow is left/)).toBeNull();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open Sandbox settings" }),
      "Tab reaches Open Sandbox settings",
    );
    expectFocusInSight();
  },
};
