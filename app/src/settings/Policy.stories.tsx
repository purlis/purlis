// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings › Project › Policy** (Q308a, instruction 45): the project's template, the families
 * set apart from it, a loosening waiting for Accept, the "would have blocked" count and the
 * enforcement log it opens. Drawn in every cell of the theme matrix. The core is faked at its
 * command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PolicyState, SettingsFile } from "../bindings";
import { forgetPolicies } from "../projectPolicy";
import {
  CARRIED_MERGES,
  ENDED_MERGES,
  GIVEN_BRANCHES,
  TWO_LINES,
  WATCH,
} from "../projectPolicy.fixture";
import { expectFocusInSight, untilFocused } from "../stories.testkit";
import { SettingGroup } from "./components";
import type { LiveSetting } from "./groups";
import { PolicyLogList, PolicyStanding, WouldHaveBlocked, policyGroup } from "./policy";
import { LiveRow } from "./SettingsTab";

const PLANE = "/home/op/project";
const IDS = { id: "policy", labelledBy: "policy-label", describedBy: "policy-help" };

const STATE: PolicyState = {
  ...WATCH,
  waiting: [{ family: "guards.merge", accepted: "enforce", committed: "log" }],
  template: "hold",
  template_default: false,
  overrides: [
    { family: "guards.merge", said: "log", runs: "enforce" },
    { family: "network", said: "off", runs: "enforce" },
  ],
  locked: ["dispatch"],
};

function Page() {
  return (
    <div style={{ inlineSize: 720 }}>
      <span id="policy-label">Template and families</span>
      <PolicyStanding plane={PLANE} ids={IDS} canAccept />
      <WouldHaveBlocked plane={PLANE} ids={{ ...IDS, id: "blocked" }} />
      <PolicyLogList plane={PLANE} ids={{ ...IDS, id: "log" }} />
    </div>
  );
}

const meta = {
  component: Page,
  beforeEach: () => {
    mockIPC((cmd) => {
      if (cmd === "project_policy_state") return STATE;
      if (cmd === "policy_log") return TWO_LINES;
      return null;
    });
    return () => {
      forgetPolicies();
      clearMocks();
    };
  },
} satisfies Meta<typeof Page>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **A loosening waits**: the template, two families set apart, a lock, Accept and the log. */
export const LooseningWaits: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText("Would have blocked: 2");
    await canvas.findByRole("button", { name: "Accept" });
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Accept" }), "Tab reaches Accept");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open the enforcement log" }),
      "Tab reaches Open the enforcement log",
    );
    expectFocusInSight();
    await expect(canvas.getAllByRole("listitem").length).toBeGreaterThan(2);
  },
};

/** **The seal key is foreign or lost**: Accept reads Make a new key and accept. */
export const ForeignKey: Story = {
  beforeEach: () => {
    mockIPC((cmd) => {
      if (cmd === "project_policy_state") return { ...STATE, unsealed: true, key_foreign: true };
      if (cmd === "policy_log") return TWO_LINES;
      return null;
    });
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText("Would have blocked: 2");
    await canvas.findByRole("button", { name: "Make a new key and accept" });
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Make a new key and accept" }),
      "Tab reaches Make a new key and accept",
    );
    expectFocusInSight();
  },
};

/** **Merges carried without the person** (#10657): on a chat's vouch, on one by a chat that has
 *  closed since, and on none. The log alone, with the count that opens it. */
export const CarriedMerges: Story = {
  render: () => (
    <div style={{ inlineSize: 720 }}>
      <span id="policy-label">Enforcement log</span>
      <WouldHaveBlocked plane={PLANE} ids={{ ...IDS, id: "blocked" }} />
      <PolicyLogList plane={PLANE} ids={{ ...IDS, id: "log" }} />
    </div>
  ),
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "policy_log" ? CARRIED_MERGES : null));
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText("Would have blocked: 3");
    await expect(await canvas.findAllByText(/^Carried for #12/)).toHaveLength(3);
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open the enforcement log" }),
      "Tab reaches Open the enforcement log",
    );
    expectFocusInSight();
  },
};

/** **What became of each merge carried without the person** (#10662): merged, queued, refused, not
 *  answered, and not known yet. */
export const CarriedMergesAndWhatBecameOfThem: Story = {
  render: () => (
    <div style={{ inlineSize: 720 }}>
      <span id="policy-label">Enforcement log</span>
      <PolicyLogList plane={PLANE} ids={{ ...IDS, id: "log" }} />
    </div>
  ),
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "policy_log" ? ENDED_MERGES : null));
  },
  play: async ({ canvas }) => {
    await expect(await canvas.findAllByText(/^Carried for #12/)).toHaveLength(5);
    await canvas.findByText(/It merged\.$/);
  },
};

/** **Branches one chat gave another** (D-04): given, not given, and not known yet, each on one row. */
export const GivenBranches: Story = {
  render: () => (
    <div style={{ inlineSize: 720 }}>
      <span id="policy-label">Enforcement log</span>
      <PolicyLogList plane={PLANE} ids={{ ...IDS, id: "log" }} />
    </div>
  ),
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "policy_log" ? GIVEN_BRANCHES : null));
  },
  play: async ({ canvas }) => {
    await expect(
      await canvas.findAllByText(/^(Gave|Could not give|Started to give) /),
    ).toHaveLength(3);
    await canvas.findByText(/^Could not give /);
  },
};

/** The committed file, saying `[merge_lineage] reach = "any"` where `any` holds. */
const settingsFile = (any: boolean): SettingsFile => ({
  which: "shared",
  file: "purlis.toml",
  exists: true,
  text: any ? '[merge_lineage]\nreach = "any"\n' : "",
  refusals: [],
  parsed: true,
  fields: any
    ? [
        {
          path: [{ key: "merge_lineage" }, { key: "reach" }],
          value: { kind: "text", value: "any" },
        },
      ]
    : [],
});

/** **Merges from further down** (#10505), as its page draws it. */
function MergeLineage() {
  const setting = policyGroup(PLANE).settings.find(
    (one) => one.id === "project.policy.merge_lineage",
  );
  return (
    <div style={{ inlineSize: 720 }}>
      <SettingGroup label="Policy">
        <LiveRow setting={setting as LiveSetting} />
      </SettingGroup>
    </div>
  );
}

/** A core whose project is at `state`, with the key in its file or not until it is written. */
function mergeLineage(state: Partial<PolicyState>, any: boolean) {
  let file = settingsFile(any);
  mockIPC((cmd) => {
    if (cmd === "project_policy_state") return { ...WATCH, merges_accepted: true, ...state };
    if (cmd === "project_settings") return { shared: file, local: { ...file, which: "local" } };
    if (cmd === "save_project_settings") {
      file = settingsFile(file.fields.length === 0);
      return { kind: "saved", file };
    }
    return null;
  });
}

/** **Written, not saved**: Tab reaches the switch, and Space writes the key to the file. */
export const MergeLineageWritten: Story = {
  render: () => <MergeLineage />,
  beforeEach: () => mergeLineage({ merge_lineage: "off" }, false),
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/^A chat merges only its own requests/);
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("switch"), "Tab reaches the switch");
    expectFocusInSight();
    await userEvent.keyboard(" ");
    await canvas.findByText("Written. It applies once the project is saved.");
    await expect(canvas.getByRole("switch")).toBeChecked();
  },
};

/** **Saved, not accepted**: it points at the Accept under it on the page. */
export const MergeLineageWaiting: Story = {
  render: () => <MergeLineage />,
  beforeEach: () => mergeLineage({ merge_lineage: "waiting" }, true),
  play: async ({ canvas }) => {
    await canvas.findByText("Saved. Accept it below.");
    await expect(canvas.getByRole("switch")).toBeChecked();
  },
};

/** **On**, with nothing holding the merges it is for. */
export const MergeLineageOn: Story = {
  render: () => <MergeLineage />,
  beforeEach: () => mergeLineage({ merge_lineage: "on" }, true),
  play: async ({ canvas }) => {
    await canvas.findByText("On.");
    await expect(canvas.getByRole("switch")).toBeChecked();
  },
};

/** **On, but held here**: an administrator's lock enforces `guards.merge`. */
export const MergeLineageHeld: Story = {
  render: () => <MergeLineage />,
  beforeEach: () =>
    mergeLineage({ merge_lineage: "on", merges_accepted: false, locked: ["guards.merge"] }, true),
  play: async ({ canvas }) => {
    await canvas.findByText(/^On, but merges are held here: an administrator's lock enforces/);
    await expect(canvas.getByRole("switch")).toBeChecked();
  },
};
