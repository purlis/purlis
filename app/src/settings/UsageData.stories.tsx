// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › Usage data** (#10708, spec #10702): each state Settings can show it in, over a core with
 * a test recipient (`usageData.testkit.ts`), since no build has a real one yet. Drawn, held to
 * axe, walked by the keyboard and pictured in every pictured theme cell
 * (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks } from "@tauri-apps/api/mocks";
import {
  expectFocusInSight,
  inAWindow,
  pictureNow,
  tabInto,
  untilFocused,
} from "../stories.testkit";
import { SENT, standIn, standing, WAITING, type Core } from "../usageData.testkit";
import { SettingGroup } from "./components";
import { LiveRow, ShownWhile } from "./SettingsTab";
import type { LiveSetting } from "./groups";
import { usageDataGroup } from "./usageData";

let core: Core;

function UsageData() {
  const group = usageDataGroup();
  return (
    <SettingGroup label={group.label} help={group.help}>
      {group.settings.map((one) => (
        <ShownWhile key={one.id} useShown={(one as LiveSetting).useShown}>
          <LiveRow setting={one as LiveSetting} />
        </ShownWhile>
      ))}
    </SettingGroup>
  );
}

const meta = {
  component: UsageData,
  // What this machine holds: a story's `parameters.core`, nothing answered by default.
  beforeEach: ({ parameters }) => {
    core = standIn(parameters.core as Partial<Core> | undefined);
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 720 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof UsageData>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A machine that said yes a while ago: an ID it had before, one send waiting, three made. */
const ON = standing("yes", false, { waiting: WAITING, sent: SENT });

const dialogs = () => within(document.body);

async function takesTheKeyboard(control: HTMLElement, what: string) {
  control.focus();
  await untilFocused(() => control, `${what} takes the keyboard`);
  expectFocusInSight();
}

async function tabsTo(name: string, inside: ReturnType<typeof within>) {
  await tabInto(() => inside.getByRole("radio", { name }));
  expectFocusInSight();
}

/** A window that holds the whole page, whose foot would else be cut from the picture. */
const tallEnough = () => inAWindow(1200, 1100);

async function closedByEsc(press: (keys: string) => Promise<void>) {
  await press("{Escape}");
  await waitFor(() => expect(dialogs().queryByRole("dialog")).toBeNull());
}

/** **Unanswered**: nothing chosen for the person; Tab reaches Send, and Space keeps a yes. */
export const Unanswered: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("button", { name: "See exactly what's sent…" });
    for (const radio of canvas.getAllByRole("radio")) await expect(radio).not.toBeChecked();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("radio", { name: "Send" }), "Tab reaches Send");
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(core.answers).toEqual([true]));
    await waitFor(() => expect(canvas.getByRole("radio", { name: "Send" })).toBeChecked());
  },
};

/** **On**: what waits and every send are listed; Enter opens the exact bytes of each, Esc closes. */
export const On: Story = {
  parameters: { core: { usage: ON } },
  play: async ({ canvas, userEvent }) => {
    const next = await canvas.findByRole("grid", { name: "Waiting to be sent" });
    await takesTheKeyboard(within(next).getByRole("row"), "the next send");
    await userEvent.keyboard("{Enter}");
    await dialogs().findByRole("dialog", { name: "Waiting to be sent" });
    await closedByEsc(userEvent.keyboard);
    const list = await canvas.findByRole("grid", { name: "Sent from this computer" });
    await takesTheKeyboard(within(list).getAllByRole("row")[1], "a send");
    await userEvent.keyboard("{Enter}");
    const dialog = await dialogs().findByRole("dialog");
    // The dialog fades in: its bytes are read once it has.
    await waitFor(() => expect(within(dialog).getByText(SENT[1].bytes)).toBeVisible());
    await closedByEsc(userEvent.keyboard);
  },
};

/** **On, with nothing recorded yet**: both lists say so, and Enter opens a sample's bytes. */
export const NothingYet: Story = {
  parameters: { core: { usage: standing("yes") } },
  play: async ({ canvas, userEvent }) => {
    await expect(await canvas.findByText("Nothing is waiting to be sent.")).toBeVisible();
    await expect(canvas.getByText("This computer lists no sends.")).toBeVisible();
    await takesTheKeyboard(
      canvas.getByRole("button", { name: "See exactly what's sent…" }),
      "See exactly what's sent…",
    );
    await userEvent.keyboard("{Enter}");
    await dialogs().findByRole("dialog", { name: "What usage data sends" });
    await closedByEsc(userEvent.keyboard);
  },
};

/** **Off**: a no holds nothing, so there is nothing to ask to have deleted. */
export const Off: Story = {
  parameters: { core: { usage: standing("said_no") } },
  play: async ({ canvas }) => {
    await waitFor(() => expect(canvas.getByRole("radio", { name: "Don't send" })).toBeChecked());
    await expect(canvas.getByRole("button", { name: "Delete my data…" })).toBeDisabled();
    await tabsTo("Don't send", canvas);
  },
};

/** **Turned off**: one key stops it, and only then are the deleted IDs offered, once. */
export const TurnedOff: Story = {
  parameters: { core: { usage: ON }, screenshot: "page" },
  play: async ({ canvas, userEvent }) => {
    await waitFor(() => expect(canvas.getByRole("radio", { name: "Send" })).toBeChecked());
    await takesTheKeyboard(canvas.getByRole("radio", { name: "Send" }), "Send");
    await userEvent.keyboard("{ArrowDown}");
    const offer = await dialogs().findByRole("dialog", { name: "Usage data is off" });
    await expect(core.answers).toEqual([false]);
    await waitFor(() => expect(within(offer).getByText(/7c1e9b52/)).toBeVisible());
    await userEvent.tab();
    expectFocusInSight();
  },
};

/** **Delete my data**: every ID with its Copy and where to write; Esc closes, nothing changed. */
export const DeleteMyData: Story = {
  parameters: { core: { usage: ON }, screenshot: "page" },
  play: async ({ canvas, userEvent }) => {
    const button = canvas.getByRole("button", { name: "Delete my data…" });
    await waitFor(() => expect(button).toBeEnabled());
    await takesTheKeyboard(button, "Delete my data…");
    await userEvent.keyboard("{Enter}");
    await dialogs().findByRole("dialog", { name: "Delete my data" });
    await closedByEsc(userEvent.keyboard);
    await expect(core.answers).toEqual([]);
    await userEvent.keyboard("{Enter}");
    const again = await dialogs().findByRole("dialog", { name: "Delete my data" });
    await waitFor(() => expect(within(again).getByText(/7c1e9b52/)).toBeVisible());
    await userEvent.tab();
    expectFocusInSight();
  },
};

/** **`DO_NOT_TRACK` over a yes**: said on the page, and Don't send can still be reached. */
export const HeldByDoNotTrack: Story = {
  parameters: {
    core: { usage: standing("do_not_track", true, { waiting: WAITING, sent: SENT }) },
  },
  play: async ({ canvas, userEvent }) => {
    await tallEnough();
    await expect(await canvas.findByText("Usage data is off")).toBeVisible();
    await takesTheKeyboard(canvas.getByRole("radio", { name: "Send" }), "Send");
    await pictureNow();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(core.answers).toEqual([false]));
    await closedByEsc(userEvent.keyboard);
  },
};

/** **`DO_NOT_TRACK` before any answer**: a yes is out of reach while it is set. */
export const DoNotTrackUnanswered: Story = {
  parameters: { core: { usage: standing("not_answered", true) } },
  play: async ({ canvas }) => {
    await tallEnough();
    await expect(await canvas.findByText("Usage data is off")).toBeVisible();
    await expect(canvas.getByRole("radio", { name: "Send" })).toBeDisabled();
    await tabsTo("Don't send", canvas);
  },
};

/** **A build with no recipient**, as every build is today: it says that it cannot send. */
export const CannotSend: Story = {
  parameters: { core: { usage: standing("no_recipient") } },
  play: async ({ canvas }) => {
    await expect(await canvas.findByText("This build cannot send usage data")).toBeVisible();
    await expect(canvas.getByRole("radio", { name: "Send" })).toBeDisabled();
    await tabsTo("Don't send", canvas);
  },
};

/** **A yes to other terms**: paused, with nothing chosen until the person chooses again. */
export const OtherTerms: Story = {
  parameters: { core: { usage: standing("other_terms", false, { sent: SENT }) } },
  play: async ({ canvas }) => {
    await tallEnough();
    await expect(await canvas.findByText(/has changed since you said yes/)).toBeVisible();
    for (const radio of canvas.getAllByRole("radio")) await expect(radio).not.toBeChecked();
    await tabsTo("Send", canvas);
  },
};

/** **Not read**: why, and no claim about what waits or was sent. */
export const Unread: Story = {
  parameters: { core: { unread: "purlis could not read Usage data on this machine: denied" } },
  play: async ({ canvas }) => {
    await expect((await canvas.findAllByText(/could not be read/))[0]).toBeVisible();
    await expect(canvas.queryByText(/lists no sends/)).toBeNull();
  },
};

/** **A no that could not be kept**: Send is still chosen, and it says that sending goes on. */
export const NotKept: Story = {
  parameters: {
    core: { usage: ON, fails: "purlis could not keep your answer: the disk is full." },
  },
  play: async ({ canvas, userEvent }) => {
    await waitFor(() => expect(canvas.getByRole("radio", { name: "Send" })).toBeChecked());
    await tabsTo("Send", canvas);
    await userEvent.keyboard("{ArrowDown}");
    await expect(await canvas.findByText(/goes on sending it until a Don't send/)).toBeVisible();
    await expect(canvas.getByRole("radio", { name: "Send" })).toBeChecked();
  },
};

/** **A no that left the sent list behind**: once the offer is closed, the page says where it is. */
export const SentListLeft: Story = {
  parameters: {
    core: {
      usage: ON,
      sentListLeft:
        "purlis could not delete the list of what this machine sent: it is locked. Delete /config/usage-data/usage-data-sent.json yourself.",
    },
  },
  play: async ({ canvas, userEvent }) => {
    await waitFor(() => expect(canvas.getByRole("radio", { name: "Send" })).toBeChecked());
    await tabsTo("Send", canvas);
    await userEvent.keyboard("{ArrowDown}");
    await dialogs().findByRole("dialog", { name: "Usage data is off" });
    await closedByEsc(userEvent.keyboard);
    await expect(canvas.getByText(/Delete .* yourself/)).toBeVisible();
  },
};

/** **No sample to show**: a yes is out of reach, since nobody can see what it is a yes to. */
export const NoSample: Story = {
  parameters: { core: { usage: standing("not_answered", false, { question: null }) } },
  play: async ({ canvas }) => {
    await tallEnough();
    await expect(await canvas.findByText("Usage data cannot be turned on now")).toBeVisible();
    await expect(canvas.getByRole("radio", { name: "Send" })).toBeDisabled();
    await tabsTo("Don't send", canvas);
  },
};

/**
 * **The privacy notice**: Enter opens it over the page, and Esc closes it. Not pictured: the notice
 * has stories of its own (`PrivacyNotice.stories.tsx`), and the page is `Unanswered`'s.
 */
export const PrivacyNotice: Story = {
  parameters: { screenshot: false },
  play: async ({ canvas, userEvent }) => {
    const button = await canvas.findByRole("button", { name: "Read the privacy notice…" });
    await takesTheKeyboard(button, "the privacy notice");
    await userEvent.keyboard("{Enter}");
    await dialogs().findByRole("dialog", { name: "Privacy notice" });
    await closedByEsc(userEvent.keyboard);
  },
};
