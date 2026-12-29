// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A skill's page inside the Skill studio** (#3682, spec #3679, the amendment's S3): its header
 * and "…" menu, the banner that says why it isn't plainly on with its one fix, and its tabs
 * (Overview, Text, Files, History, Grades, Runs), each with its count. Drawn at the window seam, the core
 * faked at its command boundary.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { chooseMore, forgetStudio, PLANE, renderStudioAt } from "./SkillStudioTab.testkit";
import { SkillStudioTab } from "./SkillStudioTab";
import {
  AT_THE_ROOT,
  ChatToUseHere,
  asPersona,
  inWorkspace,
  skillRowId,
  skillRowNamed,
  type StudioPlace,
  type StudioScope,
} from "./skillStudio";
import { skill, studio } from "./skillsListing.testkit";
import { UseSkillOpener } from "./UseSkill";
import { SKILL_CHAT, type SkillChatAsk } from "./skillDraftAsks";
import { bannerOf, skillFileOf, whoGetsIt } from "./SkillPage";
import { diffLineKind, lifecycleSaid, revertSaid } from "./SkillDetails";
import { groupSaid } from "./SkillPanels";
import { PLANE_ROOT } from "./pieceViews";
import type { Offer } from "./actions";
import type { SkillStats, StudioSkill } from "./bindings";
import { NO_SKILL_POLICY } from "./skillPolicy.testkit";

afterEach(() => {
  cleanup();
  clearMocks();
  forgetStudio();
});

const NEW = "a".repeat(40);
const OLD = "b".repeat(40);
const RUN = "01JB0000000000000000000001";

const NO_TOTALS: SkillStats = { by_harness: [], by_persona: [], by_workspace: [] };

function totals(runs: number) {
  return {
    group: { kind: "none" },
    runs,
    ended: runs,
    tool_calls: runs * 2,
    tool_errors: 0,
    refusals: 0,
    asks: 0,
    tokens: null,
    ms: 100,
    misses: 0,
  };
}

function version(commit: string, subject: string, runs: number) {
  return {
    commit,
    at: "2026-10-20T10:00:00+00:00",
    author: "Ana",
    subject,
    runs: totals(runs),
    grade: null,
    before: null,
  };
}

/** What the core keeps about deploy: one copy at the project's skills, with two versions. */
function details(lifecycle: unknown = { state: "active" }, unused: number | null = null) {
  return {
    copies: [
      {
        level: { at: "project", local: false },
        label: "project",
        lifecycle,
        unread: false,
        owners: ["alice"],
        unused_days: unused,
        versions: [version(NEW, "skill edit deploy", 2), version(OLD, "skill new deploy", 0)],
        uncommitted: totals(0),
      },
    ],
    uses: [
      { said: "skills:ship", name: "ship", project: true, broken: false },
      { said: "skills:gone", name: "gone", project: true, broken: true },
    ],
    used_by: ["release"],
    hinted_by: [] as string[],
    uses_cut: false,
    pinned_by: [] as unknown[],
    pins_refused: [] as unknown[],
  };
}

/** purlis's Runs panel, as the core answers it: the table of runs. */
function runsPanel(rows: { key: string; cells: string[] }[], offer: string | null = null) {
  return {
    key: { kind: "runs" },
    title: "Runs",
    by: null,
    refused: null,
    blocks: [
      {
        kind: "table",
        caption: "Runs of deploy",
        columns: ["Started", "Started by", "Ended", "Tool calls"],
        rows,
        empty: {
          headline: "No runs of deploy yet",
          body: "A run starts when a chat uses it.",
          offer,
        },
      },
    ],
  };
}

const DEPLOY = skill("deploy", { description: "Deploys the site." });

/** A core answering the studio with `skills`, `more` by command, and recording each ask. */
function core(
  skills: StudioSkill[] = [DEPLOY],
  more: Record<string, (args: Record<string, unknown>) => unknown> = {},
  over: Partial<ReturnType<typeof studio>> = {},
) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: given });
    if (cmd in more) return more[cmd](given);
    switch (cmd) {
      case "skill_policy":
        return NO_SKILL_POLICY;
      case "skill_studio":
        return studio(skills, {
          workspace: (given.workspace as string | null) ?? null,
          persona: (given.persona as string | null) ?? null,
          ...over,
        });
      case "skill_details":
        return details();
      case "skill_stats":
        return NO_TOTALS;
      case "skill_panels":
        return [runsPanel([])];
      case "skill_text":
        return "---\nname: deploy\ndescription: Deploys the site.\n---\n\nShip it.\n";
      case "skill_grade_plan":
        return { running: null };
      case "start_options":
        return { profiles: [] };
      case "skill_updates":
        return { offers: [], unconfirmed: [], unasked: [] };
      case "skill_lifecycle":
      case "skill_turn":
      case "skill_pin":
      case "skill_revert":
      case "skill_level_accept":
      case "skill_owners":
      case "skill_hint_write":
        return { notes: [] };
      default:
        return [];
    }
  });
  return asked;
}

/** The studio at `skill`'s page on `scope`'s chats, on `tab`. */
function at(
  one: StudioSkill,
  scope: StudioScope = AT_THE_ROOT,
  more: Partial<StudioPlace> = {},
): StudioPlace {
  return { page: "library", scope, skill: skillRowId(one), ...more };
}

/** The skill's page, once drawn. */
const page = () => screen.findByTestId("skill-studio-skill");

/** The tab of the page called `name`. */
const tab = (name: string | RegExp) => screen.getByRole("tab", { name });

describe("a skill's page", () => {
  it("opens beside the Library's list, with its name, level, actions and tabs", async () => {
    core();
    renderStudioAt(at(DEPLOY));

    const shown = await page();
    expect(within(shown).getByRole("heading", { name: /deploy/ })).toBeInTheDocument();
    expect(within(shown).getByText("project")).toBeInTheDocument();
    expect(within(shown).getByText("Deploys the site.")).toBeInTheDocument();
    for (const name of ["Use in this chat", "Edit deploy", "Grade deploy", "More for deploy"])
      expect(within(shown).getByRole("button", { name })).toBeInTheDocument();
    expect(
      within(screen.getByRole("tablist", { name: "deploy's sections" }))
        .getAllByRole("tab")
        .map((one) => one.querySelector('[data-part="label"]')?.textContent),
    ).toEqual(["Overview", "Text", "Files", "History", "Grades", "Runs"]);
    expect(tab(/Overview/)).toHaveAttribute("aria-selected", "true");
    // The Library's list is still beside it, with the skill chosen.
    expect(screen.getByTestId("skill-deploy")).toHaveAttribute("aria-selected", "true");
  });

  it("opens alone with a way back where the tab is narrow", async () => {
    core();
    renderStudioAt(at(DEPLOY), { narrow: true });

    await page();
    expect(screen.getByRole("button", { name: "Back to Library" })).toBeInTheDocument();
    expect(screen.getByLabelText("Skill studio pages")).toBeInTheDocument();
  });

  it("counts History's versions and Runs' runs on their tabs", async () => {
    core([DEPLOY], {
      skill_stats: () => ({
        by_harness: [{ ...totals(3), group: { kind: "named", name: "Claude Code" } }],
        by_persona: [totals(3)],
        by_workspace: [totals(3)],
      }),
    });
    renderStudioAt(at(DEPLOY));

    await page();
    await waitFor(() => expect(tab(/History/)).toHaveTextContent("2"));
    expect(tab(/History/)).toHaveAccessibleDescription("2 versions");
    await waitFor(() => expect(tab(/Runs/)).toHaveAccessibleDescription("3 runs"));
  });

  it("goes to a tab as a place of its own, which the path names", async () => {
    core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    await user.click(tab(/Text/));
    expect(await screen.findByTestId("skill-text")).toHaveTextContent("Ship it.");
    const path = within(screen.getByRole("list", { name: "Path" }))
      .getAllByRole("listitem")
      .map((one) => (one.textContent ?? "").replace("›", "").trim());
    expect(path).toEqual(["Library", "deploy", "Text"]);
  });

  it("opens on the tab and the run a run's chip names", async () => {
    core([DEPLOY], {
      skill_panels: () => [
        runsPanel([
          { key: RUN, cells: ["2026-10-20 10:00 UTC", "The chat read it", "Ended", "7"] },
        ]),
      ],
    });
    renderStudioAt({
      page: "library",
      scope: AT_THE_ROOT,
      skill: skillRowNamed("deploy"),
      tab: "runs",
      run: RUN,
    });

    const row = await screen.findByTestId(`table-row-${RUN}`);
    expect(row.getAttribute("aria-current")).toBe("true");
    expect(screen.getByTestId("skill-runs").textContent).not.toMatch(/pass|fail/i);
  });

  it("offers a new chat on Runs where there are none, as the catalogue's own row", async () => {
    core([DEPLOY], { skill_panels: () => [runsPanel([], "chat.new")] });
    const pressed: string[] = [];
    const newTab = { id: "chat.new", title: "New tab", available: true } as unknown as Offer;
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "runs" }), {
      offerFor: (id) => (id === "chat.new" ? newTab : undefined),
      onPress: (offer) => pressed.push(offer.id),
    });

    const empty = await screen.findByTestId("table-empty");
    within(empty).getByRole("button", { name: "New tab" }).click();
    expect(pressed).toEqual(["chat.new"]);
  });

  it("adds up its runs on Runs by what they ran on, with their signals", async () => {
    core([DEPLOY], {
      skill_stats: () => ({
        by_harness: [{ ...totals(2), group: { kind: "named", name: "Claude Code" } }],
        by_persona: [{ ...totals(2), group: { kind: "named", name: "ops" } }],
        by_workspace: [totals(2)],
      }),
    });
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "runs" }));

    // The table fills its rows after its first draw: each read waits for them.
    const harness = await screen.findByTestId("skill-totals-by_harness");
    await waitFor(() => {
      expect(harness).toHaveTextContent("Claude Code");
      expect(harness).toHaveTextContent("2 runs");
    });
    await waitFor(() =>
      expect(screen.getByTestId("skill-totals-by_workspace")).toHaveTextContent("Project root"),
    );
  });

  it("adds up a built-in's misses beside its runs by what they ran on, a harness with misses alone too", async () => {
    const secrets = skill("purlis-secrets", {
      level: "built-in",
      label: "built-in",
      grant: null,
      granted: null,
      folder: "/app/plugin/skills/purlis-secrets",
    });
    core([secrets], {
      skill_stats: () => ({
        by_harness: [
          { ...totals(4), group: { kind: "named", name: "Claude Code" }, misses: 1 },
          { ...totals(0), group: { kind: "named", name: "Codex" }, misses: 2 },
        ],
        by_persona: [totals(4)],
        by_workspace: [totals(4)],
      }),
    });
    renderStudioAt(at(secrets, AT_THE_ROOT, { tab: "runs" }));

    const harness = await screen.findByTestId("skill-totals-by_harness");
    await waitFor(() => expect(within(harness).getAllByRole("row")).toHaveLength(3));
    expect(within(harness).getByRole("columnheader", { name: "Misses" })).toBeInTheDocument();
    const [, claude, codex] = within(harness).getAllByRole("row");
    expect(claude).toHaveTextContent(/Claude Code.*4 runs.*1 miss(?!es)/);
    expect(codex).toHaveTextContent(/Codex.*0 runs.*2 misses/);
    expect(
      within(screen.getByTestId("skill-totals-by_persona")).queryByRole("columnheader", {
        name: "Misses",
      }),
    ).toBeNull();
  });

  it("shows no misses column for a skill of the project's own, which is never missed", async () => {
    core([DEPLOY], {
      skill_stats: () => ({
        by_harness: [{ ...totals(2), group: { kind: "named", name: "Claude Code" } }],
        by_persona: [totals(2)],
        by_workspace: [totals(2)],
      }),
    });
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "runs" }));

    const harness = await screen.findByTestId("skill-totals-by_harness");
    await waitFor(() => expect(harness).toHaveTextContent("2 runs"));
    expect(within(harness).queryByRole("columnheader", { name: "Misses" })).toBeNull();
  });

  it("opens Grade as the plan page, and a grade's scorecard from Grades, in the studio's tab", async () => {
    const row = {
      grade: "01GRADE",
      graded: "2026-10-28 10:00 UTC",
      version: "0123456789ab",
      ran_on: "Claude Code · sonnet",
      ended: "Finished",
      outcome: "graded",
      arms: { with: 86, without: 68, previous: null },
      outcome_arms: null,
      spent: { chats: 12, tokens: 90000, cost_usd: 1.92, limit_usd: 3 },
      after_edit: false,
    };
    core([DEPLOY], {
      skill_grade_plan: () => ({
        tests: [{ query: "ship it", should_trigger: true, hides: false }],
        chats: 6,
        runs: 3,
        after_edit_chats: 9,
        tests_refused: null,
        left_out: [],
        evals: [],
        outcome_evals: 0,
        judge_chats: 0,
        outcomes_left_out: [],
        outcomes_refused: null,
        estimate: null,
        record_said: null,
        running: null,
        token_cap: 200000,
        cap_set_here: false,
        cost_cap_usd: 3,
        priced: { usd_per_million: 15, of_the_model: true, model: "sonnet" },
        chat_minutes: 5,
        profile: "work",
        models: [],
        model: null,
        sandbox: null,
        refused: null,
        consent: "c0ffee",
        previous: null,
        previous_refused: null,
        graders: [],
        grader: null,
        grader_refused: null,
      }),
      skill_grades: () => ({
        grades: [row],
        said: null,
        tests: 1,
        evals: 0,
        tests_refused: null,
        running: null,
      }),
      skill_grade_scorecard: () => ({
        ...row,
        skill: "deploy",
        delta: 18,
        against: null,
        delta_without: null,
        asked: 0,
        tests: [],
        evals: [],
      }),
    });
    const onOpenView = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY), { onOpenView });

    await page();
    await user.click(screen.getByRole("button", { name: "Grade deploy" }));
    expect(await screen.findByTestId("skill-grade-plan")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Path" })).toHaveTextContent("New grade");
    await user.click(screen.getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(tab(/Grades/)).toHaveAttribute("aria-selected", "true"));
    await user.click(
      await screen.findByRole("button", {
        name: "Scorecard of the grade of 2026-10-28 10:00 UTC",
      }),
    );
    expect(await screen.findByTestId("grade-scorecard")).toBeInTheDocument();
    expect(screen.getByRole("list", { name: "Path" })).toHaveTextContent("Scorecard");
    // Nothing opens a tab of its own: the scorecard tab is retired (S6).
    expect(onOpenView).not.toHaveBeenCalled();
  });

  it("offers a skill with no trigger tests to write them, and opens their file once started", async () => {
    const asked = core([DEPLOY], {
      skill_grades: () => ({
        grades: [],
        said: null,
        tests: 0,
        evals: 0,
        tests_refused: null,
        running: null,
      }),
      skill_trigger_tests_start: () => ({ notes: [] }),
    });
    const onOpenView = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "grades" }), { onOpenView });

    const none = await screen.findByTestId("skill-checks-none");
    await user.click(within(none).getByRole("button", { name: "Write them yourself" }));
    await waitFor(() =>
      expect(onOpenView).toHaveBeenCalledWith(
        { from: null, view: "plane-file", key: "skills/deploy/evals/triggers.json" },
        "triggers.json · Plane root",
      ),
    );
    expect(asked.find((one) => one.cmd === "skill_trigger_tests_start")?.args).toMatchObject({
      name: "deploy",
      level: { at: "project", local: false },
    });
  });

  it("says why trigger tests were not started, and opens nothing", async () => {
    core([DEPLOY], {
      skill_grades: () => ({
        grades: [],
        said: null,
        tests: 0,
        evals: 0,
        tests_refused: null,
        running: null,
      }),
      skill_trigger_tests_start: () => {
        throw "This project is read-only here, so nothing was written.";
      },
    });
    const onOpenView = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "grades" }), { onOpenView });

    const none = await screen.findByTestId("skill-checks-none");
    await user.click(within(none).getByRole("button", { name: "Write them yourself" }));
    await screen.findByText("This project is read-only here, so nothing was written.");
    expect(onOpenView).not.toHaveBeenCalled();
  });

  it("draws an extension's panel on Overview, under its title and the extension's name", async () => {
    core([DEPLOY], {
      skill_panels: () => [
        runsPanel([]),
        {
          key: { kind: "extension", extension: "house", panel: "checks" },
          title: "Checks",
          by: "House rules",
          refused: null,
          blocks: [{ kind: "note", text: "Two checks passed review.", tone: "plain" }],
        },
      ],
    });
    renderStudioAt(at(DEPLOY));

    const checks = await screen.findByTestId("skill-panel-house/checks");
    expect(within(checks).getByRole("heading")).toHaveTextContent("Checks · House rules");
    expect(checks).toHaveTextContent("Two checks passed review.");
  });
});

describe("a skill's Overview", () => {
  it("says who gets it, where it lives, who looks after it, its grade, runs and uses", async () => {
    core();
    renderStudioAt(at(DEPLOY));

    await page();
    const facts = screen.getByLabelText("About deploy");
    expect(within(facts).getByTestId("skill-in-a-chat")).toHaveTextContent(
      "On: a chat at the project's root gets it.",
    );
    expect(facts).toHaveTextContent("skills/deploy · project");
    expect(await within(facts).findByTestId("skill-owners")).toHaveTextContent("alice");
    expect(facts).toHaveTextContent("Not graded");
    const uses = await screen.findByTestId("skill-uses");
    expect(uses).toHaveTextContent("Uses ship");
    expect(uses.querySelector("[data-broken]")).toHaveTextContent("gone");
    expect(uses).toHaveTextContent("Used by release");
  });

  it("marks a skill named bare as a hint, says why, and writes it as a reference (#5874)", async () => {
    const hinted = {
      ...details(),
      uses: [
        ...details().uses,
        {
          said: '"grilling"',
          name: "grilling",
          project: true,
          broken: false,
          hint: true,
          line: 14,
        },
      ],
      hinted_by: ["report-intake"],
    };
    const asked = core([DEPLOY], { skill_details: () => hinted });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    const uses = await screen.findByRole("list", { name: "Skills deploy names" });
    const row = within(uses).getByText("grilling").closest("li");
    expect(row).not.toBeNull();
    const hint = within(row as HTMLElement);
    expect(hint.getByText("Hint")).toBeInTheDocument();
    expect(row).toHaveTextContent(
      "Named bare on line 14, so a chat may or may not load it. Write skills:grilling to make it a reference.",
    );
    // A reference carries no mark.
    const ship = within(uses).getByText("ship").closest("li");
    expect(within(ship as HTMLElement).queryByText("Hint")).toBeNull();
    const by = screen.getByRole("list", { name: "Skills that name deploy" });
    expect(by).toHaveTextContent("Used by report-intake");
    expect(by).toHaveTextContent("It names deploy bare. Its own tab offers the fix.");

    await user.click(hint.getByRole("button", { name: "Write skills:grilling" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_hint_write")?.args).toMatchObject({
        level: { at: "project", local: false },
        name: "deploy",
        hint: "grilling",
      }),
    );
  });

  it("changes who looks after it in a dialog", async () => {
    const asked = core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    await user.click(await screen.findByRole("button", { name: "Change owners…" }));
    const dialog = await screen.findByRole("dialog", { name: "Who looks after deploy" });
    const box = within(dialog).getByLabelText("Owners");
    await user.clear(box);
    await user.type(box, "alice, bob");
    await user.click(within(dialog).getByRole("button", { name: "Save owners" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_owners")?.args).toMatchObject({
        name: "deploy",
        owners: ["alice", "bob"],
      }),
    );
  });

  it("suggests deprecating a skill no chat ran for 60 days", async () => {
    core([DEPLOY], { skill_details: () => details({ state: "active" }, 61) });
    renderStudioAt(at(DEPLOY));

    expect(await screen.findByTestId("skill-unused")).toHaveTextContent("61 days");
  });
});

describe("a skill's banner", () => {
  it("says a skill is off in the workspace, and turns it on", async () => {
    const off = skill("lint", {
      on: false,
      turned_off: true,
      left_out: "turned off in this workspace",
    });
    const asked = core([off]);
    const user = userEvent.setup();
    renderStudioAt(at(off, inWorkspace("ops")));

    expect(await screen.findByTestId("skill-banner-off")).toHaveTextContent(
      "It is off in ops, so a chat in ops doesn't get it.",
    );
    // The banner's fix, and the same switch on Overview.
    expect(screen.getAllByRole("button", { name: "Turn on in ops" })).toHaveLength(2);
    await user.click(screen.getAllByRole("button", { name: "Turn on in ops" })[0]);
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_turn")?.args).toMatchObject({
        workspace: "ops",
        name: "lint",
        on: true,
      }),
    );
  });

  it("says why a skill is left out, with the grant that would reach it", async () => {
    const out = skill("ship", {
      on: false,
      left_out: "its grant does not reach ops",
      not_granted: "Grant it to ops to turn it on here.",
    });
    core([out]);
    renderStudioAt(at(out, inWorkspace("ops")));

    expect(await screen.findByTestId("skill-banner-left-out")).toHaveTextContent(
      "Left out: its grant does not reach ops.",
    );
    expect(screen.getByTestId("not-granted-ship")).toHaveTextContent("Grant it to ops");
    // A skill left out is not offered to a chat.
    expect(screen.getByRole("button", { name: "Use in this chat" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  });

  it("accepts the folder a chat made, where that is why it is left out", async () => {
    const out = skill("scratch", {
      on: false,
      left_out: "a chat made its folder",
      accept: "skills/scratch",
    });
    const asked = core([out]);
    const user = userEvent.setup();
    renderStudioAt(at(out));

    await screen.findByTestId("skill-banner-left-out");
    await user.click(screen.getAllByRole("button", { name: "Accept its folder" })[0]);
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_level_accept")?.args).toMatchObject({
        folder: "skills/scratch",
      }),
    );
  });

  it("says a change waits for review, and goes to it", async () => {
    core([DEPLOY], {
      skill_drafts: () => [
        {
          id: "d1",
          name: "deploy",
          level: { at: "project", local: false },
          chat: 3,
          new: false,
          stale: false,
          files: [],
        },
      ],
    });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    expect(await screen.findByTestId("skill-banner-review")).toHaveTextContent(
      "A chat changed deploy.",
    );
    await user.click(screen.getByRole("button", { name: "Review the change" }));
    await waitFor(() =>
      expect(
        within(screen.getByRole("navigation", { name: "Skill studio pages" }))
          .getByRole("button", { name: /Drafts/ })
          .getAttribute("aria-current"),
      ).toBe("page"),
    );
  });

  it("names the waiting change on History too", async () => {
    core([DEPLOY], {
      skill_drafts: () => [
        {
          id: "d1",
          name: "deploy",
          level: { at: "project", local: false },
          chat: 3,
          new: false,
          stale: false,
          files: [],
        },
      ],
    });
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "history" }));

    expect(await screen.findByTestId("skill-history-review")).toHaveTextContent(
      "Chat 3 changed deploy, and the change is not accepted yet.",
    );
  });

  it("shows the checks a chat wrote on the Grades tab, as the skill's one draft", async () => {
    core([DEPLOY], {
      skill_grades: () => ({
        grades: [],
        said: null,
        tests: 0,
        evals: 0,
        tests_refused: null,
        running: null,
      }),
      skill_drafts: () => [
        {
          id: "d1",
          name: "deploy",
          level: { at: "project", local: false },
          chat: 3,
          chat_open: false,
          new: false,
          stale: false,
          files: [
            {
              path: "evals/triggers.json",
              before: null,
              after: '[{"query": "deploy the api", "should_trigger": true}]',
              hunks: [],
              stale: false,
            },
          ],
        },
      ],
    });
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "grades" }));

    const draft = await screen.findByTestId("skill-checks-draft");
    expect(draft).toHaveTextContent("Chat 3 wrote checks for deploy");
    expect(draft).toHaveTextContent("Does it get picked? · 1 prompt");
    expect(screen.queryByTestId("skill-checks-none")).toBeNull();
  });

  it("says an installed skill's source has a newer version, and goes to Sources", async () => {
    const installed = skill("brainstorming", { folder: "" });
    core([installed], {
      skill_updates: () => ({
        offers: [
          {
            name: "brainstorming",
            level: { at: "project", local: false },
            label: "project",
            source: {
              kind: "git",
              remote: { url: "https://example.org/s.git", branch: null, label: "Superpowers" },
              label: "Superpowers",
            },
            pinned: { id: "1".repeat(40), short: "1111111" },
            newer: { id: "3".repeat(40), short: "3f2a1c9" },
            edited: false,
          },
        ],
        unconfirmed: [],
        unasked: [],
      }),
    });
    const user = userEvent.setup();
    renderStudioAt(at(installed));

    expect(await screen.findByTestId("skill-banner-update")).toHaveTextContent("3f2a1c9");
    await user.click(screen.getByRole("button", { name: "Review the update" }));
    await screen.findByRole("heading", { name: "Sources" });
  });

  it("says the router hid a skill, and pins it for the workspace", async () => {
    const hidden = skill("figma", {
      hidden: [
        {
          harness: "codex",
          title: "Codex",
          hidden: {
            router: "built-in",
            why: "over-budget",
            said: "over this chat's skill budget",
          },
        },
      ],
    });
    const asked = core([hidden]);
    const user = userEvent.setup();
    renderStudioAt(at(hidden, inWorkspace("ops")));

    expect(await screen.findByTestId("skill-banner-hidden")).toHaveTextContent(
      "Hidden by the router on Codex: over this chat's skill budget.",
    );
    await user.click(screen.getByRole("button", { name: "Pin it to ops" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_pin")?.args).toMatchObject({
        by: { at: "workspace", name: "ops" },
        name: "figma",
        on: true,
      }),
    );
  });

  it("says an archived skill never loads, and unarchives it", async () => {
    const asked = core([DEPLOY], { skill_details: () => details({ state: "archived" }) });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    expect(await screen.findByTestId("skill-banner-archived")).toHaveTextContent("never loads");
    await user.click(screen.getByRole("button", { name: "Unarchive" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_lifecycle")?.args).toMatchObject({
        lifecycle: { state: "active" },
      }),
    );
  });

  it("is not drawn for a skill a chat simply gets", async () => {
    core();
    renderStudioAt(at(DEPLOY));

    await page();
    await screen.findByTestId("skill-owners");
    expect(document.querySelector('[data-cause^="skill-banner:"]')).toBeNull();
  });
});

describe('a skill\'s "…" menu', () => {
  it("deprecates a skill for a replacement, in a dialog", async () => {
    const asked = core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    await chooseMore("deploy", /^Deprecate/, user);
    const dialog = await screen.findByRole("dialog", { name: "Deprecate deploy?" });
    await user.type(within(dialog).getByLabelText("Use instead (optional)"), "ship");
    await user.click(within(dialog).getByRole("button", { name: "Deprecate" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_lifecycle")?.args).toMatchObject({
        name: "deploy",
        lifecycle: { state: "deprecated", replacement: "ship" },
      }),
    );
  });

  it("archives a skill once the dialog says what that means", async () => {
    const asked = core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    await chooseMore("deploy", /^Archive/, user);
    const dialog = await screen.findByRole("dialog", { name: "Archive deploy?" });
    expect(dialog).toHaveTextContent("no chat loads it until you unarchive it");
    expect(asked.some((one) => one.cmd === "skill_lifecycle")).toBe(false);
    await user.click(within(dialog).getByRole("button", { name: "Archive" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_lifecycle")?.args).toMatchObject({
        lifecycle: { state: "archived" },
      }),
    );
  });

  it("undoes a deprecation from the menu, whatever the banner says first", async () => {
    const off = skill("deploy", { on: false, turned_off: true, left_out: "turned off in ops" });
    const asked = core([off], {
      skill_details: () => details({ state: "deprecated", replacement: null }),
    });
    const user = userEvent.setup();
    renderStudioAt(at(off, inWorkspace("ops")));

    // Off outranks deprecated on the banner, so the menu holds the way back.
    await screen.findByTestId("skill-banner-off");
    await chooseMore("deploy", "Undo deprecation", user);
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_lifecycle")?.args).toMatchObject({
        lifecycle: { state: "active" },
      }),
    );
  });

  it("asks for a chat to improve the skill from its runs, and writes nothing itself", async () => {
    const asked = core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));
    await page();
    const asks: SkillChatAsk[] = [];
    const heard = (event: Event) => asks.push((event as CustomEvent<SkillChatAsk>).detail);
    window.addEventListener(SKILL_CHAT, heard);
    await chooseMore("deploy", /^Improve from runs/, user);
    window.removeEventListener(SKILL_CHAT, heard);
    expect(asks).toMatchObject([{ kind: "improve", name: "deploy" }]);
    // The press only asks the window for a chat: no command that changes a skill is called.
    expect(asked.some((one) => one.cmd === "skill_draft_accept" || one.cmd === "skill_edit")).toBe(
      false,
    );
  });

  it("holds Improve from runs where the skill's files can't be reached, and says why", async () => {
    const OUTSIDE = skill("deploy", { folder: "/elsewhere/deploy" });
    core([OUTSIDE]);
    const user = userEvent.setup();
    renderStudioAt(at(OUTSIDE));
    await page();
    await user.click(screen.getByRole("button", { name: "More for deploy" }));
    const menu = await screen.findByRole("menu", { name: "More for deploy" });
    const row = within(menu).getByRole("menuitem", { name: /^Improve from runs/ });
    expect(row).toHaveAttribute("aria-disabled", "true");
  });

  it("opens the skill's file in a tab of its own", async () => {
    core();
    const onOpenView = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY), { onOpenView });

    await page();
    await chooseMore("deploy", "Open the file", user);
    expect(onOpenView).toHaveBeenCalledWith(
      { from: null, view: "plane-file", key: "skills/deploy/SKILL.md" },
      "SKILL.md · Plane root",
    );
  });
});

/** deploy's folder as the core walks it: its text, a reference and an eval file. */
const DEPLOY_FOLDER = {
  entries: [
    { path: "evals", kind: "folder", refused: null },
    { path: "evals/triggers.json", kind: "file", refused: null },
    { path: "references", kind: "folder", refused: null },
    { path: "references/steps.md", kind: "file", refused: null },
    { path: "SKILL.md", kind: "file", refused: null },
  ],
  more: 0,
};

describe("a skill's Files", () => {
  /** The core answering deploy's folder, each file's text its path. */
  const folder = () => ({
    skill_files: () => DEPLOY_FOLDER,
    skill_file: (args: Record<string, unknown>) => ({
      kind: "text",
      text: `The text of ${args.path as string}.`,
    }),
  });
  const tree = () => screen.findByRole("treegrid", { name: "Files of deploy" });
  const row = async (name: string) => within(await tree()).findByRole("row", { name });

  it("lists every file in the skill's folder, nested, and shows the one picked", async () => {
    const asked = core([DEPLOY], folder());
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, inWorkspace("ops")), { onOpenView: vi.fn() });

    await page();
    await user.click(tab(/Files/));
    expect(
      within(await tree())
        .getAllByRole("row")
        .map((one) => one.getAttribute("aria-level") + " " + (one.textContent ?? "").trim()),
    ).toEqual(["1 evals", "1 references", "1 SKILL.md"]);
    await user.click(await row("references"));
    await user.keyboard("{ArrowRight}");
    await user.click(await row("steps.md"));
    expect(await screen.findByText("The text of references/steps.md.")).toBeInTheDocument();
    expect(asked).toContainEqual({
      cmd: "skill_file",
      args: {
        plane: expect.anything(),
        workspace: "ops",
        persona: null,
        folder: "skills/deploy",
        path: "references/steps.md",
      },
    });
    // The project's own skill: each file opens in the project's file tab too.
    expect(screen.getByRole("button", { name: "Open in a tab of its own" })).toBeInTheDocument();
    expect(screen.queryByTestId("skill-files-read-only")).toBeNull();
  });

  it("edits the project's own skill's SKILL.md in the Text tab's editor", async () => {
    core([DEPLOY], folder());
    const onOpenView = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "files" }), { onOpenView });

    await user.click(await row("SKILL.md"));
    await user.click(await screen.findByRole("button", { name: "Open in a tab of its own" }));
    expect(onOpenView).toHaveBeenCalledWith(
      { from: null, view: "plane-file", key: "skills/deploy/SKILL.md" },
      "SKILL.md · Plane root",
    );
    await user.click(screen.getByRole("button", { name: "Edit SKILL.md" }));
    await waitFor(() => expect(tab(/Text/)).toHaveAttribute("aria-selected", "true"));
    expect(screen.getByRole("button", { name: "Stop editing deploy" })).toBeInTheDocument();
  });

  it("opens a built-in skill's files read-only", async () => {
    const SECRETS = skill("secrets", {
      level: "built-in",
      label: "built-in",
      grant: null,
      granted: null,
      folder: "/app/plugin/skills/purlis-secrets",
    });
    const asked = core([SECRETS], {
      skill_files: () => ({
        entries: [{ path: "SKILL.md", kind: "file", refused: null }],
        more: 0,
      }),
      skill_file: () => ({ kind: "text", text: "Reads the secrets." }),
    });
    const user = userEvent.setup();
    renderStudioAt(at(SECRETS, AT_THE_ROOT, { tab: "files" }));

    await user.click(
      await within(await screen.findByRole("treegrid", { name: "Files of secrets" })).findByRole(
        "row",
        { name: "SKILL.md" },
      ),
    );
    expect(await screen.findByText("Reads the secrets.")).toBeInTheDocument();
    expect(screen.getByTestId("skill-files-read-only")).toHaveTextContent(
      "Read only: built-in skills can't be changed.",
    );
    for (const name of ["Edit SKILL.md", "Open in a tab of its own"])
      expect(screen.queryByRole("button", { name })).toBeNull();
    expect(asked.find((one) => one.cmd === "skill_files")?.args).toMatchObject({
      folder: "/app/plugin/skills/purlis-secrets",
    });
  });

  it("reads the folder and the file shown again when the project's skills change", async () => {
    const asked = core([DEPLOY], folder());
    const user = userEvent.setup();
    const { rerender } = renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "files" }));
    await user.click(await row("SKILL.md"));
    await screen.findByText("The text of SKILL.md.");
    const reads = (cmd: string) => asked.filter((one) => one.cmd === cmd).length;
    const [walks, files] = [reads("skill_files"), reads("skill_file")];
    rerender(<SkillStudioTab plane={PLANE} changed={1} />);
    await vi.waitFor(() => {
      expect(reads("skill_files")).toBeGreaterThan(walks);
      expect(reads("skill_file")).toBeGreaterThan(files);
    });
  });

  it("says why an installed skill has no folder to list", async () => {
    const INSTALLED = skill("brainstorming", { folder: "" });
    const asked = core([INSTALLED]);
    renderStudioAt(at(INSTALLED, AT_THE_ROOT, { tab: "files" }));
    expect(await screen.findByTestId("skill-files-none")).toHaveTextContent(
      "its files are kept with the project's pins",
    );
    expect(asked.some((one) => one.cmd === "skill_files")).toBe(false);
  });

  it("says where the folder could not be read, with Try again", async () => {
    let refuse = true;
    core([DEPLOY], {
      skill_files: () => {
        if (refuse) throw "'skills/deploy' is not the folder of a skill the studio lists here";
        return DEPLOY_FOLDER;
      },
    });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "files" }));
    expect(await screen.findByTestId("skill-page-not-read")).toHaveTextContent(
      "is not the folder of a skill the studio lists here",
    );
    refuse = false;
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await row("SKILL.md")).toBeInTheDocument();
  });

  it("opens the skill's folder in the file manager from the … menu", async () => {
    const asked = core([DEPLOY], { skill_folder_open: () => null });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, inWorkspace("ops")));

    await page();
    await chooseMore("deploy", /^Open in (Finder|Files|File Explorer)$/, user);
    await vi.waitFor(() =>
      expect(asked).toContainEqual({
        cmd: "skill_folder_open",
        args: {
          plane: expect.anything(),
          workspace: "ops",
          persona: null,
          folder: "skills/deploy",
        },
      }),
    );
  });

  it("holds Open in the file manager for an installed skill, which has no folder here", async () => {
    const INSTALLED = skill("brainstorming", { folder: "" });
    core([INSTALLED]);
    const user = userEvent.setup();
    renderStudioAt(at(INSTALLED));
    await page();
    await user.click(screen.getByRole("button", { name: "More for brainstorming" }));
    const menu = await screen.findByRole("menu", { name: "More for brainstorming" });
    expect(
      within(menu).getByRole("menuitem", { name: /^Open in (Finder|Files|File Explorer)/ }),
    ).toHaveAttribute("aria-disabled", "true");
  });
});

describe("a built-in skill's page", () => {
  const SECRETS = skill("secrets", {
    level: "built-in",
    label: "built-in",
    grant: null,
    granted: null,
    folder: "/app/plugin/skills/purlis-secrets",
  });

  it("says it can't be edited, moved or turned off, and offers only what it can do", async () => {
    core([SECRETS]);
    const user = userEvent.setup();
    renderStudioAt(at(SECRETS));

    const shown = await page();
    expect(within(shown).getByTestId("skill-built-in")).toHaveTextContent(
      "It ships with purlis, so it can't be edited, moved or turned off.",
    );
    expect(within(shown).queryByRole("button", { name: "Edit secrets" })).toBeNull();
    expect(within(shown).queryByRole("button", { name: "Grade secrets" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "More for secrets" }));
    const menu = await screen.findByRole("menu", { name: "More for secrets" });
    // Only its folder opens, in the file manager (#5183): nothing that changes it.
    for (const row of within(menu).getAllByRole("menuitem"))
      if (!/^Open in /.test(row.textContent ?? ""))
        expect(row).toHaveAttribute("aria-disabled", "true");
    expect(menu).toHaveTextContent("Built-in skills can't be changed.");
  });

  it("keeps no text or history of its own here", async () => {
    core([SECRETS]);
    renderStudioAt(at(SECRETS, AT_THE_ROOT, { tab: "text" }));
    expect(await screen.findByTestId("skill-text-none")).toHaveTextContent(
      "It ships with purlis, inside the app.",
    );
    cleanup();
    forgetStudio();
    core([SECRETS]);
    renderStudioAt(at(SECRETS, AT_THE_ROOT, { tab: "history" }));
    expect(await screen.findByTestId("skill-history-none")).toHaveTextContent(
      "Built-in skills change with purlis itself",
    );
  });
});

describe("a skill's History", () => {
  it("lists each version with its runs, shows its changes and reverts to an older one", async () => {
    const asked = core([DEPLOY], {
      skill_diff: () => ({
        text: "--- a\n+++ b\n-Step one.\n+Step two.\n",
        cut: false,
        unseen: [],
      }),
      skill_revert_widens: () => null,
    });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "history" }));

    const newest = await screen.findByTestId(`skill-version-${NEW}`);
    expect(newest).toHaveTextContent("2 runs, 4 tool calls, 0 errors");
    expect(newest).not.toHaveTextContent("Revert to this");
    await user.click(screen.getAllByRole("button", { name: "Show changes" })[0]);
    const diff = await screen.findByTestId("skill-diff");
    expect(diff.querySelector('[data-line="added"]')).toHaveTextContent("+Step two.");
    await user.click(screen.getByRole("button", { name: "Revert to this" }));
    await user.click(await screen.findByRole("button", { name: "Revert" }));
    await waitFor(() =>
      expect(asked.find((one) => one.cmd === "skill_revert")?.args).toMatchObject({
        commit: OLD,
      }),
    );
  });

  it("shows Revert at work until the core answers, then takes the question away (#10789)", async () => {
    let answer: (done: unknown) => void = () => {};
    core([DEPLOY], {
      skill_revert_widens: () => null,
      skill_revert: () => new Promise((done) => (answer = done)),
    });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "history" }));
    await user.click(await screen.findByRole("button", { name: "Revert to this" }));
    await user.click(await screen.findByRole("button", { name: "Revert" }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: /^Revert(?! to)/ }).querySelector(".spinning"),
      ).not.toBeNull(),
    );
    answer({ notes: [] });
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: /^Revert(?! to)/ })).toBeNull(),
    );
  });

  it("says where a version from before a rename or a move comes back (#4017)", () => {
    expect(revertSaid("deploy", null)).toBe(
      "Put the skill back as this version had it? The revert is saved as a new version.",
    );
    expect(revertSaid("deploy", { name: "deploy", folder: "workspaces/ops/skills/deploy" })).toBe(
      "This version is from before the skill was moved, when it was in workspaces/ops/skills/deploy. Put its files back in the folder it has now? The revert is saved as a new version.",
    );
    expect(revertSaid("deploy", { name: "ship", folder: "skills/ship" })).toBe(
      "This version is from when the skill was named ship, in skills/ship. Put its files back in the folder deploy has now, with its name: line changed to deploy? The revert is saved as a new version.",
    );
  });

  it("says in place what could not be read, and reads it again", async () => {
    let tries = 0;
    core([DEPLOY], {
      skill_details: () => {
        tries += 1;
        if (tries === 1) throw "the history could not be read: git is busy";
        return details();
      },
    });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, AT_THE_ROOT, { tab: "history" }));

    const failed = await screen.findByTestId("skill-page-not-read");
    expect(failed).toHaveTextContent("git is busy");
    // The rest of the page still stands.
    expect(screen.getByRole("button", { name: "Edit deploy" })).toBeInTheDocument();
    await user.click(within(failed).getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId(`skill-version-${NEW}`)).toBeInTheDocument();
  });
});

describe("Use in this chat", () => {
  it("opens Use skill… on the chat last in front, with the skill picked", async () => {
    core();
    const open = vi.fn();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY), {
      wrap: (tab) => (
        <ChatToUseHere.Provider value={{ session: 7, name: "steward 5" }}>
          <UseSkillOpener value={open}>{tab}</UseSkillOpener>
        </ChatToUseHere.Provider>
      ),
    });

    await page();
    await user.click(screen.getByRole("button", { name: "Use in this chat" }));
    expect(open).toHaveBeenCalledWith(7, "deploy");
  });

  it("is offered with why not while no chat is open", async () => {
    core();
    renderStudioAt(at(DEPLOY));

    await page();
    expect(screen.getByRole("button", { name: "Use in this chat" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  });
});

describe("Edit", () => {
  it("turns the Text tab into the editor", async () => {
    core();
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY));

    await page();
    await user.click(screen.getByRole("button", { name: "Edit deploy" }));
    await waitFor(() => expect(tab(/Text/)).toHaveAttribute("aria-selected", "true"));
    expect(await screen.findByRole("button", { name: "Save" })).toBeInTheDocument();
  });
});

describe("a persona's studio", () => {
  it("adds a skill to the persona's own list from its Overview", async () => {
    const asked = core([DEPLOY], { persona_skill_change: () => null });
    const user = userEvent.setup();
    renderStudioAt(at(DEPLOY, asPersona("ops")));

    await page();
    await user.click(screen.getByRole("button", { name: "Add deploy to ops" }));
    await waitFor(() => expect(asked.some((one) => one.cmd.startsWith("persona"))).toBe(true));
  });
});

describe("what a skill's page says, in words", () => {
  it("says who gets a skill", () => {
    expect(whoGetsIt(DEPLOY, inWorkspace("ops"))).toBe("On: a chat in ops gets it.");
    expect(whoGetsIt(skill("x", { on: false, left_out: "off" }), AT_THE_ROOT)).toBe(
      "Left out: off",
    );
  });

  it("finds the file a skill's text is in, or says why there is none", () => {
    expect(skillFileOf(DEPLOY)).toEqual({ place: PLANE_ROOT, path: "skills/deploy/SKILL.md" });
    expect(
      skillFileOf(skill("r", { level: "repo", folder: "workspaces/ops/api/.claude/skills/r" })),
    ).toEqual({
      place: { workspace: "ops", repo: "api", piece: null },
      path: ".claude/skills/r/SKILL.md",
    });
    expect(skillFileOf(skill("i", { folder: "" }))).toHaveProperty("reason");
  });

  it("puts archived first, and says nothing of a built-in skill", () => {
    const off = skill("lint", { on: false, turned_off: true });
    expect(bannerOf(off, { clashes: [] }, inWorkspace("ops"), {})?.cause).toBe("off");
    const archived = details({ state: "archived" }).copies[0] as never;
    expect(bannerOf(off, { clashes: [] }, inWorkspace("ops"), { copy: archived })?.cause).toBe(
      "archived",
    );
    expect(
      bannerOf(skill("s", { level: "built-in", on: false }), { clashes: [] }, AT_THE_ROOT, {}),
    ).toBeUndefined();
  });

  it("marks added and removed lines, names a replacement, and says each group", () => {
    expect(diffLineKind("+added")).toBe("added");
    expect(diffLineKind("+++ b")).toBeUndefined();
    expect(lifecycleSaid("old", { state: "deprecated", replacement: "new" })).toContain("new");
    expect(groupSaid({ kind: "none" }, "No persona")).toBe("No persona");
  });
});
