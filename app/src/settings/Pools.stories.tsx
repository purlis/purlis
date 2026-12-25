// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › This machine › Pools, and Add a pool** (#2679; the person's ruling of 2026-10-30): the
 * group with no pool yet, saying what a pool is, with Add a pool…; the list with one pool's detail
 * (#10265), for one pool and for several; a pool in each state #10240 lists: a newer runner, its
 * runner being changed, changed and not changed, an older runner that holds work, a profile signed
 * out, a cluster pool; a pool whose runner was removed outside purlis (#4149); one whose older
 * runners are kept unchecked; one on another machine that didn't answer its Remove, offering Forget
 * it here; and the Add a pool dialog with its Image box showing the runner image it is offered.
 * Each is drawn, held to axe, walked by the keyboard, and pictured in every pictured theme cell
 * (`docs/component-stories.md`). The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { AddDockerPoolHost } from "../AddDockerPool";
import type {
  ClusterPoolRow,
  NativeHostRow,
  PoolChange,
  PoolLink,
  PoolProfileRow,
  PoolRemoval,
  PoolRow,
  PoolsShown,
  PoolVersion,
} from "../bindings";
import { askProfiles, dismissUnreachable, startAddingAPool, stopAddingAPool } from "../pools";
import {
  expectFocusInSight,
  pictureNow,
  tabInto,
  untilFocused,
  untilFocusInSight,
} from "../stories.testkit";
import { SettingGroup, SettingRow } from "./components";
import type { LiveSetting } from "./groups";
import { poolsGroup } from "./pools";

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
  of = {},
}: Kept) {
  let kept = pools;
  mockIPC(
    (cmd, args) => {
      if (cmd === "remove_docker_pool") return removal;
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
 *  `plane`, where a story names one, whose Pool setup a pool's row opens. */
function Pools({ plane }: { plane?: string }) {
  const group = poolsGroup(plane);
  return (
    <>
      <SettingGroup label={group.label} help={group.help}>
        {group.settings.map((one) => (
          <Row key={one.id} setting={one as LiveSetting} />
        ))}
      </SettingGroup>
      <AddDockerPoolHost />
    </>
  );
}

const meta = {
  component: Pools,
  // The pools the faked core keeps: a story's `parameters.kept`, none by default.
  beforeEach: async ({ parameters }) => {
    const kept = (parameters.kept as Kept | undefined) ?? {};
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
 * **A pool whose setup is unfinished** (#9925): no chat has started on it yet, so its row says so
 * and offers Finish setup, beside Add a pool…, which still starts a new pool.
 */
export const SetupUnfinished: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [{ ...BUILDS, unfinished: true }] } satisfies Kept },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    await within(group).findByText("Its setup isn't finished: no chat has started on builds yet.");
    const finish = await within(group).findByRole("button", {
      name: "Finish setup of pool builds",
    });
    await expect(within(group).queryByRole("button", { name: /Open setup/ })).toBeNull();
    await expect(within(group).getByRole("button", { name: "Add a pool…" })).toBeVisible();
    finish.focus();
    await untilFocused(() => finish, "the pool's Finish setup");
    expectFocusInSight();
  },
};

/** **A pool whose setup is finished** (#9925): a chat has started on it, so its row offers Open
 *  setup, and says nothing of its setup. */
export const SetupFinished: Story = {
  args: { plane: "p" },
  parameters: { kept: { pools: [BUILDS] } satisfies Kept },
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Pools" });
    const open = await within(group).findByRole("button", { name: "Open setup of pool builds" });
    await expect(within(group).queryByText(/setup isn't finished/)).toBeNull();
    open.focus();
    await untilFocused(() => open, "the pool's Open setup");
    expectFocusInSight();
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
    await pictureNow();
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
