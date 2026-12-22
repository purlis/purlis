// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A persona's hosts and each of its tool lines, each answered on its own** (#10139, spec
 * #10133): the rows the arrival Notice and Settings › Sandbox draw. The core is faked at its
 * command boundary, and each press it is sent is kept for the story to read.
 */
import { useState, type ComponentProps } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PersonaHosts, SandboxState } from "./bindings";
import { PersonaLines } from "./PersonaLines";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/Users/you/work/shop";

const READ = "sentry-cli with sentry-read from vault devops as SENTRY_TOKEN env";
const WRITE = "sentry-cli with sentry-write from vault devops as SENTRY_TOKEN env";
const CURL = "curl with api-token from vault devops as API_TOKEN env";
const CAUTION =
  "curl can show the values it is handed in the chat's output; allow it only for a persona you trust with them.";

/** devops after the person allowed its read line and before they answered its write line. */
const DEVOPS: PersonaHosts = {
  persona: "devops",
  hosts: ["10.0.0.5:6443"],
  reached: ["10.0.0.5:6443"],
  tools: [READ, WRITE, CURL],
  digest: "whole",
  allowed: false,
  default: false,
  waiting: false,
  hosts_allowed: false,
  hosts_digest: "hosts",
  lines: [
    { name: "sentry-read", line: READ, digest: "read", state: "allowed" },
    { name: "sentry-write", line: WRITE, digest: "write", state: "waiting" },
    { name: "curl", line: CURL, digest: "curl", state: "refused", caution: CAUTION },
  ],
};

const STATE: SandboxState = {
  on: true,
  offer: false,
  said: null,
  never: [],
  hosts_changed: null,
  presets_changed: null,
  presets: [],
  persona_hosts: [DEVOPS],
  besides: { project_hosts: 0, your_hosts: 0, folders: 0 },
  policy: null,
};

/** What the core was asked to press, for the story to read. */
let pressed: unknown[] = [];

const meta = {
  component: PersonaLines,
  args: { plane: PLANE, one: DEVOPS, onPressed: fn() },
  beforeEach: () => {
    pressed = [];
    mockIPC((cmd, args) => {
      if (cmd === "press_persona_line") {
        pressed.push(args);
        return structuredClone(STATE);
      }
      return null;
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof PersonaLines>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * As the arrival Notice draws them: each line says where it stands, the waiting write line alone
 * offers Allow and Refuse, and the caution is said beside the one line it is about. The keyboard
 * reaches the hosts' Allow, then the write line's Allow and Refuse; Refuse sends that line alone,
 * bound to the digest it showed.
 */
export const EachLineStandsOnItsOwn: Story = {
  play: async ({ canvasElement, args }) => {
    const rows = within(canvasElement).getByRole("list", {
      name: "devops's hosts and tools, one by one",
    });
    const [hosts, read, write, curl] = within(rows).getAllByRole("listitem");
    await expect(hosts).toHaveTextContent("Hosts: 10.0.0.5:6443. Waits for you.");
    await expect(read).toHaveTextContent("Allowed on this machine.");
    await expect(within(read).queryByRole("button")).toBeNull();
    await expect(write).toHaveTextContent("Waits for you.");
    await expect(curl).toHaveTextContent(`You refused it on this machine. ${CAUTION}`);
    await expect(read).not.toHaveTextContent("curl can show");
    await expect(within(curl).queryByRole("button")).toBeNull();

    await userEvent.tab();
    await untilFocused(
      () => within(hosts).getByRole("button", { name: "Allow devops's hosts" }),
      "the keyboard reaches the hosts' Allow",
    );
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(write).getByRole("button", { name: "Allow devops's sentry-write" }),
      "Tab goes on to the write line's Allow",
    );
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(write).getByRole("button", { name: "Refuse devops's sentry-write" }),
      "Tab goes on to its Refuse",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(pressed).toEqual([
        {
          plane: PLANE,
          persona: "devops",
          tool: "sentry-write",
          digest: "write",
          press: "refuse",
        },
      ]),
    );
    await waitFor(() => expect(args.onPressed).toHaveBeenCalled());
    await userEvent.tab({ shift: true });
    await untilFocused(
      () => within(write).getByRole("button", { name: "Allow devops's sentry-write" }),
      "Shift+Tab goes back out",
    );
  },
};

/**
 * As Settings › Sandbox draws them, with Revoke: an allowed line offers Refuse and Revoke, a
 * refused one Allow and Revoke, and allowed hosts Revoke. Revoke sends that line alone.
 */
export const SettingsOffersRevokePerLine: Story = {
  args: {
    revoke: true,
    one: { ...DEVOPS, hosts_allowed: true },
  },
  play: async ({ canvasElement }) => {
    const rows = within(canvasElement).getByRole("list", {
      name: "devops's hosts and tools, one by one",
    });
    const [hosts, read, , curl] = within(rows).getAllByRole("listitem");
    await expect(hosts).toHaveTextContent("Hosts: 10.0.0.5:6443. Allowed on this machine.");
    await expect(within(curl).getByRole("button", { name: "Allow devops's curl" })).toBeVisible();

    await userEvent.tab();
    await untilFocused(
      () => within(hosts).getByRole("button", { name: "Revoke devops's hosts" }),
      "the keyboard reaches the hosts' Revoke",
    );
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(read).getByRole("button", { name: "Refuse devops's sentry-read" }),
      "Tab goes on to the read line's Refuse",
    );
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(read).getByRole("button", { name: "Revoke devops's sentry-read" }),
      "Tab goes on to its Revoke",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(pressed).toEqual([
        { plane: PLANE, persona: "devops", tool: "sentry-read", digest: "read", press: "revoke" },
      ]),
    );
  },
};

/**
 * A policy that forbids persona tools locks every line: each says so, and nothing is offered
 * for it, not even in Settings. Its hosts, which the policy leaves alone, are still asked.
 */
export const ALockedLineOffersNothing: Story = {
  args: {
    revoke: true,
    one: {
      ...DEVOPS,
      tools: [],
      lines: [
        { name: "sentry-read", line: READ, digest: "read", state: "locked" },
        { name: "sentry-write", line: WRITE, digest: "write", state: "locked" },
      ],
    },
  },
  play: async ({ canvasElement }) => {
    const rows = within(canvasElement).getByRole("list", {
      name: "devops's hosts and tools, one by one",
    });
    const [hosts, read, write] = within(rows).getAllByRole("listitem");
    await expect(read).toHaveTextContent("Locked by policy: no chat gets it");
    await expect(write).toHaveTextContent("Locked by policy: no chat gets it");
    await expect(within(read).queryByRole("button")).toBeNull();
    await expect(within(write).queryByRole("button")).toBeNull();

    await userEvent.tab();
    await untilFocused(
      () => within(hosts).getByRole("button", { name: "Allow devops's hosts" }),
      "the keyboard reaches the hosts' Allow, the one thing offered",
    );
    expectFocusInSight();
  },
};

/**
 * A policy locks out every host while your Allow of them is still kept (#10177): Settings keeps
 * the row, says no chat reaches them, and offers Revoke alone.
 */
export const HostsLockedByPolicyKeepRevoke: Story = {
  args: {
    revoke: true,
    hostsLocked: true,
    one: {
      ...DEVOPS,
      reached: [],
      tools: [],
      lines: null,
      hosts_allowed: null,
      hosts_digest: null,
      hosts_held: "as-listed",
    },
  },
  play: async ({ canvasElement }) => {
    const [hosts] = within(canvasElement).getAllByRole("listitem");
    await expect(hosts).toHaveTextContent(
      "Hosts: 10.0.0.5:6443. Locked by policy: no chat reaches them. Your Allow is kept.",
    );
    await expect(within(hosts).getAllByRole("button")).toHaveLength(1);

    await userEvent.tab();
    await untilFocused(
      () => within(hosts).getByRole("button", { name: "Revoke devops's hosts" }),
      "the keyboard reaches Revoke",
    );
    expectFocusInSight();
  },
};

/** The rows as Settings holds them: drawn from what the core answers a press with. */
function AsSettingsHoldsThem(args: ComponentProps<typeof PersonaLines>) {
  const [one, setOne] = useState(args.one);
  return (
    <PersonaLines {...args} one={one} onPressed={(now) => setOne(now.persona_hosts[0] ?? one)} />
  );
}

/**
 * That Revoke takes its row away (#10177): what it did is said where the row was, and the
 * keyboard keeps its place there.
 */
export const ARevokeOfLockedHostsSaysWhatItDid: Story = {
  args: HostsLockedByPolicyKeepRevoke.args,
  render: (args) => <AsSettingsHoldsThem {...args} />,
  beforeEach: () => {
    mockIPC((cmd, args) => {
      if (cmd !== "press_persona_line") return null;
      pressed.push(args);
      const gone = { ...DEVOPS, reached: [], tools: [], lines: null, hosts_digest: null };
      return { ...STATE, persona_hosts: [gone] };
    });
  },
  play: async ({ canvas }) => {
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Revoke devops's hosts" }),
      "the keyboard reaches Revoke",
    );
    await userEvent.keyboard("{Enter}");
    await expect(
      await canvas.findByText("You took back your Allow of devops's hosts on this machine."),
    ).toBeVisible();
    await expect(canvas.queryByRole("button")).toBeNull();
    await expect(pressed).toEqual([
      { plane: PLANE, persona: "devops", tool: null, digest: "", press: "revoke" },
    ]);
    await untilFocused(
      () => canvas.getByRole("group", { name: "devops's hosts and tools" }),
      "the keyboard keeps its place",
    );
  },
};
