// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The Skill studio's Harness skills and Routing pages** (#3692, `prototype/studio-secondary-pages`
 * variant A): each a list with the item chosen beside it. Harness skills groups each program's
 * own skills, with whose each is and its switch beside the list, or why a plugin's is read-only;
 * Routing says the router with Change…, the budget, and each chat's start. Walked by the
 * keyboard, held to axe, and pictured in every pictured theme cell. The core is faked at its
 * command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { STORY_HISTORY as HISTORY, StudioInPanel } from "./skillStudioStory.testkit";
import {
  inWorkspace,
  ROUTER_GRADE_PLAN,
  routerGradeItem,
  routerGradingItem,
  type StudioPage,
  type StudioScope,
} from "./skillStudio";
import { skill, studio } from "./skillsListing.testkit";
import { forgetViewHistory, openViewAt } from "./ui/panel/viewHistory";
import { expectFocusInSight, tabInto } from "./stories.testkit";
import type {
  RouterGradePlan,
  RouterGradeScorecard,
  RouterGradeStep,
  ScoredTest,
  Studio,
  StudioRouter,
} from "./bindings";

/** The prototype's programs: Claude Code's own, a plugin's and a repo's; Codex none; opencode's
 *  one, off here. */
const HARNESSES: Studio["harnesses"] = [
  {
    harness: "claude",
    title: "Claude Code",
    repo_left_out: [],
    same_left_out: [],
    plugins_off: [],
    own: null,
    skills: [
      skill("my-notes", {
        level: "installed",
        label: "installed",
        grant: null,
        granted: null,
        description: "Keeps your running notes.",
        folder: "/home/dev/.claude/skills/my-notes",
        owner: { kind: "you" },
        switch: { kind: "alone" },
      }),
      skill("frontend-design:frontend-design", {
        level: "installed",
        label: "installed",
        grant: null,
        granted: null,
        description: "Builds distinctive front-end pages.",
        folder: "/cache/frontend-design/skills/frontend-design",
        owner: { kind: "plugin", name: "frontend-design" },
        switch: {
          kind: "not",
          why: "it comes with the plugin frontend-design, which Claude Code turns on or off itself, so its skills are shown read-only",
        },
      }),
      skill("lint-ts", {
        level: "repo",
        label: "repo",
        grant: null,
        granted: null,
        description: "Runs eslint the way CI does.",
        folder: "workspaces/smart-ide/svc/.claude/skills/lint-ts",
        owner: { kind: "repo", name: "svc" },
        switch: { kind: "alone" },
      }),
    ],
  },
  {
    harness: "codex",
    title: "Codex",
    repo_left_out: [],
    same_left_out: [],
    plugins_off: [],
    own: null,
    skills: [],
  },
  {
    harness: "opencode",
    title: "opencode",
    repo_left_out: [],
    same_left_out: [],
    plugins_off: [],
    own: null,
    skills: [
      skill("scratch", {
        level: "installed",
        label: "installed",
        grant: null,
        granted: null,
        on: false,
        left_out: "turned off for smart-ide's chats",
        description: "A scratch skill.",
        folder: "/home/dev/.config/opencode/skills/scratch",
        owner: { kind: "you" },
        switch: { kind: "alone" },
      }),
    ],
  },
];

/** An extension's router, with two chats' starts: one quick, one that fell back. */
const ROUTER: StudioRouter = {
  said: "Chats here are routed by the router relevance, asked at each chat's start.",
  problem: false,
  extension: "relevance",
  written: "relevance",
  budget: [
    {
      program: "Claude Code",
      key: "claude",
      skills: 100,
      chars: 15000,
      skills_said: "100, this workspace · project says 70 · Claude Code's default is 60",
      chars_said: "15,000, Claude Code's default",
      skills_here: 100,
      chars_here: null,
    },
    {
      program: "Codex",
      key: "codex",
      skills: 30,
      chars: 6000,
      skills_said: "30, Codex's default",
      chars_said: "6,000, Codex's default",
      skills_here: null,
      chars_here: null,
    },
    {
      program: "opencode",
      key: "opencode",
      skills: 30,
      chars: 6000,
      skills_said: "30, opencode's default",
      chars_said: "6,000, opencode's default",
      skills_here: null,
      chars_here: null,
    },
  ],
  past_limits: [],
  preview:
    "The rows' hidden marks are what the built-in router hides for a chat at the workspace's root, since the router relevance is asked only at each chat's start. A chat started in a clone counts that clone's repo skills too, and its own Skills view says what it hides.",
  grade:
    "Graded on the library at 3f9a2c1d7e40, 2026-10-27: 9 of 10 trigger tests pass with the router relevance, and 8 of 10 with the built-in router.",
  graded: "01JBGRADE0000000000000000",
  chats: [
    {
      session: 5,
      routing: {
        router: "relevance",
        ms: 41,
        fell_back: false,
        said: "Routed by the router relevance in 41 ms.",
      },
      hidden: ["figma-handoff", "gpu-profile", "lint-rs"],
    },
    {
      session: 2,
      routing: {
        router: "relevance",
        ms: 112,
        fell_back: true,
        said: "The router relevance did not answer within 100 ms, so this chat lists what the built-in router shows.",
      },
      hidden: [],
    },
  ],
};

/** One trigger test of a router's grade, three runs in each arm, each chat kept. */
function scored(query: string, routerTriggered: number, builtIn: number): ScoredTest {
  const runs = (arm: "router" | "built-in-router", triggered: number) => ({
    arm,
    runs: 3,
    triggered,
    pass: triggered >= 2,
    asked: 0,
    chats: [1, 2, 3].map((run) => ({ id: `${arm}-${query.length}-${run}`, run, kept: true })),
  });
  return {
    query,
    should_trigger: true,
    arms: [runs("router", routerTriggered), runs("built-in-router", builtIn)],
  };
}

/** The router's newest grade's scorecard (#3617): two skills, both arms. */
const SCORECARD: RouterGradeScorecard = {
  grade: "01JBGRADE0000000000000000",
  router: "relevance",
  graded: "2026-10-27 09:12 UTC",
  library: "the library at 3f9a2c1d7e40",
  ran_on: "Claude Code · claude-sonnet-4-5",
  ended: "Finished",
  outcome: "graded",
  arms: { router: 90, built_in: 80 },
  spent: {
    chats: 60,
    tokens: 240000,
    cost_usd: 1.84,
    limit_usd: 15,
    resumed: false,
    earlier_tokens: null,
    earlier_usd: null,
  },
  asked: 0,
  skills: [
    {
      skill: "figma-handoff",
      tests: [
        scored("turn this frame into a react component", 3, 3),
        scored("export the figma tokens", 2, 1),
      ],
    },
    { skill: "lint-rs", tests: [scored("why does clippy fail here", 3, 2)] },
  ],
};

/** **What grading the router relevance runs** (#4222): its plan, as the core answers it. */
const PLAN: RouterGradePlan = {
  router: "relevance",
  library: 3,
  skills: [
    { skill: "figma-handoff", tests: 2, left_out: [], refused: null },
    {
      skill: "lint-rs",
      tests: 1,
      left_out: [{ at: 1, why: "its query is empty" }],
      refused: null,
    },
  ],
  chats: 18,
  runs: 3,
  chat_minutes: 5,
  commit: "3f9a2c1d7e40b8a6c5d4e3f2a1b0c9d8e7f6a5b4",
  token_cap: 200000,
  cap_set_here: false,
  cost_cap_usd: 15,
  priced: { usd_per_million: 75, of_the_model: false, model: null },
  profile: "work",
  sandbox: "full sandbox",
  refused: null,
  models: ["opus", "sonnet"],
  model: null,
  estimate: {
    ts: "2026-10-27T09:12:00+00:00",
    profile: "work",
    harness: "Claude Code",
    model: "sonnet",
    same_profile: true,
    interrupted: false,
    tokens: 240000,
    cost_usd: 1.84,
    chats_then: 60,
  },
  estimate_same_library: true,
  pointer: null,
  running: null,
  consent: "c0ffee",
};

/** **A grade of the router running** (#4222), seven chats in. */
const STEP: RouterGradeStep = {
  plane: "p",
  router: "relevance",
  workspace: "smart-ide",
  persona: null,
  grade: "01GRADING",
  ran: 7,
  of: 18,
  tokens: 28000,
  cost_usd: 0.21,
  limit_usd: 15,
  cap: 200000,
  ended: null,
  said: null,
  recorded: false,
};

/** The studio tab as a view tab draws it, `width` by 520 px, opened at `page` on `scope`, at
 *  `item` on it where one is named. */
function Tab({
  width,
  narrow,
}: {
  width: number;
  narrow?: boolean;
  page: StudioPage;
  scope: StudioScope;
  answer: Studio;
  item?: string;
}) {
  return <StudioInPanel width={width} height={520} narrow={narrow} />;
}

const meta = {
  component: Tab,
  args: {
    width: 1000,
    page: "harness",
    scope: inWorkspace("smart-ide"),
    answer: studio([], {
      workspace: "smart-ide",
      workspaces: ["smart-ide"],
      harnesses: HARNESSES,
      router: ROUTER,
    }),
  },
  beforeEach: ({ args }) => {
    mockIPC((cmd) => {
      if (cmd === "skill_studio") return args.answer;
      if (cmd === "skill_routers") return [{ id: "relevance", name: "Relevance router" }];
      if (cmd === "skill_deletes_cut_short") return { settled: [], unsettled: [] };
      if (cmd === "router_grade_scorecard") return SCORECARD;
      if (cmd === "router_grade_plan") return PLAN;
      if (cmd === "router_grade_running") return STEP;
      if (cmd === "start_options") return { profiles: [{ name: "work" }, { name: "home" }] };
      return [];
    });
    openViewAt(HISTORY, {
      page: args.page,
      scope: args.scope,
      ...(args.item === undefined ? {} : { item: args.item }),
    });
    return () => {
      clearMocks();
      forgetViewHistory(HISTORY);
    };
  },
} satisfies Meta<typeof Tab>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Harness skills**: each program's own skills under its name, a plugin's read-only, a program
 * with none saying so. ↓ and Enter choose a skill, which opens beside the list with its switch,
 * which the keyboard reaches.
 */
export const HarnessSkills: Story = {
  play: async ({ canvas }) => {
    const grid = await canvas.findByRole("grid", { name: "Each program's own skills" });
    await expect(within(grid).getByText("Codex has no skills of its own here.")).toBeVisible();
    await tabInto(() => canvas.getByRole("grid", { name: "Each program's own skills" }));
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByRole("heading", { name: /^my-notes/ })).toBeInTheDocument(),
    );
    await tabInto(() => canvas.getByRole("switch", { name: "On for smart-ide's chats" }));
    expectFocusInSight();
  },
};

/**
 * **Harness skills, with project skills a program's chats start without**: one a repo's copy
 * takes the name of (SK-53), one the program has the same copy of (#5843), each under the
 * program with its mark and the reason its chat is told. Enter opens it beside the list.
 */
export const HarnessSkillsLeftOut: Story = {
  args: {
    answer: studio([], {
      workspace: "smart-ide",
      workspaces: ["smart-ide"],
      router: ROUTER,
      harnesses: HARNESSES.map((one) =>
        one.harness === "claude"
          ? {
              ...one,
              repo_left_out: [
                skill("lint-ts", {
                  on: false,
                  left_out: "repo svc has its own copy, which a chat started in svc gets instead",
                  folder: "skills/lint-ts",
                }),
              ],
              same_left_out: [
                skill("my-notes", {
                  on: false,
                  left_out: "the same as your own copy, which is listed in its place",
                  folder: "skills/my-notes",
                }),
              ],
            }
          : one,
      ),
    }),
  },
  play: async ({ canvas }) => {
    const grid = await canvas.findByRole("grid", { name: "Each program's own skills" });
    await expect(within(grid).getByText("Left out by a repo")).toBeVisible();
    await expect(within(grid).getByText("Same as its own copy")).toBeVisible();
    await userEvent.click(within(grid).getByText("Same as its own copy"));
    await waitFor(() =>
      expect(
        canvas.getByText("Left out: the same as your own copy, which is listed in its place"),
      ).toBeInTheDocument(),
    );
  },
};

/** **Harness skills, narrow**: page-and-back, a skill drawn alone with its way back. */
export const HarnessSkillsNarrow: Story = {
  args: { width: 460, narrow: true },
  play: async ({ canvas }) => {
    await canvas.findByRole("grid", { name: "Each program's own skills" });
    await tabInto(() => canvas.getByRole("grid", { name: "Each program's own skills" }));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    const back = await waitFor(() =>
      canvas.getByRole("button", { name: "Back to Harness skills" }),
    );
    await expect(back).toBeInTheDocument();
    await expect(canvas.getByText("Read-only", { selector: "header *" })).toBeInTheDocument();
  },
};

/**
 * **Routing**: the router with Change…, the budget and its grade, then each chat's start, the one
 * chosen beside the list with what it hid.
 */
export const Routing: Story = {
  args: { page: "routing" },
  play: async ({ canvas }) => {
    const grid = await canvas.findByRole("grid", { name: "Each chat's routing" });
    await expect(within(grid).getByText("Fell back to the built-in router")).toBeVisible();
    await tabInto(() => canvas.getByRole("grid", { name: "Each chat's routing" }));
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByText("figma-handoff, gpu-profile, lint-rs")).toBeInTheDocument(),
    );
    expectFocusInSight();
  },
};

/**
 * **A prompt's routing beside the start's** (#4297): a router quick at one chat's start and slow on
 * its last prompt, and one that fell back at its start and answered its last prompt. Enter opens
 * the last prompt's fact beside the list.
 */
export const RoutingWithAPromptThatFellBack: Story = {
  args: {
    page: "routing",
    answer: studio([], {
      workspace: "smart-ide",
      workspaces: ["smart-ide"],
      harnesses: HARNESSES,
      router: {
        ...ROUTER,
        chats: [
          {
            ...ROUTER.chats[0],
            routing: {
              ...ROUTER.chats[0].routing,
              last_prompt: {
                fell_back: true,
                said: "Its last prompt went on with no pointer: 'relevance' did not answer within 100 ms.",
              },
            },
          },
          {
            ...ROUTER.chats[1],
            routing: {
              ...ROUTER.chats[1].routing,
              last_prompt: { fell_back: false, said: "Its last prompt took 4 ms." },
            },
          },
        ],
      },
    }),
  },
  play: async ({ canvas }) => {
    const grid = await canvas.findByRole("grid", { name: "Each chat's routing" });
    await expect(within(grid).getByText("Last prompt fell back")).toBeVisible();
    await tabInto(() => canvas.getByRole("grid", { name: "Each chat's routing" }));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText("Last prompt")).toBeInTheDocument());
    expectFocusInSight();
  },
};

/**
 * **A router's grade's scorecard** (#3617): opened from the router's Scorecard, beside the list:
 * its end, its totals, then each skill's trigger tests in both arms with each chat.
 */
export const RouterScorecard: Story = {
  args: { page: "routing", item: routerGradeItem({ grade: SCORECARD.grade }) },
  play: async ({ canvas }) => {
    await expect(await canvas.findByTestId("router-grade-scorecard-about")).toHaveTextContent(
      "Graded 2026-10-27 09:12 UTC, on the library at 3f9a2c1d7e40",
    );
    await expect(canvas.getByRole("heading", { name: "lint-rs" })).toBeInTheDocument();
    await tabInto(() => canvas.getByTestId("router-grade-scorecard"));
    expectFocusInSight();
  },
};

/**
 * **A router's grade plan** (#4222): a review page beside the list, as a skill's is (S6): its
 * totals first, then what it runs, where and what it may spend, with Start fixed at its foot.
 */
export const RouterGradePlanPage: Story = {
  args: { page: "routing", item: ROUTER_GRADE_PLAN },
  play: async ({ canvas }) => {
    await expect(await canvas.findByTestId("router-grade-cost")).toHaveTextContent(
      "18 chats, one turn each",
    );
    await expect(
      canvas.getByRole("button", { name: "Start grading · 18 chats" }),
    ).toBeInTheDocument();
    await tabInto(() => canvas.getByTestId("router-grade-plan"));
    expectFocusInSight();
  },
};

/** **A router's grade running** (#4222): its chats done and what it spent, with Stop. */
export const RouterGrading: Story = {
  args: { page: "routing", item: routerGradingItem(STEP.grade) },
  play: async ({ canvas }) => {
    await expect(
      await canvas.findByRole("group", { name: "How far the grade of the router relevance is" }),
    ).toHaveTextContent("7 of 18");
    await expect(canvas.getByRole("button", { name: "Stop" })).toBeInTheDocument();
  },
};

/** **Routing where the built-in router routes every chat**: nothing asked, nothing listed. */
export const RoutingBuiltIn: Story = {
  args: {
    page: "routing",
    answer: studio([], {
      workspace: "smart-ide",
      workspaces: ["smart-ide"],
      router: {
        ...ROUTER,
        said: "Chats here are routed by the built-in router.",
        preview:
          "The rows' hidden marks are what the built-in router hides for a chat at the workspace's root. A chat started in a clone counts that clone's repo skills too, and its own Skills view says what it hides.",
        extension: null,
        written: null,
        grade: null,
        chats: [],
      },
    }),
  },
  play: async ({ canvas }) => {
    await expect(await canvas.findByTestId("skill-routing-no-chats")).toBeInTheDocument();
    await tabInto(() => canvas.getByRole("button", { name: "Change…" }));
    expectFocusInSight();
  },
};

/** **A router that reads prompts**: its switch, off by default, with the line that says it reads
 *  every prompt beside it (ADR 0102 as amended 2026-10-31). */
export const RouterThatReadsPrompts: Story = {
  args: { page: "routing" },
  beforeEach: () => {
    mockIPC((cmd) => {
      if (cmd === "skill_routers")
        return [
          { id: "relevance", name: "Relevance router", reads_prompts: true, prompts_on: false },
        ];
      if (cmd === "skill_studio")
        return studio([], {
          workspace: "smart-ide",
          workspaces: ["smart-ide"],
          harnesses: HARNESSES,
          router: ROUTER,
        });
      if (cmd === "skill_deletes_cut_short") return { settled: [], unsettled: [] };
      return [];
    });
  },
  play: async ({ canvas }) => {
    await expect(
      await canvas.findByRole("switch", { name: "Let it read prompts" }),
    ).not.toBeChecked();
    await expect(canvas.getByTestId("skill-routing-reads-every-prompt")).toBeInTheDocument();
    await tabInto(() => canvas.getByRole("switch", { name: "Let it read prompts" }));
    expectFocusInSight();
  },
};

/** **Change…**: the built-in router and each router extension installed here, what changes said
 *  before it does. */
export const ChangeRouter: Story = {
  args: { page: "routing" },
  play: async ({ canvas, canvasElement }) => {
    await userEvent.click(await canvas.findByRole("button", { name: "Change…" }));
    const body = within(canvasElement.ownerDocument.body);
    const dialog = await body.findByRole("dialog", { name: "Change the router" });
    await within(dialog).findByRole("radio", { name: "relevance" });
    await userEvent.click(within(dialog).getByRole("radio", { name: "Built-in" }));
    await expect(dialog).toHaveTextContent(
      "Chats in smart-ide started after this are routed by the built-in router.",
    );
  },
};

// [DEBUG-8468] Temporary: whether a walk that Tabs before WebKit has scrolled to the last focus
// ends the list pane elsewhere, and what wait after each Tab stops it. Removed before this lands.
const probe = (pace: "plain" | "fast" | "busy", frames: number): Story => ({
  args: { page: "routing", item: ROUTER_GRADE_PLAN },
  parameters: { screenshot: false },
  play: async ({ canvas }) => {
    await canvas.findByTestId("router-grade-cost");
    const pane = document.querySelector<HTMLElement>('[data-scope="view-frame"][data-part="list"]');
    if (pane === null) throw new Error("no list pane");
    const said: string[] = [];
    const at = () => `${Math.round(pane.scrollTop)}/${pane.scrollHeight - pane.clientHeight}`;
    const focused = () => said.push(`F ${(document.activeElement?.textContent ?? "").slice(0, 14)} ${at()}`);
    const scrolled = () => said.push(`S ${at()}`);
    document.addEventListener("focusin", focused);
    pane.addEventListener("scroll", scrolled);
    const user = userEvent.setup(pace === "fast" ? { delay: null } : {});
    const target = () => canvas.getByTestId("router-grade-plan");
    const from = performance.now();
    let tabs = 0;
    for (; tabs < 60 && !target().contains(document.activeElement); tabs++) {
      if (pace === "busy") for (const until = performance.now() + 60; performance.now() < until; );
      await user.tab();
      for (let frame = 0; frame < frames; frame++)
        await new Promise((drawn) => requestAnimationFrame(drawn));
    }
    const took = Math.round(performance.now() - from);
    await tabInto(target);
    const landed = at();
    await new Promise((later) => setTimeout(later, 400));
    document.removeEventListener("focusin", focused);
    pane.removeEventListener("scroll", scrolled);
    const cell = JSON.stringify((globalThis as Record<string, unknown>)["__PURLIS_STORY_CELL__"]);
    console.log(
      `[DEBUG-8468] pace=${pace} frames=${frames} landed=${landed} later=${at()} tabs=${tabs} ms=${took} cell=${cell} :: ${said.slice(-16).join(" | ")}`,
    );
  },
});
export const ProbePlain0A: Story = probe("plain", 0);
export const ProbePlain0B: Story = probe("plain", 0);
export const ProbePlain1A: Story = probe("plain", 1);
export const ProbePlain1B: Story = probe("plain", 1);
export const ProbePlain2A: Story = probe("plain", 2);
export const ProbePlain2B: Story = probe("plain", 2);
export const ProbeFast0A: Story = probe("fast", 0);
export const ProbeFast0B: Story = probe("fast", 0);
export const ProbeFast1A: Story = probe("fast", 1);
export const ProbeFast1B: Story = probe("fast", 1);
export const ProbeFast2A: Story = probe("fast", 2);
export const ProbeFast2B: Story = probe("fast", 2);
export const ProbeBusy0A: Story = probe("busy", 0);
export const ProbeBusy0B: Story = probe("busy", 0);
export const ProbeBusy1A: Story = probe("busy", 1);
export const ProbeBusy1B: Story = probe("busy", 1);
export const ProbeBusy2A: Story = probe("busy", 2);
export const ProbeBusy2B: Story = probe("busy", 2);
