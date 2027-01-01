// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The program a Kubernetes context signs in with, asked about before it runs**: as Where asks,
 * with everything a kubeconfig can hand it, asked again once something changed, and among the
 * fields of a pool's Settings. Held to axe, walked by the keyboard and pictured in every pictured
 * theme cell.
 */
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import type { SignInProgram as Asked } from "../bindings";
import { expectFocusInSight, picturedWhole } from "../stories.testkit";
import { SignInProgram } from "./SignInProgram";

const PLAIN = { text: "", hidden: false, several: false, left_out: false, cut: false };

const ASKS: Asked = {
  id: "q1",
  context: "kind-team",
  kubeconfig: "/Users/me/.kube/config",
  program: "/opt/homebrew/bin/team-login",
  arguments: [
    { text: "get-token", hidden: false, several: false, left_out: false, cut: false },
    { text: "--cluster=team", hidden: false, several: false, left_out: false, cut: false },
  ],
  variables: [],
  server: {
    text: "https://10.0.0.1:6443",
    hidden: false,
    several: false,
    left_out: false,
    cut: false,
  },
  proxy: null,
  certificate_file: "/Users/me/.kube/team-ca.pem",
  certificate: "b5d4045c3f466fa91fe2cc6abe79232a1a57cdf104f7a26e716e0a1e2789df78",
  certificate_name: null,
  unencrypted: false,
  unchecked: false,
  acts_as: [],
  interactive_mode: null,
  cluster_details: null,
  changed: [],
};

const EVERYTHING: Asked = {
  ...ASKS,
  id: "q2",
  arguments: [
    { text: "get-token", hidden: false, several: false, left_out: false, cut: false },
    { text: "--client-secret", hidden: false, several: false, left_out: false, cut: false },
    { text: "", hidden: true, several: false, left_out: false, cut: false },
    { text: "--password=", hidden: true, several: false, left_out: false, cut: false },
  ],
  variables: [
    {
      name: "PATH",
      value: {
        text: "/opt/team/tools:/usr/bin",
        hidden: false,
        several: false,
        left_out: false,
        cut: false,
      },
    },
    {
      name: "TEAM_PROFILE",
      value: { text: "", hidden: true, several: true, left_out: false, cut: false },
    },
  ],
  proxy: {
    text: "http://proxy.example:3128",
    hidden: false,
    several: false,
    left_out: true,
    cut: false,
  },
  certificate_name: "api.team.example",
  unencrypted: true,
  server: { ...PLAIN, text: "http://10.0.0.1:6443" },
  unchecked: true,
  acts_as: ["as: ada", "as-groups: admins"],
  interactive_mode: "IfAvailable",
  cluster_details: [
    { name: "audience", value: { ...PLAIN, text: "team" } },
    { name: "apiToken", value: { ...PLAIN, hidden: true } },
  ],
};

const meta = {
  component: SignInProgram,
  afterEach: picturedWhole,
  args: {
    asks: ASKS,
    of: { pool: null, kubeconfig: "/Users/me/.kube/config", context: "kind-team" },
    onAnswered: () => undefined,
    onAnother: () => undefined,
  },
  beforeEach: () => {
    mockIPC((cmd) =>
      cmd === "sign_in_program_value"
        ? { text: "made-up-value", hidden: false, several: false, left_out: false, cut: false }
        : null,
    );
  },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof SignInProgram>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The first time: the keyboard starts on the heading, and reaches the yes on purpose. */
export const Asks: Story = {
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    const yes = canvas.getByRole("button", { name: "Run this program" });
    await expect(yes).not.toHaveFocus();
    canvas.getByRole("heading", { name: "kind-team signs in with a program" }).focus();
    await userEvent.tab();
    await expect(yes).toHaveFocus();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Choose another context" })).toHaveFocus();
    await expectFocusInSight();
  },
};

/** Every row, a certificate that isn't checked, and one hidden value shown by the keyboard. */
export const Everything: Story = {
  args: { asks: EVERYTHING },
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getAllByText(/^value not shown/)).toHaveLength(4);
    canvas.getByRole("button", { name: "Show the value of --client-secret" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText("made-up-value")).toBeVisible());
    await expect(
      canvas.getByRole("button", { name: "Hide the value of --client-secret" }),
    ).toHaveFocus();
    await expectFocusInSight();
  },
};

/** Asked again, naming what changed. */
export const Changed: Story = {
  args: { asks: { ...ASKS, id: "q3", changed: ["arguments", "proxy"] } },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText(/^These changed since you last said yes: arguments, proxy\./),
    ).toBeVisible();
  },
};

/** Among a form's fields, as a pool's Settings and Add a cluster pool ask it. */
export const AmongFields: Story = {
  args: { inline: true },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByRole("region", { name: "kind-team signs in with a program" }),
    ).toBeVisible();
  },
};
