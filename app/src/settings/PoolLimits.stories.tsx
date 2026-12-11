// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's limits page** (#4285, variant B): every state a person meets it in, drawn, held to
 * axe, walked by the keyboard and pictured in every pictured theme cell
 * (`docs/component-stories.md`). The core is faked at its command boundary, and holds more limits
 * than the real list does yet, since the page draws whatever it is handed.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PoolCodeFile, PoolLimitRow, PoolLimitsPage } from "../bindings";
import { askLimits } from "../pools";
import { expectFocusInSight, untilFocused } from "../stories.testkit";
import { PoolLimits } from "./PoolLimits";

const row = (
  key: string,
  plain: string,
  unit: string,
  by: number,
  over: Partial<PoolLimitRow> = {},
): PoolLimitRow => ({
  key,
  plain,
  unit,
  default: by,
  default_said: `${by} ${unit}`,
  set: null,
  applies: null,
  refused: null,
  highest_said: null,
  default_by_team: false,
  suggested: null,
  suggested_said: null,
  ...over,
});

const NEXT = "Applies from the next attempt.";

/** Every group, with the ways a row can differ. */
const LIMITS = (
  set: Readonly<Record<string, number>>,
  waiting: readonly string[] = [],
): PoolLimitsPage => {
  const held = (one: PoolLimitRow) => ({ ...one, set: set[one.key] ?? null });
  return {
    groups: [
      {
        label: "Code",
        help: "What purlis sends to the runner.",
        applies: NEXT,
        code_file: null,
        limits: [row("codeSize", "Largest code sent to a runner", "MiB", 1024)].map(held),
      },
      {
        label: "Sign-in",
        help: "Profiles going to the runner and signing in there.",
        applies: NEXT,
        code_file: null,
        limits: [
          row("profileSize", "Most a profile may send: size", "MiB", 128),
          row("profileFiles", "Most a profile may send: files", "files", 8192),
        ].map(held),
      },
      {
        label: "Runner",
        help: "What the runner is made with.",
        applies: "Applies when this runner is next replaced.",
        code_file: null,
        limits: [row("memory", "Memory", "MiB", 4096)].map(held),
      },
      {
        // Its rows differ, so each says when it applies.
        label: "Mixed",
        help: "A group whose limits apply at different times.",
        applies: null,
        code_file: null,
        limits: [
          row("soon", "One that applies soon", "s", 60, { applies: NEXT }),
          row("later", "One that applies later", "MiB", 512, {
            applies: "Applies when this runner is next replaced.",
          }),
        ].map(held),
      },
    ],
    advanced: [
      row("answerWait", "Longest wait for a runner's answer", "s", 30, { applies: NEXT }),
    ].map(held),
    waiting: [...waiting],
  };
};

/**
 * **The Code group as the core hands it** (#9343): both code limits, the file of code settings
 * as read (`null` where it reads it), and a value of the pool's file one of them can't be.
 */
interface CodeGroup {
  file: PoolCodeFile | null;
  refused?: string;
}

/** `page` with its Code group as `code` says, where a story names one. */
const withCode = (page: PoolLimitsPage, code: CodeGroup | undefined): PoolLimitsPage =>
  code === undefined
    ? page
    : {
        ...page,
        groups: page.groups.map((group) =>
          group.label !== "Code"
            ? group
            : {
                ...group,
                code_file: code.file,
                limits: [
                  ...group.limits,
                  row("codeSendTime", "Longest code send", "minutes", 10, {
                    refused: code.refused ?? null,
                  }),
                ],
              },
        ),
      };

/** The core, faked: it holds `set`, and refuses what the real check does. */
function theCore(
  set: Record<string, number>,
  unread?: string,
  refuseSave?: string,
  refusedInFile?: string,
  waiting?: readonly string[],
  refuseReplace?: string,
  teamHighest?: string,
  code?: CodeGroup,
) {
  mockIPC((cmd, args) => {
    if (cmd === "pool_code_reset" && code !== undefined) {
      // Written anew, so read as purlis writes it.
      code.file = null;
      return null;
    }
    const asked = (args ?? {}) as { key: string; typed: string; value: number | null };
    if (cmd === "pool_limits") {
      if (unread === "never") return new Promise(() => undefined);
      if (unread !== undefined) throw unread;
      const page = withCode(LIMITS(set, waiting), code);
      return refusedInFile === undefined && teamHighest === undefined
        ? page
        : {
            ...page,
            groups: page.groups.map((group) => ({
              ...group,
              limits: group.limits.map((one) =>
                one.key === "profileSize"
                  ? {
                      ...one,
                      refused: refusedInFile ?? null,
                      highest_said: teamHighest ?? null,
                      suggested: teamHighest === undefined ? null : 256,
                      suggested_said: teamHighest === undefined ? null : "256 MiB",
                    }
                  : one,
              ),
            })),
          };
    }
    if (cmd === "docker_pool_replace_runner" && refuseReplace !== undefined) throw refuseReplace;
    if (cmd === "pool_limit_check") {
      if (!/^\d+$/.test(asked.typed.trim())) throw "This limit is a whole number";
      if (Number(asked.typed) > 1024) throw "Most a profile may send: size is at most 1024 MiB";
      return Number(asked.typed);
    }
    if (cmd === "pool_limit_set") {
      if (refuseSave !== undefined) throw refuseSave;
      if (asked.value === null) Reflect.deleteProperty(set, asked.key);
      else set[asked.key] = asked.value;
      return null;
    }
    return null;
  });
}

const meta = {
  component: PoolLimits,
  args: { pool: "builds" },
  beforeEach: async ({ parameters }) => {
    theCore(
      { ...(parameters.set as Record<string, number> | undefined) },
      parameters.unread as string | undefined,
      parameters.refuseSave as string | undefined,
      parameters.refusedInFile as string | undefined,
      parameters.waiting as readonly string[] | undefined,
      parameters.refuseReplace as string | undefined,
      parameters.teamHighest as string | undefined,
      parameters.code === undefined ? undefined : { ...(parameters.code as CodeGroup) },
    );
    // The window's limits are held once for every story drawn in this page.
    if (parameters.unread !== "never") await askLimits("builds");
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 720 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof PoolLimits>;

export default meta;
type Story = StoryObj<typeof meta>;

const open = async (canvas: Parameters<NonNullable<Story["play"]>>[0]["canvas"]) => {
  const trigger = await canvas.findByRole("button", { name: "Limits of pool builds" });
  trigger.click();
  await canvas.findByRole("region", { name: "Sign-in" });
};

/** **Folded, with values set**: the row says how many are the person's. */
export const Folded: Story = {
  parameters: { set: { profileSize: 256, memory: 8192 } },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText("2 set by you");
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Limits of pool builds" }),
      "Limits' trigger",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await canvas.findByRole("region", { name: "Sign-in" });
    await userEvent.keyboard("{Enter}");
  },
};

/** **Every limit left alone**: empty boxes showing their defaults, nothing to reset. */
export const AllDefaults: Story = {
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    const box = canvas.getByRole("textbox", { name: "Most a profile may send: size MiB" });
    await expect(box).toHaveValue("");
    await expect(box).toHaveAttribute("placeholder", "128");
    await expect(box).toHaveAccessibleDescription(/Default 128 MiB/);
    await expect(canvas.queryByText("You set this")).toBeNull();
    box.focus();
    await untilFocused(() => box, "a limit's box");
    expectFocusInSight();
    await userEvent.tab();
    expectFocusInSight();
  },
};

/** **Values the person set**: marked, with Reset on, and Reset returns one to the default. */
export const ValuesSet: Story = {
  parameters: { set: { profileSize: 256, memory: 8192 } },
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    const box = canvas.getByRole("textbox", { name: "Largest code sent to a runner MiB" });
    await expect(box).toHaveValue("");
    await expect(canvas.getAllByText("You set this")).toHaveLength(2);
    const size = canvas.getByRole("textbox", { name: "Most a profile may send: size MiB" });
    await expect(size).toHaveValue("256");
    size.focus();
    await untilFocused(() => size, "the set limit's box");
    await userEvent.tab();
    const reset = canvas.getByRole("button", {
      name: "Reset to 128 MiB: Most a profile may send: size on pool builds",
    });
    await untilFocused(() => reset, "Tab goes on to its Reset");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(size).toHaveValue(""));
    await expect(canvas.getAllByText("You set this")).toHaveLength(1);
    await untilFocused(() => size, "Reset hands the keyboard back to its box");
  },
};

/** **A save the core refused**: its words under the box, which keeps what was typed. */
export const SaveRefused: Story = {
  parameters: { refuseSave: "the limit was not saved: this machine's pools could not be read." },
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    const box = canvas.getByRole("textbox", { name: "Most a profile may send: size MiB" });
    await userEvent.type(box, "256{Enter}");
    await canvas.findByText(/the limit was not saved/);
    await expect(box).toHaveValue("256");
  },
};

/** **Still reading**: a pool of its own, whose core has not answered. */
export const Reading: Story = {
  args: { pool: "still-reading" },
  parameters: { unread: "never" },
  play: async ({ canvas }) => {
    (await canvas.findByRole("button", { name: "Limits of pool still-reading" })).click();
    await canvas.findByText("Reading…");
  },
};

/** **A bad value as it is typed**: why, in the core's words, with the box marked and unsaved. */
export const RefusedAsTyped: Story = {
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    const box = canvas.getByRole("textbox", { name: "Most a profile may send: size MiB" });
    await userEvent.type(box, "5000");
    await canvas.findByText(/is at most 1024 MiB/);
    await expect(box).toHaveAttribute("aria-invalid", "true");
    expectFocusInSight();
  },
};

/** **The file holds a value its limit can't be** (#4381): said on that row, with Reset on. */
export const RefusedInTheFile: Story = {
  parameters: {
    refusedInFile:
      "The value in this pool's file can't be used, so this follows purlis's default: Most a profile may send: size is a whole number.",
  },
  play: async ({ canvas }) => {
    await open(canvas);
    await canvas.findByText(/can't be used/);
    await expect(
      canvas.getByRole("button", { name: /Reset to .*Most a profile may send: size/ }),
    ).toBeEnabled();
  },
};

/** **A cluster pool's team set a highest and suggests a value** (#4287): said under the limit. */
export const TeamHighest: Story = {
  parameters: { teamHighest: "The team allows up to 512 MiB." },
  play: async ({ canvas }) => {
    await open(canvas);
    await canvas.findByText("The team allows up to 512 MiB.");
    await canvas.findByRole("button", { name: /^Use 256 MiB/ });
  },
};

/** **Advanced, open**: the uncommon limits, each saying when it applies. */
export const AdvancedOpen: Story = {
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    await userEvent.click(canvas.getByRole("button", { name: "Advanced" }));
    const box = await canvas.findByRole("textbox", {
      name: "Longest wait for a runner's answer s",
    });
    await waitFor(() => expect(box).toBeVisible());
  },
};

/** **The limits could not be read**: why, and Read again. */
export const CouldNotRead: Story = {
  parameters: { unread: "this machine's pools could not be read." },
  play: async ({ canvas }) => {
    (await canvas.findByRole("button", { name: "Limits of pool builds" })).click();
    const said = await canvas.findByRole("alert");
    await within(said).findByText(/could not be read/);
    await expect(canvas.getByRole("button", { name: "Read again" })).toBeVisible();
  },
};

/** **A change waits for the runner to be replaced** (#4286): what changed, and Replace. */
export const ChangeWaitingForReplacement: Story = {
  parameters: { set: { memory: 8192 }, waiting: ["Memory"] },
  play: async ({ canvas }) => {
    await open(canvas);
    await canvas.findByRole("button", { name: "Replace the runner…" });
  },
};

/** **Replace asks first**, and says running chats carry on on the old runner (#4286). */
export const ReplaceAsksFirst: Story = {
  parameters: { set: { memory: 8192 }, waiting: ["Memory"] },
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    await userEvent.click(await canvas.findByRole("button", { name: "Replace the runner…" }));
    const dialog = await within(document.body).findByRole("alertdialog");
    await expect(dialog.textContent).toContain("carry on on the old runner until they end");
  },
};

/** **A refused Replace says why**, with the change still waiting (#4286). */
export const ReplaceRefused: Story = {
  parameters: {
    set: { memory: 8192 },
    waiting: ["Memory"],
    refuseReplace: "Docker did not answer",
  },
  play: async ({ canvas, userEvent }) => {
    await open(canvas);
    await userEvent.click(await canvas.findByRole("button", { name: "Replace the runner…" }));
    const dialog = await within(document.body).findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Replace the runner" }));
    await canvas.findByText(/Docker did not answer/);
  },
};

const openCode = async (canvas: Parameters<NonNullable<Story["play"]>>[0]["canvas"]) => {
  await open(canvas);
  return canvas.findByRole("region", { name: "Code" });
};

/** **The Code group on its defaults** (#9343): both code limits, each saying it is the default. */
export const CodeDefaults: Story = {
  parameters: { code: { file: null } },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    const size = within(code).getByRole("textbox", { name: "Largest code sent to a runner MiB" });
    const time = within(code).getByRole("textbox", { name: "Longest code send minutes" });
    await expect(size).toHaveAccessibleDescription(/Default 1024 MiB/);
    await expect(time).toHaveAccessibleDescription(/Default 10 minutes/);
    await expect(within(code).queryByText("You set this")).toBeNull();
    await expect(within(code).queryByText(/code settings/)).toBeNull();
    size.focus();
    await untilFocused(() => size, "the largest code's box");
    expectFocusInSight();
    // Its Reset is off on the default, so Tab goes straight on.
    await userEvent.tab();
    await untilFocused(() => time, "Tab goes on to the longest send's box");
    expectFocusInSight();
  },
};

/** **A code limit the person set** (#9343): marked as theirs, with Reset on. */
export const CodeSet: Story = {
  parameters: { code: { file: null }, set: { codeSize: 2048 } },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    const size = within(code).getByRole("textbox", { name: "Largest code sent to a runner MiB" });
    await expect(size).toHaveValue("2048");
    await expect(within(code).getAllByText("You set this")).toHaveLength(1);
    size.focus();
    await untilFocused(() => size, "the set limit's box");
    await userEvent.tab();
    const reset = within(code).getByRole("button", {
      name: "Reset to 1024 MiB: Largest code sent to a runner on pool builds",
    });
    await untilFocused(() => reset, "Tab goes on to its Reset");
    expectFocusInSight();
  },
};

/** **A code limit the pool's file holds a value of that it can't be** (#9343): said on its row. */
export const CodeRefusedValue: Story = {
  parameters: {
    code: {
      file: null,
      refused:
        "The value in this pool's file can't be used, so this follows the default. Longest code send is a whole number. Set a value or reset it.",
    },
  },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    const time = within(code).getByRole("textbox", { name: "Longest code send minutes" });
    await expect(time).toHaveAccessibleDescription(/can't be used, so this follows the default/);
    time.focus();
    await untilFocused(() => time, "the refused limit's box");
    await userEvent.tab();
    const reset = within(code).getByRole("button", {
      name: "Reset to 10 minutes: Longest code send on pool builds",
    });
    await untilFocused(() => reset, "Tab goes on to its Reset, on for a refused value");
    expectFocusInSight();
  },
};

/**
 * **The file of code settings cannot be read, with Reset** (#9343): said in the Code group, and
 * Reset writes it anew, after which nothing is said.
 */
export const CodeFileUnreadable: Story = {
  parameters: {
    code: {
      file: {
        state: "unreadable",
        why: "pool-code.json may be read or written by others (mode 644)",
      },
    },
  },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    await within(code).findByText(/purlis could not read pool-code.json/);
    const reset = within(code).getByRole("button", { name: "Reset code settings" });
    reset.focus();
    await untilFocused(() => reset, "the file's Reset");
    expectFocusInSight();
    await userEvent.tab();
    expectFocusInSight();
  },
};

/** **Reset, pressed** (#9343): the file is written anew, and the Code group says nothing more. */
export const CodeFileReset: Story = {
  parameters: {
    code: {
      file: {
        state: "unreadable",
        why: "it is not as purlis writes it",
      },
    },
  },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    const reset = await within(code).findByRole("button", { name: "Reset code settings" });
    reset.focus();
    await untilFocused(() => reset, "the file's Reset");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(within(code).queryByText(/purlis could not read pool-code.json/)).toBeNull(),
    );
  },
};

/** **The file of code settings is from a newer purlis, no Reset** (#9343): said, and Dismiss. */
export const CodeFileNewer: Story = {
  parameters: { code: { file: { state: "newer" } } },
  play: async ({ canvas, userEvent }) => {
    const code = await openCode(canvas);
    await within(code).findByText(/A newer purlis wrote this machine's code settings/);
    await expect(within(code).queryByRole("button", { name: /Reset code settings/ })).toBeNull();
    const dismiss = within(code).getByRole("button", { name: /Dismiss/ });
    dismiss.focus();
    await untilFocused(() => dismiss, "the Notice's Dismiss");
    expectFocusInSight();
    await userEvent.tab();
    expectFocusInSight();
  },
};
