// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Pool setup's Try it and its last screen** (#4483): every state, drawn, held to axe, walked by
 * the keyboard and pictured in every pictured theme cell. The core is faked at its command
 * boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { PoolSetupCheck, PoolSetupCodeSize, PoolSetupStep } from "../bindings";
import { expectFocusInSight, untilAtWork, untilFocused } from "../stories.testkit";
import { TryStep } from "./TryStep";

/** A line of Try it, said of what its title names, as the core tags it. */
const check = (verdict: string, title: string, more: string | null = null): PoolSetupCheck => ({
  took_ms: null,
  waiting_on: null,
  about: /forge|\bgh\b/i.test(title) ? "identity" : /signed in/.test(title) ? "signins" : "chat",
  verdict,
  title,
  more,
});

const READY: PoolSetupStep = {
  took_ms: null,
  id: "try",
  name: "Try it",
  state: "current",
  line: null,
  findings: [],
  next: {
    id: "start-test-chat",
    label: "Start a test chat",
    does: "Starts a real chat on dev-box, and closes it once it has started. Nothing is sent to it.",
    command: null,
    url: null,
  },
  skippable: false,
  also: null,
  parts: [],
  admin: null,
  undo: null,
  prefill: null,
  forge: null,
  see: null,
  other: null,
  machine: null,
  cause: null,
  checks: [
    check("todo", "A chat starts on dev-box"),
    check("ok", "work is signed in"),
    check("todo", "You're signed in to your forge", "Forge sign-in signs you in."),
  ],
};

const meta = {
  component: TryStep,
  args: {
    step: READY,
    pool: "dev-box",
    plane: "p",
    changed: () => undefined,
    onGo: () => undefined,
    onOpenChat: () => undefined,
    onAddAnother: () => undefined,
  },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof TryStep>;

export default meta;
type Story = StoryObj<typeof meta>;

const faked = (answer: () => unknown) => () => {
  mockIPC((cmd) => (cmd === "pool_setup_try" ? answer() : null));
};

/** Its own button, and what it checks. */
export const Ready: Story = {
  beforeEach: faked(() => new Promise(() => undefined)),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const start = canvas.getByRole("button", { name: "Start a test chat" });
    start.focus();
    await expect(start).toHaveFocus();
    await expectFocusInSight();
  },
};

/** The chat is starting. */
export const Trying: Story = {
  beforeEach: faked(() => new Promise(() => undefined)),
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Start a test chat" }));
    await canvas.findByRole("heading", { name: "Trying it for real" });
    await expect(canvas.getByRole("status")).toHaveTextContent("Starting a chat on dev-box");
    // Cancel stands beside the busy button while the chat starts (#4976).
    const cancel = canvas.getByRole("button", { name: "Cancel" });
    cancel.focus();
    await untilFocused(() => cancel, "Cancel");
    await expectFocusInSight();
    await untilAtWork(() => canvas.getByRole("button", { name: "Starting a test chat" }));
  },
};

/** The chat didn't start, with nothing else to fix: what happened, and Try again. */
export const DidntStartWithinTime: Story = {
  beforeEach: faked(() => ({
    failed: {
      why: "The chat on dev-box didn't start within 2 minutes. Its harness may be waiting on a question, so open a chat there yourself and answer it, then try again.",
      step: null,
    },
  })),
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Start a test chat" }));
    const again = await canvas.findByRole("button", { name: "Try again" });
    again.focus();
    await expect(again).toHaveFocus();
    await expectFocusInSight();
  },
};

/** The chat didn't start: what happened, and the one thing to try. */
export const TheChatDidntStart: Story = {
  beforeEach: faked(() => ({
    failed: {
      why: "work isn't signed in on dev-box's runner. Sign it in on the Sign-ins step, then try again.",
      step: "signins",
    },
  })),
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Start a test chat" }));
    // The step's heading takes the keyboard as it changes, and Tab walks on from there.
    const heading = await canvas.findByRole("heading", { name: "Try it didn't pass" });
    await untilFocused(() => heading, "the step's heading");
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Go to Sign-ins" }),
      "Go to Sign-ins",
    );
    expectFocusInSight();
    // Try again stands beside it, the next stop of the keyboard.
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Try again" }), "Try again");
    expectFocusInSight();
  },
};

/** The last screen: everything passed. */
export const EverythingPassed: Story = {
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    const open = canvas.getByRole("button", { name: "Open a chat on dev-box" });
    open.focus();
    await untilFocused(() => open, "Open a chat");
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    // The next control is Add another pool (#6256).
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Add another pool" })).toHaveFocus();
    await expectFocusInSight();
  },
  args: {
    step: {
      ...READY,
      state: "done",
      next: null,
      checks: [
        check("ok", "A chat started on dev-box"),
        check("ok", "work is signed in"),
        check("ok", "You're signed in to your forge: octocat on github.com"),
      ],
    },
  },
};

/** The last screen with a step skipped: works, except for this. */
export const WorksExceptForThis: Story = {
  args: {
    step: {
      ...READY,
      state: "done",
      next: null,
      checks: [
        check("ok", "A chat started on dev-box"),
        check("ok", "work is signed in"),
        check("skip", "Forge sign-in was skipped", "Setup didn't sign you in to your forge."),
      ],
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const open = canvas.getByRole("button", { name: "Open a chat on dev-box" });
    open.focus();
    await expect(open).toHaveFocus();
    await expectFocusInSight();
  },
};

/** A pool on another machine (#6272): once its chat started, how long a docker command takes there. */
export const LinkRoundTrip: Story = {
  // The step as the core reads it again once the try kept its chat's start.
  args: {
    step: {
      ...READY,
      checks: [check("ok", "A chat started on dev-box"), ...READY.checks.slice(1)],
    },
  },
  beforeEach: faked(() => ({
    failed: null,
    cancelled: false,
    workspace: "web",
    forge: [],
    link: {
      about: "link",
      verdict: "ok",
      title: "A docker command on dev-box answers in 48 ms, from start to answer.",
      more: null,
    },
  })),
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await userEvent.click(canvas.getByRole("button", { name: "Start a test chat" }));
    await expect(
      await canvas.findByText(
        "A docker command on dev-box answers in 48 ms, from start to answer.",
      ),
    ).toBeVisible();
    const start = canvas.getByRole("button", { name: "Start a test chat" });
    start.focus();
    await expect(start).toHaveFocus();
    await expectFocusInSight();
  },
};

/** What the core measured of this workspace's largest clone against dev-box's limit (#9925). */
const OVER: PoolSetupCodeSize = {
  workspace: "smart-ide",
  clone: "purlis",
  mib: 2550,
  limit_mib: 1024,
  over: {
    key: "codeSize",
    said: "it needs 2550 MiB, over this pool's limit of 1024 MiB (Largest code sent to a runner): raise it to 3200 MiB",
    raise_to: 3200,
    older_runner: null,
  },
};

/** The core of a pool whose limit holds `measured` until the limit is raised. */
const measuring = (measured: PoolSetupCodeSize) => () => {
  let raised = false;
  mockIPC((cmd) => {
    if (cmd === "pool_setup_try") return new Promise(() => undefined);
    if (cmd === "pool_setup_code_size")
      return raised ? { ...measured, limit_mib: null, over: null } : measured;
    if (cmd === "pool_limit_set") {
      raised = true;
      return null;
    }
    return null;
  });
};

/**
 * **This workspace's largest clone is over the pool's limit** (#9925): said before the try, by the
 * clone's name, with the limit that holds it one press away, so the first chat isn't refused only
 * once its code is sent.
 */
export const TheCodeIsOverThePoolsLimit: Story = {
  beforeEach: measuring(OVER),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByText("purlis is over dev-box's code limit");
    const raise = canvas.getByRole("button", { name: "Raise the limit to 3200 MiB" });
    raise.focus();
    await expect(raise).toHaveFocus();
    await expectFocusInSight();
  },
};

/**
 * The limit raised from Try it: the notice and its button go, the line that says the new limit
 * takes the keyboard, and Tab goes on to the try (#9925).
 */
export const TheLimitIsRaised: Story = {
  beforeEach: measuring(OVER),
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    const raise = await canvas.findByRole("button", { name: "Raise the limit to 3200 MiB" });
    raise.focus();
    await userEvent.keyboard("{Enter}");
    const said = await canvas.findByRole("status");
    await expect(said).toHaveTextContent("dev-box's code limit is now 3200 MiB.");
    await untilFocused(() => said, "the line that says the new limit, once raised");
    await expect(canvas.queryByText("purlis is over dev-box's code limit")).toBeNull();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Start a test chat" })).toHaveFocus();
    await expectFocusInSight();
  },
};

/** Code past the most the limit can be: said, with no value to raise it to (#9925). */
export const TheCodeIsOverTheMostALimitCanBe: Story = {
  beforeEach: measuring({
    workspace: "smart-ide",
    clone: "purlis",
    mib: 70000,
    limit_mib: 1024,
    over: {
      key: "codeSize",
      said: "it needs 70000 MiB, over this pool's limit of 1024 MiB (Largest code sent to a runner), more than this limit can be: send less than 65536 MiB",
      raise_to: null,
      older_runner: null,
    },
  }),
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await canvas.findByText("purlis is over dev-box's code limit");
    await expect(canvas.queryByRole("button", { name: /Raise the limit/ })).toBeNull();
    const start = canvas.getByRole("button", { name: "Start a test chat" });
    start.focus();
    await expect(start).toHaveFocus();
    await expectFocusInSight();
  },
};
