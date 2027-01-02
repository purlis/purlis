// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › This machine › Pools, and Add a pool** (#2679; the person's ruling of 2026-10-30): the
 * group with no pool yet, saying what a pool is, with Add a pool…; the list with one pool's detail
 * (#10265), for one pool and for several; a pool in each state #10240 lists: a newer runner, its
 * runner being changed, changed and not changed, an older runner that holds work, a profile signed
 * out, a cluster pool; a pool whose runner was removed outside purlis (#4149); one whose older
 * runners are kept unchecked; a pool's disk with room, low, almost full, not read and read before
 * its link went (#10756); one on another machine that didn't answer its Remove, offering Forget
 * it here; and the Add a pool dialog with its Image box showing the runner image it is offered.
 * Each is drawn, held to axe, walked by the keyboard, and pictured in every pictured theme cell
 * (`docs/component-stories.md`). The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { AddDockerPoolHost } from "../AddDockerPool";
import type {
  PoolConnection,
  PoolDiskShown,
  PoolMet,
  PoolSetupShown,
  ClusterPoolRow,
  NativeHostRow,
  PoolChange,
  PoolLimitRow,
  PoolLimitsPage,
  PoolLink,
  PoolProfileRow,
  PoolRemoval,
  PoolRow,
  PoolsDisk,
  PoolsShown,
  PoolVersion,
} from "../bindings";
import {
  forgetPools,
  askProfiles,
  dismissUnreachable,
  startAddingAPool,
  stopAddingAPool,
} from "../pools";
import {
  expectFocusInSight,
  pictureNow,
  picturedWhole,
  tabInto,
  untilFocused,
  untilFocusInSight,
} from "../stories.testkit";
import { forgetTheReads } from "../reads";
import { SettingGroup, SettingRow, SettingsLayout } from "./components";
import type { LiveSetting } from "./groups";
import { POOLS, poolsGroup } from "./pools";
import { LiveRow } from "./SettingsTab";

const IMAGE = `ghcr.io/purlis/purlis-runner@sha256:${"4f".repeat(32)}`;
const DEFAULTS = { cpus: "2", memory_mib: 4096, processes: 1024, tmp_mib: 1024 };

const BUILDS: PoolRow = {
  name: "builds",
  image: IMAGE,
  limits: { ...DEFAULTS },
  suspend_after: "24h",
};

/** What a pool's runner says of its version where a story says nothing: this machine's, with no
 *  older runner. */
const LEVEL: PoolVersion = {
  runner: "0.4.2",
  why: null,
  desktop: "0.4.2",
  follows: true,
  draining: 0,
  held: 0,
  named: true,
  newer: false,
  waiting: 0,
  owed: [],
  owed_why: null,
  left: [],
  not_checked: [],
  older: [],
};

/** The profiles a pool's runner keeps where a story says nothing: one, signed in. */
const SIGNED_IN: PoolProfileRow[] = [
  {
    name: "work",
    kind: "claude",
    harness: "Claude Code",
    standing: "signed-in",
    not_kept: null,
    limit: null,
    plans: [],
  },
];

/** What the faked core keeps, and what each runner answers. */
type Kept = {
  pools?: PoolRow[];
  clusters?: ClusterPoolRow[];
  native?: NativeHostRow[];
  link?: PoolLink;
  version?: PoolVersion;
  profiles?: PoolProfileRow[];
  removal?: PoolRemoval;
  /** A new pool's setup, once Add a pool… starts it. */
  setup?: PoolSetupShown;
  /** Every pool's limits and code settings, where a story draws them. */
  limits?: PoolLimitsPage;
  /** What the core says of each pool's disk (#10756), as it is asked: a time in it is by the clock
   *  then. */
  disk?: () => PoolsDisk;
  /** What the runner of the pool so named answers, where it is not what the others do. */
  of?: Record<string, { link?: PoolLink; version?: PoolVersion; profiles?: PoolProfileRow[] }>;
};

/** The core, faked: this machine keeps `pools` and `clusters`, whose runners answer `link`, say
 *  `version` and keep `profiles`, a Remove comes to `removal`, and its release names
 *  {@link IMAGE}. */
function theCore({
  pools = [],
  clusters = [],
  native = [],
  link = { state: "linked" },
  version = LEVEL,
  profiles = SIGNED_IN,
  removal = { state: "removed", left: null },
  setup,
  limits,
  disk = () => ({ pools: [], low: [] }),
  of = {},
}: Kept) {
  let kept = pools;
  mockIPC(
    (cmd, args) => {
      if (cmd === "remove_docker_pool") return removal;
      if (cmd === "pool_setup") return setup;
      if (cmd === "pools_disk") return disk();
      if (cmd === "pool_limits" && limits !== undefined) return limits;
      if (cmd === "pool_setup_add") return { left: null, unpicked: null };
      if (cmd === "pool_connection")
        return {
          route: "ssh://me@build-box",
          identity: null,
          ca: null,
          cert: null,
          key: null,
          key_vault: null,
          key_name: null,
          context: null,
        } satisfies PoolConnection;
      if (cmd === "pool_connection_meet")
        return {
          state: "key",
          algorithm: "ssh-ed25519",
          fingerprint: "SHA256:uNiVztksCsDhcc0u9e8BrsShGA2mYPq2pTEVOBpEeXk",
          known: true,
          known_by_another_type: false,
          revoked: false,
        } satisfies PoolMet;
      // The person's warming setting is kept, as the core keeps it (#7866).
      if (cmd === "set_pool_warms_on_open") {
        const asked = args as { name: string; on: boolean };
        kept = kept.map((one) =>
          one.name === asked.name ? { ...one, warms_on_open: asked.on } : one,
        );
        return null;
      }
      if (cmd === "docker_pools")
        return {
          pools: kept,
          defaults: { ...DEFAULTS },
          suspend_after: "24h",
          frames: 15,
          width: 1280,
          clusters,
          native,
        } satisfies PoolsShown;
      if (cmd === "docker_pool_link") return of[(args as { name: string }).name]?.link ?? link;
      if (cmd === "docker_pool_version")
        return of[(args as { name: string }).name]?.version ?? version;
      if (cmd === "runner_image_of_this_version") return { state: "ours", image: IMAGE };
      if (cmd === "pool_profiles")
        return { kept: of[(args as { pool: string }).pool]?.profiles ?? profiles, addable: [] };
      return [];
    },
    { shouldMockEvents: true },
  );
}

/** The group's one row, as Settings draws a live setting. */
function Row({ setting }: { setting: LiveSetting }) {
  const { control, grouped, error } = setting.useControl();
  return (
    <SettingRow
      setting={setting.id}
      label={setting.label}
      help={setting.help}
      grouped={grouped}
      error={error}
      control={control}
    />
  );
}

/** The Pools group as Settings › You draws it, with the dialog its Add a pool… opens: in project
 *  `plane`, where a story names one, a new pool is set up in the page instead. */
function Pools({ plane }: { plane?: string }) {
  const group = poolsGroup(plane);
  return (
    <>
      <SettingGroup label={group.label} help={group.help}>
        {group.settings.map((one) => (
          <Row key={one.id} setting={one as LiveSetting} />
        ))}
      </SettingGroup>
      <AddDockerPoolHost plane={plane} />
    </>
  );
}

const meta = {
  component: Pools,
  afterEach: picturedWhole,
  // The pools the faked core keeps: a story's `parameters.kept`, none by default.
  beforeEach: async ({ parameters }) => {
    const kept = (parameters.kept as Kept | undefined) ?? {};
    forgetPools();
    forgetTheReads();
    theCore(kept);
    // The window's pools are held once for every story drawn in this page: a pool of the same
    // name another story's faked core answered for is asked again here, so its profiles' line is
    // this core's.
    await Promise.all(
      [...(kept.pools ?? []), ...(kept.clusters ?? []), ...(kept.native ?? [])].map((one) =>
        askProfiles(one.name),
      ),
    );
    return () => {
      stopAddingAPool();
      dismissUnreachable(ON_LAB.name);
      clearMocks();
    };
  },
} satisfies Meta<typeof Pools>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The Pools group, once pool `name`'s detail is shown in it. */
async function thePool(canvas: ReturnType<typeof within>, name: string) {
  const group = await canvas.findByRole("region", { name: "Pools" });
  return { group, detail: await within(group).findByRole("region", { name }) };
}

/** Shows the tab `name` of the pool in `detail`, whose name may go on with its count. */
async function openTab(detail: HTMLElement, name: RegExp) {
  const tab = await within(detail).findByRole("tab", { name });
  await userEvent.click(tab);
  await waitFor(() => expect(tab).toHaveAttribute("aria-selected", "true"));
}

/** **No pool yet**: the group says what a pool is, and Tab reaches its Add a pool…. */
export const NoPoolYet: Story = {
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findByText(/No pool yet\. A pool is a runner on your Docker/);
    const add = within(group).getByRole("button", { name: "Add a pool…" });
    await userEvent.tab();
    await untilFocused(() => add, "Tab reaches Add a pool…");
    expectFocusInSight();
  },
};

/**
 * **One pool, linked and up to date** (#10265): its line in the list and its Overview beside it,
 * its facts as labelled values. Tab goes from its line to its tabs, one Tab stop.
 */
export const WithAPool: Story = {
  parameters: { kept: { pools: [BUILDS] } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { group, detail } = await thePool(canvas, "builds");
    const list = within(group).getByRole("navigation", { name: "Your pools" });
    const line = within(list).getByRole("button", { name: /^builds/ });
    await expect(line).toHaveAttribute("aria-current");
    await within(list).findByText("Linked");
    await within(detail).findByText("Up to date");
    await expect(within(detail).getByText("2 CPUs · 4 GB of memory")).toBeVisible();
    await expect(within(group).queryByText(/No pool yet/)).toBeNull();
    await expect(within(group).getByRole("button", { name: "Add a pool…" })).toBeVisible();
    line.focus();
    await untilFocused(() => line, "the pool's line");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(detail).getByRole("tab", { name: "Overview" }),
      "Tab goes on to the pool's tabs",
    );
    expectFocusInSight();
  },
};

/**
 * **The page in Settings itself** (#10265): the list and the pool shown take the page's whole
 * width, starting where its title and blurb do, with no empty label column beside them.
 */
export const OnTheSettingsPage: Story = {
  parameters: { kept: { pools: [BUILDS, { ...BUILDS, name: "tests" }] } satisfies Kept },
  render: () => {
    const group = poolsGroup("p");
    return (
      <SettingsLayout
        levels={[{ id: "you", label: "You" }]}
        level="you"
        onLevelChange={() => undefined}
        groups={[{ id: POOLS, label: group.label }]}
        group={POOLS}
        onGroupChange={() => undefined}
        filter=""
        onFilterChange={() => undefined}
      >
        <SettingGroup label={group.label} help={group.help}>
          {group.settings.map((one) => (
            <LiveRow key={one.id} setting={one as LiveSetting} />
          ))}
        </SettingGroup>
      </SettingsLayout>
    );
  },
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "builds");
    const title = within(group).getByRole("heading", { name: "Pools", level: 2 });
    const head = title.parentElement?.getBoundingClientRect();
    const list = within(group).getByRole("navigation", { name: "Your pools" });
    await expect(list.getBoundingClientRect().left).toBeCloseTo(head?.left ?? -1, 0);
    await expect(detail.getBoundingClientRect().right).toBeCloseTo(head?.right ?? -1, 0);
  },
};

/**
 * **A pool's Settings** (#10240): its choices grouped by what they change, and Remove apart at the
 * end, saying what it deletes. Tab reaches what the pool runs (#9610),
 * and Remove.
 */
export const PoolSettings: Story = {
  parameters: { kept: { pools: [BUILDS] } satisfies Kept },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "builds");
    await openTab(detail, /^Settings/);
    await tabInto(() => within(detail).getByRole("radio", { name: /^Runs chats\b(?! and)/ }));
    expectFocusInSight();
    await within(detail).findByText(/^Removing the pool deletes its runner/);
    const remove = within(detail).getByRole("button", { name: "Remove pool builds" });
    await tabInto(() => remove);
    await untilFocusInSight("the pool's Remove");
  },
};

/** **A pool's Profiles**: rows of the list family, one Tab stop, and → reaches a profile's own
 *  buttons. */
export const PoolProfilesShown: Story = {
  parameters: { kept: { pools: [BUILDS] } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { detail } = await thePool(canvas, "builds");
    await openTab(detail, /^Profiles/);
    const profiles = await within(detail).findByRole("grid", { name: "Profiles on pool builds" });
    const work = within(profiles).getByRole("row", { name: "work" });
    await tabInto(() => work);
    expectFocusInSight();
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(
      () => within(work).getByRole("button", { name: "Sign out: work on pool builds" }),
      "→ reaches the profile's Sign out",
    );
    expectFocusInSight();
  },
};

/** A machine that runs chats without Docker (#10266). */
const BOX: NativeHostRow = {
  name: "box",
  route: "ssh://ada@build-box",
  fingerprint: "SHA256:uNiVztksCsDhcc0u9e8BgrJXVGDmcKqzc4cYbWw2p5M",
};

/** A pool claimed in the team's cluster (#3292). */
const TEAM: ClusterPoolRow = {
  name: "team",
  context: "kind-team",
  pool: "chats",
  namespace: "agents",
  operator_key: `ed25519:${"0a".repeat(32)}`,
  owned: false,
  network: {
    about: "network",
    verdict: "ok",
    title: "Network policies are enforced",
    more: "Checked from a runner 5 minutes ago.",
    took_ms: null,
    waiting_on: null,
  },
};

/**
 * **Several pools** (#10265): each line says what its pool needs first, a sign-in, an update, a
 * link that is not there, or nothing; the one picked with the keyboard shows beside them.
 */
export const SeveralPools: Story = {
  parameters: {
    kept: {
      pools: [
        BUILDS,
        { ...BUILDS, name: "nightly" },
        { ...BUILDS, name: "tests" },
        { ...BUILDS, name: "spare" },
      ],
      clusters: [TEAM],
      of: {
        nightly: { version: { ...LEVEL, runner: "0.4.1", newer: true } },
        tests: { profiles: [{ ...SIGNED_IN[0], standing: "signed-out" }] },
        spare: { link: { state: "suspended" } },
      },
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const { group } = await thePool(canvas, "builds");
    const list = within(group).getByRole("navigation", { name: "Your pools" });
    await within(list).findByText("Update available");
    await within(list).findByText("Sign-in needed");
    await within(list).findByText("Suspended");
    const tests = within(list).getByRole("button", { name: /^tests/ });
    tests.focus();
    await untilFocused(() => tests, "the line of pool tests");
    await userEvent.keyboard("{Enter}");
    await within(group).findByRole("region", { name: "tests" });
    await expect(tests).toHaveAttribute("aria-current");
    await untilFocused(() => tests, "the line keeps the keyboard");
    expectFocusInSight();
  },
};

/** **Several pools where the page is narrow** (#10265): the list stands over the pool shown. */
export const SeveralPoolsNarrow: Story = {
  parameters: SeveralPools.parameters,
  decorators: [
    (Drawn) => (
      <div style={{ inlineSize: "28rem" }}>
        <Drawn />
      </div>
    ),
  ],
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "builds");
    const list = within(group).getByRole("navigation", { name: "Your pools" });
    await within(list).findByText("Update available");
    await within(list).findByText("Sign-in needed");
    await within(list).findByText("Suspended");
    await expect(list.getBoundingClientRect().bottom).toBeLessThanOrEqual(
      detail.getBoundingClientRect().top + 1,
    );
    const overview = within(detail).getByRole("tab", { name: "Overview" });
    await tabInto(() => overview);
    expectFocusInSight();
  },
};

/** The runner of pool `builds` being changed to the image that builds code (#10241). */
const changing = (id: number, at: PoolChange["at"]): PoolRow => ({
  ...BUILDS,
  changing: { id, kind: "dev_lane", at },
});

/** **Another image picked, before Change runner** (#10410): when sign-ins move, and why not sooner. A
 *  pool of its own name, as what is picked is kept by it. */
export const ImagePicked: Story = {
  parameters: { kept: { pools: [{ ...BUILDS, name: "tools" }] } satisfies Kept },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "tools");
    await openTab(detail, /^Settings/);
    await userEvent.click(
      await within(detail).findByRole("radio", { name: "Runs chats and builds code" }),
    );
    await within(detail).findByText(/^New chats start on a new runner\./);
    const change = within(detail).getByRole("button", { name: "Change runner" });
    await tabInto(() => change);
    expectFocusInSight();
  },
};

/** **A change of a pool's runner, in progress** (#10241): what it does now and its steps, in the
 *  Overview, and the pool's line says it too. Words only: no control of its own. */
export const RunnerChanging: Story = {
  parameters: { kept: { pools: [changing(101, { state: "pulling" })] } satisfies Kept },
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "builds");
    await within(group).findByText("Changing its runner…");
    const steps = within(detail).getByRole("list", { name: "Steps of the change" });
    await expect(within(steps).getAllByRole("listitem")[0]).toHaveAttribute("aria-current", "step");
    await within(detail).findByText("Up to date");
  },
};

/** **A change of a pool's runner, done**: said until the person puts it away. */
export const RunnerChanged: Story = {
  parameters: {
    kept: {
      pools: [{ ...changing(102, { state: "done" }), image_kind: "dev_lane" }],
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "builds");
    await within(detail).findByText(/^Pool builds now runs chats and builds code\./);
    await within(detail).findByText("Up to date");
    const dismiss = within(detail).getByRole("button", { name: /Dismiss/ });
    await tabInto(() => dismiss);
    expectFocusInSight();
  },
};

/** **A change of a pool's runner that failed**: why, and that the pool is as it was. */
export const RunnerChangeFailed: Story = {
  parameters: {
    kept: {
      pools: [
        changing(103, {
          state: "failed",
          why: "Docker could not get the image: no space left on device. The pool is as it was.",
        }),
      ],
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "builds");
    await within(group).findByText("Change failed");
    await within(detail).findByText(/no space left on device/);
    await within(detail).findByText("Up to date");
    const dismiss = within(detail).getByRole("button", { name: /Dismiss/ });
    await tabInto(() => dismiss);
    expectFocusInSight();
  },
};

/**
 * **An older runner that holds work** (#10240): the Overview says so and leads to Older runners,
 * where what it holds is a count that opens to the list. Pictured open.
 */
export const OlderRunnerHoldsWork: Story = {
  args: { plane: "p" },
  parameters: {
    kept: {
      pools: [BUILDS],
      version: {
        ...LEVEL,
        draining: 1,
        left: [
          "a stash in alpha: WIP on main",
          "a commit on no branch in alpha: 4f2a91c",
          "a clone only on the runner: scratch",
        ],
        older: [
          {
            runner: "builds-0a1b2c3d",
            standing: { state: "draining", chats: 0 },
            left: [
              "a stash in alpha: WIP on main",
              "a commit on no branch in alpha: 4f2a91c",
              "a clone only on the runner: scratch",
            ],
          },
        ],
      },
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const { group, detail } = await thePool(canvas, "builds");
    await within(group).findByText("Holds work");
    const show = await within(detail).findByRole("button", { name: "Show older runners" });
    show.focus();
    await untilFocused(() => show, "the Notice's Show older runners");
    await userEvent.keyboard("{Enter}");
    // The button went with its panel: the keyboard is on the tab it showed.
    await untilFocused(
      () => within(detail).getByRole("tab", { name: "Older runners" }),
      "Show older runners leaves the keyboard on its tab",
    );
    const held = await within(detail).findByRole("button", { name: "What it holds: 3 items" });
    await expect(held).toHaveAttribute("aria-expanded", "false");
    await tabInto(() => held);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(held).toHaveAttribute("aria-expanded", "true"));
    await within(detail).findByText("a commit on no branch in alpha: 4f2a91c");
    await expect(within(detail).getByRole("button", { name: "Show devices" })).toBeVisible();
    expectFocusInSight();
  },
};

/** **A cluster pool** (#3292): where it is claimed, in the same detail. */
export const AClusterPool: Story = {
  parameters: { kept: { clusters: [TEAM] } satisfies Kept },
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "team");
    await within(group).findByText("Cluster pool in kind-team, namespace agents");
    await expect(within(detail).getByText("Set by the cluster")).toBeVisible();
    const overview = within(detail).getByRole("tab", { name: "Overview" });
    await tabInto(() => overview);
    expectFocusInSight();
  },
};

/** **A machine that runs chats without Docker** (#10266): where it is, and the key kept for it. */
export const AMachineWithoutDocker: Story = {
  parameters: { kept: { native: [BOX] } satisfies Kept },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "box");
    await expect(within(detail).getByText("ssh://ada@build-box")).toBeVisible();
    const overview = within(detail).getByRole("tab", { name: "Overview" });
    await tabInto(() => overview);
    expectFocusInSight();
  },
};

/** **How such a machine is reached, changed in place** (#10265): over SSH alone, and always the
 *  same machine. */
export const ChangingAMachineWithoutDocker: Story = {
  args: { plane: "p" },
  parameters: { kept: { native: [BOX] } satisfies Kept },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "box");
    await openTab(detail, /^Settings/);
    const address = await within(detail).findByRole("textbox", { name: "The machine's address" });
    await expect(within(detail).getByText(/It has to be the same machine/)).toBeVisible();
    await tabInto(() => address);
    expectFocusInSight();
  },
};

const a_limit = (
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

/** A native host's limits as the core hands them: the groups any pool has, and no runner's shape,
 *  since purlis makes no runner there. */
const BOX_LIMITS: PoolLimitsPage = {
  groups: [
    {
      label: "Code",
      help: "What purlis sends to the runner.",
      applies: "Applies from the next attempt.",
      code_file: null,
      settings: [
        {
          key: "codeTries",
          plain: "Most tries of a code send",
          help: "How many times purlis sends a chat's code to this pool's runner before it gives up, when the link drops during a send.",
          value: "3",
          value_said: "3",
          default_said: "3",
          choices: ["1", "2", "3", "4", "5"],
          choices_said: ["1", "2", "3", "4", "5"],
          origin: "default",
        },
        {
          key: "codeSource",
          plain: "Where history comes from",
          help: "Where this pool's runner gets a repository's history.",
          value: "link",
          value_said: "Always over the link",
          default_said: "Always over the link",
          choices: ["auto", "link"],
          choices_said: ["From the forge when it's faster", "Always over the link"],
          origin: "default",
        },
      ],
      limits: [
        a_limit("codeSize", "Largest code sent to a runner", "MiB", 2048, { set: 2944 }),
        a_limit("codeSendTime", "Longest code send", "minutes", 10),
      ],
    },
    {
      label: "Sign-in",
      help: "Profiles going to the runner and signing in there.",
      applies: "Applies from the next attempt.",
      code_file: null,
      settings: [],
      limits: [
        a_limit("profileSize", "Most a profile may send: size", "MiB", 128),
        a_limit("profileFiles", "Most a profile may send: files", "files", 8192),
        a_limit("signInWait", "Longest wait for a sign-in", "minutes", 15),
      ],
    },
  ],
  advanced: [
    a_limit("answerWait", "Longest wait for a runner's answer", "seconds", 30, {
      applies: "Applies from the next attempt.",
    }),
  ],
  waiting: [],
};

/** **Such a machine's limits** (#10847): the same Code group a Docker pool has, where an error
 *  that names Largest code sent to a runner sends the person, and nothing that shapes a runner. */
export const TheLimitsOfAMachineWithoutDocker: Story = {
  args: { plane: "p" },
  parameters: { kept: { native: [BOX], limits: BOX_LIMITS } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { detail } = await thePool(canvas, "box");
    await openTab(detail, /^Settings/);
    const limits = await within(detail).findByRole("button", { name: /^Limits of pool box/ });
    await tabInto(() => limits);
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const code = await within(detail).findByRole("region", { name: "Code" });
    await expect(within(code).getByText("Where history comes from")).toBeVisible();
    const size = within(code).getByRole("textbox", { name: "Largest code sent to a runner MiB" });
    await expect(size).toHaveValue("2944");
    await expect(within(detail).queryByRole("region", { name: "Runner" })).toBeNull();
    // The browser's own focus, as the Docker pool's stories give this box: it starts below the
    // fold, and WebKit left it there after user-event's Tab, which also resets the selection.
    size.focus();
    await untilFocused(() => size, "the largest code's box");
    await untilFocusInSight("Largest code sent to a runner");
    await userEvent.tab();
    await untilFocused(
      () => within(code).getByRole("button", { name: /^Reset to 2048 MiB: Largest code sent/ }),
      "Tab goes on to its Reset",
    );
    await untilFocusInSight("its Reset");
  },
};

/** **The same on an older kernel** (#10268): which of the sandbox's rules are off there. */
export const AMachineOnAnOlderKernel: Story = {
  parameters: {
    kept: {
      native: [
        {
          ...BOX,
          rules_off:
            "Network rules are off: this machine's kernel is older than Linux 6.7. File rules " +
            "still apply, and purlis itself still checks each connection and each signal.",
        },
      ],
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "box");
    await expect(within(detail).getByText(/^Network rules are off: /)).toBeVisible();
    const overview = within(detail).getByRole("tab", { name: "Overview" });
    await tabInto(() => overview);
    expectFocusInSight();
  },
};

/** **The same after an update** (#10451): the older version still runs, for the chats it has. */
export const AMachineWithAnOlderVersion: Story = {
  parameters: {
    kept: { native: [{ ...BOX, older: [{ version: "0.5.1", chats: 2 }] }] } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "box");
    await expect(within(detail).getByText(/still runs until its 2 chats end/)).toBeVisible();
    const overview = within(detail).getByRole("tab", { name: "Overview" });
    await tabInto(() => overview);
    expectFocusInSight();
  },
};

/** **A cluster pool whose cluster doesn't enforce network policies**: a warning with what it means,
 *  and Check again. */
export const AClusterPoolWithoutNetworkPolicies: Story = {
  parameters: {
    kept: {
      clusters: [
        {
          ...TEAM,
          network: {
            ...TEAM.network,
            verdict: "warn",
            title: "Network policies aren't enforced",
            more: "The pool works, but this cluster doesn't apply purlis's network rules for its runners. Checked from a runner 5 minutes ago.",
          },
        },
      ],
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "team");
    await expect(await within(detail).findByText("Network policies aren't enforced")).toBeVisible();
    await expect(
      within(detail).getByRole("button", { name: "Read about network policies" }),
    ).toBeVisible();
    const again = within(detail).getByRole("button", { name: "Check again" });
    await tabInto(() => again);
    expectFocusInSight();
  },
};

/** **A cluster pool's Settings**: whether it is the person's own, and Remove, which releases its
 *  claim. */
export const AClusterPoolsSettings: Story = {
  parameters: { kept: { clusters: [TEAM] } satisfies Kept },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "team");
    await openTab(detail, /^Settings/);
    const mine = within(detail).getByRole("switch", { name: "This is my own" });
    await expect(mine).not.toBeChecked();
    await expect(within(detail).getByText(/releases its claim in the cluster/)).toBeVisible();
    await tabInto(() => mine);
    expectFocusInSight();
  },
};

/**
 * **A pool moved to a team's own image** (#10265): the choice asks for its digest, and Change runner
 * can't be pressed until there is one.
 */
export const ToATeamsImage: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [BUILDS] } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { detail } = await thePool(canvas, "builds");
    await openTab(detail, /^Settings/);
    await userEvent.click(within(detail).getByRole("radio", { name: "My team's own image" }));
    const change = within(detail).getByRole("button", { name: "Change runner" });
    await expect(change).toHaveAttribute("aria-disabled", "true");
    await userEvent.type(
      within(detail).getByRole("textbox", { name: "Image, by digest" }),
      `registry.example.com/team/runner@sha256:${"1".repeat(64)}`,
    );
    await expect(change).not.toHaveAttribute("aria-disabled", "true");
  },
};

/**
 * **A pool no chat has started on yet** (#10265): its Overview says so and what to do, and like
 * every pool that is there it offers no setup.
 */
export const NoChatYet: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [{ ...BUILDS, unfinished: true }] } satisfies Kept },
  play: async ({ canvas }) => {
    const { group, detail } = await thePool(canvas, "builds");
    await within(detail).findByText(/No chat has started on builds yet\./);
    await expect(within(group).queryByRole("button", { name: /setup/i })).toBeNull();
  },
};

/** A new pool's setup at its first step, as the core reads it. */
const SETUP = {
  kind: "docker",
  pool: null,
  name: null,
  at: "where",
  noticed: false,
  recommended: "docker",
  others: ["builds"],
  contexts: {
    names: [],
    recommended: null,
    chosen: null,
    pools: [],
    joining: false,
    pinned: null,
    key_changed: false,
    signs_in: null,
    kubeconfig: null,
  },
  steps: [
    ["where", "Where chats run"],
    ["pool", "Pool"],
    ["signins", "Sign-ins"],
    ["identity", "Forge sign-in"],
    ["try", "Try it"],
  ].map(([id, name], at) => ({
    id,
    name,
    state: at === 0 ? "current" : "later",
    line: null,
    findings: at === 0 ? ["Docker is ready."] : [],
    next:
      at === 0
        ? {
            id: "use-docker",
            label: "Continue with Docker",
            does: "Keeps Docker on this machine as the place your chats run.",
            command: null,
            url: null,
          }
        : null,
    skippable: false,
    see: null,
    checks: [],
    other: null,
    also: null,
    machine: null,
    cause: null,
    parts: [],
    undo: null,
  })),
} as unknown as PoolSetupShown;

/**
 * **A new pool set up in the page** (#10265): Add a pool… puts New pool in the list, and its steps
 * where the pool shown was, in no tab. Close setup goes back to the pools, the keyboard with it.
 */
export const SettingUpANewPool: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [BUILDS], setup: SETUP } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { group } = await thePool(canvas, "builds");
    await userEvent.click(within(group).getByRole("button", { name: "Add a pool…" }));
    const setup = await within(group).findByRole("region", { name: "New pool" });
    await within(setup).findByRole("heading", { name: "Where should your chats run?" });
    const list = within(group).getByRole("navigation", { name: "Your pools" });
    await expect(within(list).getByRole("button", { name: "New pool" })).toHaveAttribute(
      "aria-current",
    );
    await expect(within(group).queryByRole("button", { name: "Add a pool…" })).toBeNull();
  },
};

/** **The same where the page is narrow**: the list, then the steps, then the one shown. */
export const SettingUpANewPoolNarrow: Story = {
  ...SettingUpANewPool,
  decorators: [
    (Drawn) => (
      <div style={{ inlineSize: "28rem" }}>
        <Drawn />
      </div>
    ),
  ],
};

/** A pool on another machine reached over SSH. */
const FAR: PoolRow = {
  ...BUILDS,
  name: "far",
  machine: "build-box",
  over: "ssh",
  owned: false,
  pin: "{}",
  warms_on_open: true,
};

/**
 * **How a pool's machine is reached, changed in place** (#10265): the machine is checked first, and
 * the key it shows is what the person trusts; until then nothing changes.
 */
export const ChangingTheConnection: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [FAR] } satisfies Kept },
  play: async ({ canvas, userEvent }) => {
    const { detail } = await thePool(canvas, "far");
    await openTab(detail, /^Settings/);
    const address = await within(detail).findByRole("textbox", { name: "The machine's address" });
    await expect(address).toHaveValue("ssh://me@build-box");
    await userEvent.click(within(detail).getByRole("button", { name: "Check this machine" }));
    const met = await within(detail).findByRole("group", { name: "Check it's the right machine" });
    await untilFocused(() => met, "what the machine showed");
    await expect(within(met).getByRole("button", { name: "Trust this machine" })).toBeVisible();
  },
};

/**
 * **Profiles signed out** (#6319): each offers its Sign in, named by the words it shows and then
 * whose and where (`Sign in: work on pool builds`), so a person who says what they see is heard
 * (WCAG 2.5.3, Label in Name, which axe holds here). An opencode profile offers one per plan it
 * signs in here. → goes from a profile's row to its Sign in.
 */
export const ProfilesSignedOut: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      profiles: [
        { ...SIGNED_IN[0], standing: "signed-out" },
        {
          name: "open",
          kind: "opencode",
          harness: "opencode",
          standing: "signed-out",
          not_kept: null,
          limit: null,
          plans: [
            { id: "openai", title: "ChatGPT" },
            { id: "github-copilot", title: "GitHub Copilot" },
          ],
        },
      ],
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const { group, detail } = await thePool(canvas, "builds");
    await within(group).findByText("Sign-in needed");
    await within(detail).findByText(/^2 profiles are signed out on pool builds: work, open\./);
    await openTab(detail, /^Profiles/);
    const profiles = await within(detail).findByRole("grid", { name: "Profiles on pool builds" });
    const work = within(profiles).getByRole("row", { name: "work" });
    await expect(
      within(profiles).getByRole("button", {
        name: "Sign in to GitHub Copilot: open on pool builds",
      }),
    ).toBeVisible();
    await expect(
      within(profiles).getByRole("button", { name: "Sign in to ChatGPT: open on pool builds" }),
    ).toBeVisible();
    work.focus();
    await untilFocused(() => work, "the profile's row");
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(
      () => within(work).getByRole("button", { name: "Sign in: work on pool builds" }),
      "→ reaches the profile's Sign in",
    );
    expectFocusInSight();
  },
};

/** **An older runner waits on a closed project** (#5461): Older runners names the project, when it
 *  was last opened, and what lets the runner go. Words only: no new control, so no keyboard path of
 *  its own. */
export const OlderRunnerWaitsOnAProject: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      version: {
        ...LEVEL,
        draining: 1,
        owed: [
          {
            path: "/Users/you/projects/alpha",
            name: "alpha",
            opened: Math.floor(Date.now() / 1000) - 12 * 86_400 - 60,
            open_now: false,
          },
        ],
        older: [
          {
            runner: "builds-0a1b2c3d",
            standing: { state: "draining", chats: 0 },
            left: [],
          },
        ],
      },
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "builds");
    await openTab(detail, /^Older runners/);
    const said = await within(detail).findByText(
      /An older runner stays until project alpha brings back the work its chats saved on that runner\./,
    );
    await expect(said).toHaveTextContent(
      "alpha is closed, and was last opened 12 days ago. Open alpha to bring its work back.",
    );
    await expect(said).toHaveTextContent(/anything not brought back is deleted with it\./);
  },
};

/** **Two older runners kept unchecked** (the person's ruling of 2026-11-08): each has a line of
 *  its own naming it, what is left of it (a stopped container, or only its saved home), what purlis
 *  does and what lets it go. Words only: no new control, so no keyboard path of its own. */
export const OlderRunnersNotChecked: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      version: {
        ...LEVEL,
        draining: 2,
        not_checked: [
          { runner: "builds-0a1b2c3d", left: "stopped" },
          { runner: "builds-4e5f6a7b", left: "home_only" },
        ],
        older: [
          {
            runner: "builds-0a1b2c3d",
            standing: { state: "not_checked", left: "stopped" },
            left: [],
          },
          {
            runner: "builds-4e5f6a7b",
            standing: { state: "not_checked", left: "home_only" },
            left: [],
          },
        ],
      },
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail } = await thePool(canvas, "builds");
    await openTab(detail, /^Older runners/);
    await expect(
      await within(detail).findByText(/^Older runner builds-0a1b2c3d stays/),
    ).toHaveTextContent(/Start it there and purlis checks it/);
    await expect(within(detail).getByText(/^Older runner builds-4e5f6a7b stays/)).toHaveTextContent(
      /only its saved home is left/,
    );
  },
};

/** **A pool whose runner was removed outside purlis** (#4149): its row says so, and its Notice
 *  says its home went too, with Make the runner again. */
export const RunnerRemoved: Story = {
  parameters: {
    kept: { pools: [BUILDS], link: { state: "removed", home_kept: false } } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("Removed outside purlis");
    await within(group).findByText(/sign-ins kept there/);
    await expect(
      within(group).getByRole("button", { name: "Make the runner again" }),
    ).toBeVisible();
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

/** **A newer runner image is available** (#10066, ruled 2026-12-20): an update kept the pool's
 *  runner, which still works with this version and keeps its sign-ins, so its row says a newer
 *  image is there and offers Update runner, reached from the keyboard. */
export const NewerRunnerImage: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      version: {
        ...LEVEL,
        runner: "0.4.2-dev.16",
        desktop: "0.4.2-dev.17",
        newer: true,
      },
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findByText(
      /A newer runner image, of purlis 0\.4\.2-dev\.17, is available\./,
    );
    const update = within(group).getByRole("button", { name: "Update runner…" });
    await tabInto(() => update);
    await untilFocused(() => update, "Tab reaches Update runner");
    expectFocusInSight();
    await userEvent.tab({ shift: true });
    await waitFor(() => expect(update).not.toHaveFocus());
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

/** **A pool whose runner stopped on a full disk** (#6205): its row says Docker's disk is full,
 *  with the steps that make room, in the core's words (`stopped_on_a_full_disk_said`). */
export const RunnerStoppedOnAFullDisk: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      link: {
        state: "down",
        why:
          "Docker's disk is full, so runner builds stopped. Docker keeps its images, containers " +
          "and volumes on a disk of its own, apart from this computer's. To make room, run docker " +
          "system df to see what takes it, then docker system prune to remove what nothing uses " +
          "(a suspended pool's runner it removes can be made again from its pool, with its " +
          "sign-ins), or give Docker a bigger disk: in Docker Desktop, under Settings, then " +
          "Resources. Then start a chat on the pool, and purlis starts its runner again. The " +
          "runner's last words were: \"purlis: no git hooks at " +
          "/home/purlis/.local/share/dev.purlis.app/git-hooks (No space left on device (os error " +
          '28))"',
      },
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("Not linked");
    await within(group).findByText(/Docker's disk is full/);
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

/** What the core says of the disk of {@link BUILDS}: 210 GB free of 387 GB, but for `with_`. */
const diskOf = (with_: Partial<PoolDiskShown> = {}): PoolDiskShown => ({
  pool: BUILDS.name,
  free: "210 GB of 387 GB",
  rows: [
    { label: "Build outputs", said: "96 GB", at: null },
    { label: "Branch folders", said: "32 GB", at: null },
    { label: "Repositories", said: "20 GB", at: null },
    { label: "Caches", said: "12 GB", at: null },
    { label: "Runner images", said: "4 GB", at: null },
  ],
  why: null,
  at: new Date().toISOString(),
  low: null,
  almost_full: false,
  ...with_,
});

/** The moment `minutes` before now, a little over so no minute turns as it is drawn. */
const minutesAgo = (minutes: number) =>
  new Date(Date.now() - minutes * 60_000 - 5_000).toISOString();

/** The Disk of the pool shown, once its version has settled for the picture. */
async function theDisk(canvas: ReturnType<typeof within>) {
  const { group, detail } = await thePool(canvas, BUILDS.name);
  await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  const disk = within(detail).getByLabelText(/^What holds the disk/);
  // As wide as the facts above it, so no word of it is broken.
  const about = within(detail).getByLabelText(/^About pool/);
  await expect(disk.getBoundingClientRect().width).toBeCloseTo(
    about.getBoundingClientRect().width,
    0,
  );
  return { group, detail, disk };
}

/** **A pool's disk with plenty free** (#10756): what is free of how much, then what holds the rest,
 *  the largest first. Nothing in its line of the list. */
export const DiskWithRoom: Story = {
  parameters: {
    kept: { pools: [BUILDS], disk: () => ({ pools: [diskOf()], low: [] }) } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { group, disk } = await theDisk(canvas);
    await within(disk).findByText("210 GB of 387 GB");
    await expect(within(disk).getByText("Build outputs")).toBeVisible();
    await expect(
      within(group).getByRole("button", { name: /^builds/ }),
    ).toHaveAccessibleDescription("Linked");
  },
};

/** **The disk is low, and older runners hold the most**: the Notice names them before anything
 *  fails, and its button shows them. Its line in the list says so too. */
export const DiskLow: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      version: {
        ...LEVEL,
        draining: 1,
        older: [],
      },
      disk: () => ({
        pools: [
          diskOf({
            free: "21 GB of 387 GB, low",
            rows: [
              { label: "Older runners", said: "180 GB", at: null },
              { label: "Build outputs", said: "110 GB", at: null },
              { label: "Branch folders", said: "32 GB", at: null },
              { label: "Repositories", said: "20 GB", at: null },
              { label: "Caches", said: "12 GB", at: null },
              { label: "Runner images", said: "8 GB", at: null },
            ],
            low: "Disk low, 21 GB free",
          }),
        ],
        low: [
          {
            pools: ["builds"],
            said: "Disk is low on builds: 21 GB free. Older runners hold 180 GB.",
            almost_full: false,
            older: true,
            pool: "builds",
            fall: 1,
            at: null,
          },
        ],
      }),
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const { group, detail } = await theDisk(canvas);
    await within(group).findByText("Disk low, 21 GB free");
    await within(detail).findByText(/Older runners hold 180 GB/);
    const show = within(detail).getByRole("button", { name: "Show older runners" });
    await tabInto(() => show);
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    const older = within(detail).getByRole("tab", { name: /^Older runners/ });
    await waitFor(() => expect(older).toHaveAttribute("aria-selected", "true"));
    await untilFocused(() => older, "the older runners' tab");
    await userEvent.click(within(detail).getByRole("tab", { name: "Overview" }));
    await within(detail).findByText("21 GB of 387 GB, low");
  },
};

/** **The disk is almost full**, and what its own runner holds is the most: said in words as well as
 *  its mark. */
export const DiskAlmostFull: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      disk: () => ({
        pools: [
          diskOf({
            free: "3 GB of 387 GB, almost full",
            rows: [
              { label: "Build outputs", said: "298 GB", at: null },
              { label: "Branch folders", said: "32 GB", at: null },
              { label: "Repositories", said: "20 GB", at: null },
              { label: "Caches", said: "12 GB", at: null },
              { label: "Runner images", said: "4 GB", at: null },
            ],
            low: "Disk almost full, 3 GB free",
            almost_full: true,
          }),
        ],
        low: [
          {
            pools: ["builds"],
            said: "Disk is almost full on builds: 3 GB free. Build outputs hold 298 GB.",
            almost_full: true,
            older: false,
            pool: "builds",
            fall: 2,
            at: null,
          },
        ],
      }),
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { group, detail } = await theDisk(canvas);
    await within(group).findByText("Disk almost full, 3 GB free");
    await within(detail).findByText(/Build outputs hold 298 GB/);
    // The disk is in sight here, so nothing offers to show it.
    await expect(within(detail).queryByRole("button", { name: "Show disk" })).toBeNull();
  },
};

/** **A runner that can't be asked was never read**: only what the engine says has a size, and the
 *  rest says so. */
export const DiskNotRead: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      disk: () => ({
        pools: [
          diskOf({
            free: "not read",
            rows: [
              { label: "Older runners", said: "40 GB", at: null },
              { label: "Runner images", said: "4 GB", at: null },
              { label: "Build outputs", said: "not read", at: null },
              { label: "Branch folders", said: "not read", at: null },
              { label: "Caches", said: "not read", at: null },
            ],
            why: "this runner's version does not say what holds its disk.",
            at: null,
          }),
        ],
        low: [],
      }),
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail, disk } = await theDisk(canvas);
    await expect(await within(disk).findAllByText("not read")).toHaveLength(4);
    await within(detail).findByText("This runner's version does not say what holds its disk.");
  },
};

/** **A pool that lost its link keeps its last numbers**, and says when they were read. */
export const DiskReadBefore: Story = {
  parameters: {
    kept: {
      pools: [BUILDS],
      link: { state: "suspended" },
      disk: () => ({
        pools: [diskOf({ at: minutesAgo(40), why: "purlis has no link to this runner now." })],
        low: [],
      }),
    } satisfies Kept,
  },
  play: async ({ canvas }) => {
    const { detail, disk } = await theDisk(canvas);
    await within(disk).findByText("210 GB of 387 GB");
    await within(detail).findByText("Read 40 minutes ago; purlis has no link to this runner now.");
  },
};

/** **A pool whose runner was made on another engine** (#4166): it is not said to be removed, and
 *  nothing offers to make it again. */
export const RunnerOnAnotherEngine: Story = {
  parameters: { kept: { pools: [BUILDS], link: { state: "on_another_engine" } } satisfies Kept },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("On another Docker engine");
    await within(group).findByText(/Point Docker back at that engine/);
    await expect(within(group).queryByRole("button", { name: "Make the runner again" })).toBeNull();
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

/** A pool on another machine, `lab`, over SSH, marked as the person's own. */
const ON_LAB: PoolRow = {
  ...BUILDS,
  name: "remote",
  machine: "lab",
  owned: true,
  over: "ssh",
  pin: '{"engine":"ABCD","hostKey":"ssh-ed25519 AAAA"}',
};

/** **A pool reached at another machine than its runner is on** (#10265): Make the runner again
 *  makes one there. */
export const NoRunnerOnItsMachine: Story = {
  parameters: { kept: { pools: [ON_LAB], link: { state: "on_another_engine" } } satisfies Kept },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findByText(/has no runner on the Docker engine at lab/);
    await within(group).findByRole("button", { name: "Make the runner again" });
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

const LAB_SILENT =
  "lab didn't answer on port 22. Check that it's on and on this network, and connect your VPN if you use one.";

/**
 * **A pool whose machine didn't answer its Remove**: nothing was removed, and its row's Notice
 * says what stays on that machine if it is forgotten here, with Forget it here and Dismiss, and
 * Forget it here takes the keyboard's focus in sight.
 */
export const MachineDoesNotAnswer: Story = {
  parameters: {
    kept: {
      pools: [ON_LAB],
      link: { state: "down", why: LAB_SILENT },
      removal: { state: "unreachable", why: LAB_SILENT, host: "lab" },
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await openTab(await within(group).findByRole("region", { name: "remote" }), /^Settings/);
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool remote" }));
    const asked = await within(document.body).findByRole("alertdialog", {
      name: "Remove pool remote?",
    });
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));
    const forget = await within(group).findByRole("button", { name: "Forget it here" });
    await within(group).findByText(/lab still lists this machine as the runner.s peer/);
    forget.focus();
    await untilFocused(() => forget, "Forget it here takes the focus");
    expectFocusInSight();
    // Its version settles before the picture.
    await waitFor(() => expect(within(group).queryByText("Asking its runner…")).toBeNull());
  },
};

/**
 * **A pool over SSH, connected as a project that uses it opens** (#7866): its switch on, saying
 * what purlis does when a project opens; turned off by the keyboard, it says purlis connects only
 * when a chat needs it. Pictured off.
 */
export const ConnectsWhenAProjectOpens: Story = {
  parameters: {
    kept: {
      pools: [{ ...ON_LAB, warms_on_open: true }],
    } satisfies Kept,
  },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await openTab(await within(group).findByRole("region", { name: "remote" }), /^Settings/);
    const warm = await within(group).findByRole("switch", {
      name: "Connect to lab when a project opens",
    });
    await expect(warm).toBeChecked();
    warm.focus();
    await untilFocused(() => warm, "the switch takes the focus");
    expectFocusInSight();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(warm).not.toBeChecked());
    await expect(warm).toHaveAccessibleDescription(/only when a chat needs it/);
  },
};

/** **Add a pool, its Image filled**: Kind first, and the Image box showing the runner image
 *  this version's release names, the default when it is left empty. Pictured open; Esc closes
 *  it. */
export const AddAPool: Story = {
  parameters: { screenshot: "page" },
  play: async ({ userEvent }) => {
    startAddingAPool();
    const page = within(document.body);
    const dialog = await page.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() => expect(image).toHaveAttribute("placeholder", IMAGE));
    await expect(image).toHaveAccessibleDescription(/Empty is the default/);
    await expect(within(dialog).getByRole("radio", { name: /Docker/ })).toBeChecked();
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    await untilFocused(() => name, "Add a pool: the keyboard starts in Name");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(() => image, "Tab goes on to Image");
    expectFocusInSight();
    await pictureNow();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(page.queryByRole("dialog", { name: "Add a pool" })).toBeNull());
  },
};
