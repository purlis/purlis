// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What folds in a list** (#3670): the sidebar Skills view's three groups (Needs you, in the
 * waiting colour; In this chat, its built-ins folded to one quiet line at its end; Left out,
 * folded), as `prototype/skills-sidebar` draws them, folded and unfolded by the keyboard, and a
 * filter that finds a folded built-in and draws it outside the fold. Held to axe and compared
 * with its baseline in Chromium and WebKit (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState, type CSSProperties } from "react";
import { expect, waitFor, within } from "storybook/test";
import { Sparkle } from "lucide-react";
import { scrollIntoViewport } from "react-aria/private/utils/scrollIntoView";
import {
  atTwiceTheText,
  expectDrawnWhole,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  untilFocused,
} from "../../stories.testkit";
import { Badge } from "../badge/Badge";
import { Button } from "../button/Button";
import { Dialog } from "../dialog/Dialog";
import { Panel } from "../panel/Panel";
import { List, ListRow, listScroller } from "./List";
import { ListCardRow } from "./CardRow";
import { ListFoldSection, ListRun } from "./Fold";
import { ListFilter } from "./ListFilter";
import { RowLabel, RowTrail } from "./Row";

interface Skill {
  name: string;
  level: string;
  says: string;
  needs?: boolean;
}

const NEEDS: Skill[] = [
  {
    name: "grilling",
    level: "persona",
    says: "Changed by a chat on 28 Oct. This chat keeps the version you accepted.",
    needs: true,
  },
];

const IN_THIS_CHAT: Skill[] = [
  {
    name: "deploy",
    level: "project",
    says: "Deploys a service with the checks the team agreed on.",
  },
  { name: "review-pr", level: "project", says: "Reviews a pull request against REVIEW.md." },
];

const BUILT_IN: Skill[] = [
  { name: "browser", level: "built-in", says: "Drives a real browser for a task that needs one." },
  { name: "handoff", level: "built-in", says: "Moves work into a new chat you'll read yourself." },
  {
    name: "secrets",
    level: "built-in",
    says: "Uses a vault credential without showing its value.",
  },
  { name: "compact", level: "built-in", says: "Compacts a workspace's or persona's memory." },
];

const LEFT_OUT: Skill[] = [
  { name: "lint-rs", level: "workspace", says: "Off in smart-ide" },
  { name: "gpu-profile", level: "local", says: "Claude Code can't take it" },
];

const SKILL = { one: "skill", many: "skills" };

/** The cell a fold's row holds, which says whether it is open. */
const cellOf = (one: HTMLElement) => within(one).getByRole("gridcell");

const matches = (query: string) => (skill: Skill) =>
  query !== "" && skill.name.toLowerCase().includes(query.toLowerCase());

/** One skill's card. */
const card = (skill: Skill, tone?: "warning" | "quiet") => (
  <ListCardRow
    key={skill.name}
    id={skill.name}
    textValue={skill.name}
    name={skill.name}
    mark={<Badge>{skill.level}</Badge>}
    description={tone === undefined ? skill.says : undefined}
    reason={tone === undefined ? undefined : { says: skill.says, tone }}
  />
);

/** **The sidebar Skills view's groups**, in a 260 px side view, on the side panel's ground (#3774). */
function SkillGroups() {
  const [query, setQuery] = useState("");
  const [leftOutFolded, setLeftOutFolded] = useState(true);
  const [said, setSaid] = useState("Nothing run");
  const shown = (skills: Skill[]) =>
    query === "" ? skills : skills.filter((one) => one.name.includes(query.toLowerCase()));
  const needs = shown(NEEDS);
  return (
    <Panel variant="side">
      <div style={{ inlineSize: "260px" }}>
        <ListFilter noun={SKILL} total={9} query={query} onQuery={setQuery} />
        <List aria-label="Skills" size="sm" onAction={(key) => setSaid(`Opened ${String(key)}`)}>
          {/* Needs you is drawn only while it holds something. */}
          {needs.length > 0 && (
            <ListFoldSection id="needs" title="Needs you" count={needs.length} tone="waiting">
              {needs.map((one) => card(one, "warning"))}
            </ListFoldSection>
          )}
          <ListFoldSection
            id="in"
            title="In this chat"
            count={shown(IN_THIS_CHAT).length + BUILT_IN.length}
          >
            {shown(IN_THIS_CHAT).map((one) => card(one))}
            <ListRun
              id="built-in"
              items={BUILT_IN}
              standsOut={matches(query)}
              says={(count) => `${count} built-in skills`}
              mark={<Sparkle aria-hidden="true" />}
              closing={{
                says: "They ship with purlis: they can't be edited or turned off.",
                children: (
                  <Button size="sm" variant="ghost" onPress={() => setSaid("Make my own copy")}>
                    Make my own copy…
                  </Button>
                ),
              }}
            >
              {(one) => card(one)}
            </ListRun>
          </ListFoldSection>
          <ListFoldSection
            id="out"
            title="Left out"
            count={shown(LEFT_OUT).length}
            folded={leftOutFolded}
            onFoldedChange={setLeftOutFolded}
          >
            {shown(LEFT_OUT).map((one) => card(one, "quiet"))}
          </ListFoldSection>
        </List>
        <p role="status" style={{ margin: "var(--space-3) 0 0" }}>
          {said}
        </p>
      </div>
    </Panel>
  );
}

const meta = {
  component: SkillGroups,
} satisfies Meta<typeof SkillGroups>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **The Skills view's groups, folded**: Needs you in the waiting colour, In this chat with its
 * built-ins folded to one quiet line at its end, and Left out folded. ↓ walks the names and the
 * rows; Enter on Left out unfolds it, ← folds it again and → unfolds it; Enter on the quiet line
 * unfolds the built-ins in place, with its closing line after them, and Space folds them again;
 * a group's name runs nothing of the list's. The picture is the groups folded, the keyboard on
 * the quiet line.
 */
export const SkillsViewGroups: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = canvas.getByRole("grid", { name: "Skills" });
    const row = (name: string | RegExp) => within(list).getByRole("row", { name });
    const needs = row("Needs you, 1");
    await expect(cellOf(needs)).toHaveAttribute("aria-expanded", "true");
    const leftOut = row("Left out, 2");
    await expect(cellOf(leftOut)).toHaveAttribute("aria-expanded", "false");
    await expect(within(list).queryByRole("row", { name: "lint-rs" })).toBeNull();
    // The filter, then the list's one stop: the first group's name.
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(() => needs, "Groups: Tab lands on the first group's name");
    await userEvent.keyboard("{Enter}");
    await expect(canvas.getByRole("status")).toHaveTextContent("Nothing run");
    // Enter folded it; → unfolds it again.
    await waitFor(() => expect(cellOf(needs)).toHaveAttribute("aria-expanded", "false"));
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(cellOf(needs)).toHaveAttribute("aria-expanded", "true"));
    await untilFocused(() => needs, "Groups: Right unfolds and keeps the keyboard on the name");
    // Down through the rows to the quiet line.
    for (let at = 0; at < 5; at += 1) await userEvent.keyboard("{ArrowDown}");
    const line = row("4 built-in skills");
    await untilFocused(() => line, "Groups: Down reaches the quiet line");
    await expect(cellOf(line)).toHaveAttribute("aria-expanded", "false");
    // The rows above it keep their place as it unfolds.
    const above = row("review-pr").getBoundingClientRect().top;
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(row("browser")).toBeVisible());
    await expect(row("review-pr").getBoundingClientRect().top).toBe(above);
    await expect(
      within(list).getByRole("row", {
        name: "They ship with purlis: they can't be edited or turned off.",
      }),
    ).toBeVisible();
    await untilFocused(() => line, "Groups: the keyboard stays on the quiet line");
    await userEvent.keyboard(" ");
    await waitFor(() => expect(within(list).queryByRole("row", { name: "browser" })).toBeNull());
    // Left out: → unfolds, ← folds.
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => leftOut, "Groups: Down reaches Left out");
    await userEvent.keyboard("{ArrowRight}");
    await waitFor(() => expect(row("lint-rs")).toBeVisible());
    await userEvent.keyboard("{ArrowLeft}");
    await waitFor(() => expect(within(list).queryByRole("row", { name: "lint-rs" })).toBeNull());
    await userEvent.keyboard("{ArrowUp}");
    await untilFocused(() => line, "Groups: Up goes back to the quiet line");
    expectFocusInSight();
  },
};

/**
 * **A filter finds a folded built-in** and draws it on its own, outside the fold; the quiet line
 * counts only what it still folds. The picture is the filtered groups.
 */
export const AFilterFindsABuiltIn: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = canvas.getByRole("grid", { name: "Skills" });
    await userEvent.type(canvas.getByRole("searchbox", { name: "Filter skills" }), "secr");
    await waitFor(() => expect(within(list).getByRole("row", { name: "secrets" })).toBeVisible());
    await expect(
      cellOf(within(list).getByRole("row", { name: "3 built-in skills" })),
    ).toHaveAttribute("aria-expanded", "false");
    await expect(within(list).queryByRole("row", { name: "browser" })).toBeNull();
    await expect(within(list).queryByRole("row", { name: /Needs you/ })).toBeNull();
  },
};

// --- The sticky group line (#8117, L3: R-392, R-452, R-590) ----------------------------------

/** Where a folder is, as the Repos view groups it: Needs you, Working's three sub-groups,
 *  Finished and Dormant. */
type FolderState = "needs" | "working" | "pull-request" | "idle" | "finished" | "dormant";

/** One branch folder: its repo, its name, its state and its size in GB. */
type Folder = readonly [repo: "purlis" | "site", name: string, state: FolderState, gb: number];

/**
 * **168 branch folders in two repos** (R-569 in phase 0, until V3's `ReposModel` fixture): the
 * Repos view prototype's (#7997) names, states and sizes, copied as data, its second repo named
 * `site`: 253 GB in all, 3 need you, 107 working (12 with a chat, 71 on a pull request, 24 idle),
 * 46 finished and 12 dormant.
 */
const FOLDERS: readonly Folder[] = [
  ["purlis", "The in-app chat path is deleted: chats run only in the session host", "working", 1.8],
  [
    "purlis",
    "A close never holds the window on a slow host; the axe spec answers the question by name",
    "pull-request",
    0.3,
  ],
  ["purlis", "Forget always names the machine that keeps the runner", "finished", 0.1],
  [
    "purlis",
    "H20: the new-chat picker reads the project's policy once, not per persona",
    "pull-request",
    3.3,
  ],
  ["purlis", "Pane links: file-link follow-ups", "pull-request", 0.3],
  [
    "purlis",
    "story-baselines-pull fetches the artifact through gh api, and chats never use the update-baselines label",
    "idle",
    7,
  ],
  ["purlis", "4972-finish-strip-follow-ups-again-t7dxtpke", "pull-request", 1.7],
  ["purlis", "Risk on the row, and a deliberate press", "finished", 0.1],
  [
    "purlis",
    "Kept task screens: kept at a quit, a Settings switch, and the number's size",
    "dormant",
    0.7,
  ],
  ["purlis", "Secret ask: the end-to-end check and final security review", "pull-request", 4.1],
  ["purlis", "The Skill studio marks hints and shows an org's skill controls", "dormant", 0.6],
  [
    "purlis",
    "Extensions: Read again on the extensions-unread notice, and no older answer replaces a newer one",
    "pull-request",
    5.3,
  ],
  [
    "purlis",
    "Sandbox: Allow once covers every task its Notice lists, and one-chat Allows reach only their chat",
    "finished",
    2.1,
  ],
  ["purlis", "Runners: where a carried sign-in waits, and which runners carry", "idle", 0.2],
  [
    "purlis",
    "A frozen pane typed into and sent nothing back starts again; [DEBUG-5478] diagnostics for its cause",
    "pull-request",
    1.3,
  ],
  ["purlis", "5675-conflict-bring-main-into-the-temp-f-enw045md", "pull-request", 0.3],
  [
    "purlis",
    "A profile keep on a pool's runner also sets Claude Code's computer-use choice back to its default",
    "finished",
    0.4,
  ],
  [
    "purlis",
    "Restart wake: background-turn and own-work warnings, and a quit keeps a chat's temp folder for its wake line",
    "pull-request",
    0.3,
  ],
  ["purlis", "SC-4: Hibernate greyed on a runner's chat, with the core's reason", "idle", 0.2],
  [
    "purlis",
    "Time every step of a remote start: SSH forward, docker checks, link, handshake, runner and browser start",
    "pull-request",
    0.5,
  ],
  ["purlis", "6270-remote-pool-pin-change-bgqrmsbc", "pull-request", 1.4],
  ["purlis", "6373-mutation-probes-help-chat-restart-t-ts0ev7bd", "pull-request", 0.5],
  [
    "purlis",
    "Brokered commit follow-ups: from above a branch folder, pre-allowed, paced; link check per project",
    "finished",
    2.4,
  ],
  [
    "purlis",
    "brokered writes: a chat's workspace is read against the app's project",
    "finished",
    5.3,
  ],
  [
    "purlis",
    "Guard: the Bash hook's own budget on main, a held merge says so, and purlis report's fast path",
    "finished",
    2.7,
  ],
  ["purlis", "Draw the pictures of the hibernated chat's stories (fixes main)", "finished", 2.6],
  [
    "purlis",
    "Fault suite: Pool forgotten and B1–B4 run in the app's remote-pool behaviour tests",
    "pull-request",
    1.3,
  ],
  [
    "purlis",
    "NO-3 follow-ups: Start fresh keeps its place and warns mid-turn; focus after Forget",
    "finished",
    1.9,
  ],
  [
    "purlis",
    "The new-chat picker keeps its first answer when the state folder or machine.json is rewritten",
    "idle",
    0.2,
  ],
  ["purlis", "Counts that wait on you are round badges in the ✋'s colour", "idle", 0.5],
  [
    "purlis",
    "Core stalls name their culprit; a window's focus, size and place are handled off the main thread (H14)",
    "working",
    0.4,
  ],
  [
    "purlis",
    "Pool setup says a pool's host needs Linux 6.12 before a chat is tried",
    "working",
    0.2,
  ],
  ["purlis", "fix: port the purlis.chats second review fixes onto main", "needs", 0.6],
  ["purlis", "fixes main: a menu opened as a tab closes stays open", "idle", 0.6],
  ["purlis", "Signing branch onto main merge 7641 and fb94yesj", "idle", 1.5],
  ["purlis", "Open link and Copy link on the terminal's menu", "pull-request", 0.5],
  [
    "purlis",
    "Card family: a pressable card member for the welcome's doors and repo cards",
    "idle",
    1.4,
  ],
  ["purlis", "Closed-chat card for chats no dispatch started", "pull-request", 5.8],
  ["purlis", "A task's record lists the files it changed", "pull-request", 2],
  [
    "purlis",
    "Linux's outcome bars judge a 750 ms median guard and are required",
    "pull-request",
    0.3,
  ],
  [
    "purlis",
    "Dependency updates to green: rust group, Rust 1.100, web, Playwright 1.65, site",
    "pull-request",
    0.4,
  ],
  [
    "purlis",
    "A chat removes finished branch folders when nothing real would be lost",
    "pull-request",
    3.8,
  ],
  [
    "purlis",
    "Review: a memory or todo tab reads again when its workspace's or persona's folder goes",
    "pull-request",
    4.6,
  ],
  [
    "purlis",
    "Fix main stories: ReportDraftNotices › Read Opens The Draft redraws its purlis cells after",
    "pull-request",
    2.4,
  ],
  [
    "purlis",
    "A fresh runner's proof covers the rarer places a task's work can be",
    "finished",
    4.1,
  ],
  [
    "purlis",
    "Sandbox: GitHub Actions log storage is part of gh's routes; scoped Allows wait to settle",
    "pull-request",
    0.5,
  ],
  ["purlis", "A harness's internal variables stay out of a chat's environment", "idle", 0.4],
  [
    "purlis",
    "Linux wrap leftovers: the leftover-shell tests run inside the wrap, the sandbox install action is removed",
    "finished",
    0.4,
  ],
  ["purlis", "loop-6232-baseline", "pull-request", 1.7],
  ["purlis", "m61-7988-run-grant-refuse-the-listed-fam-083dxh48", "idle", 0.3],
  [
    "purlis",
    "Inbox: the files that can run later Notice is listed first, reads fresh, and skips folders purlis made",
    "finished",
    4.9,
  ],
  ["purlis", "Skill studio docs page and news entry", "finished", 3.1],
  ["purlis", "CI: a draft pull request runs no macOS job; marking it ready runs them", "idle", 2.1],
  [
    "purlis",
    "ci: with no main build, a pull request's Linux cold start reports and says it went ungated",
    "idle",
    0.5,
  ],
  [
    "purlis",
    "story-baselines-pull: remove its download and unpack folder on every finish",
    "finished",
    3.4,
  ],
  [
    "purlis",
    "The Skill studio's Library opens at a deep chosen row with a screen of rows and that row",
    "pull-request",
    0.3,
  ],
  [
    "purlis",
    "SC-4c: the rested predicate, and the typed reasons a chat cannot be hibernated",
    "finished",
    0.5,
  ],
  [
    "purlis",
    "The macOS outcome bar restarts its chat once the chat has spoken, and uses its skill in the new one",
    "idle",
    0.4,
  ],
  ["purlis", "Skill studio: preview a chat started in a clone", "idle", 0.3],
  [
    "purlis",
    "From a chat, purlis skill edit --from and skill new leave a draft in the Skill studio",
    "idle",
    0.6,
  ],
  ["purlis", "Library: a Select mode for acting on several skills", "finished", 2.1],
  [
    "purlis",
    "docs: platforms says a pull request runs only what its change touches; shows the app builds skip path",
    "finished",
    1.8,
  ],
  [
    "purlis",
    "One settings search across every level, with Set here; every setting a palette row",
    "idle",
    2.8,
  ],
  ["purlis", "Status bar: the Notices dot sits at the bell's corner again", "pull-request", 0.5],
  ["purlis", "m69-4758-the-switch-a-chat-isn-t-a-tab-7bt9bht3", "pull-request", 3.3],
  ["purlis", "Handoffs and tasks arrive without a pane", "pull-request", 0.2],
  [
    "purlis",
    "Resting on a tab and placement mode draw the drag's preview, told to nobody until the drop",
    "pull-request",
    0.5,
  ],
  ["purlis", "Narrow windows fold panes to rails", "pull-request", 2.3],
  ["purlis", "hookwire: a line is judged by its sender while the sender is there", "idle", 4.1],
  [
    "purlis",
    "The pane foot's warning number holds a contrast minimum, and the foot's leftovers",
    "finished",
    0.2,
  ],
  [
    "purlis",
    "Room for a tab's name: a 160 px least width, an × that takes no room, and the tasks count gone",
    "pull-request",
    0.1,
  ],
  ["purlis", "Theme check: hard-limit findings name a pair's second layer", "pull-request", 0.3],
  [
    "purlis",
    "Review: a cause changed in the task it was drawn in is kept, and a spec ends only the chat it asked about",
    "dormant",
    2,
  ],
  [
    "purlis",
    "Count the merge row story's hold age from now, so main's stories go green",
    "pull-request",
    4.5,
  ],
  ["purlis", "Sandbox: the Skill studio's records are integrity paths", "finished", 1.2],
  [
    "purlis",
    "Test what is built: a held host let on at once, a chat's Network view, a wait counted at the hook",
    "working",
    4,
  ],
  [
    "purlis",
    "Pane links: a runner chat's file opens read-only, read from inside the runner",
    "pull-request",
    0.4,
  ],
  [
    "purlis",
    "Pane links: OSC 8 hyperlinks, with an ask when their words name another target",
    "pull-request",
    0.3,
  ],
  ["purlis", "Pane links: 'chat 641' focuses the chat or opens its card", "finished", 0.5],
  ["purlis", "m73-runner-file-links-folders-and-hover-bjq0956m", "dormant", 0.7],
  [
    "purlis",
    "A profile keep on a pool's runner restores the per-project MCP settings in Claude's state file it was missing",
    "pull-request",
    1.7,
  ],
  [
    "purlis",
    "Skip the base policy compile's second covering pass when the harness adds no denials",
    "finished",
    1.6,
  ],
  ["purlis", "Release: a red main ci stops the dev build without a red job", "finished", 1.2],
  [
    "purlis",
    "Finished turns read only the recent event log, and sandbox state and asks share one read per burst",
    "finished",
    2.3,
  ],
  [
    "purlis",
    "Say why a chat's own scheduled wake-up still ends its turn as needs you",
    "finished",
    0.5,
  ],
  ["purlis", "pane-links-files2", "pull-request", 5.4],
  [
    "purlis",
    "Secret asks: the asks list off the window's thread, the run picker's checks read once",
    "idle",
    1.6,
  ],
  [
    "purlis",
    "Runners: a cluster pool's row lists its profiles and signs them in on its runner",
    "working",
    5.3,
  ],
  [
    "purlis",
    "Pool setup: parity drives the whole of Try it, and a scenario walks the Docker path",
    "finished",
    0.3,
  ],
  [
    "purlis",
    "Pool setup: joining a team's pool, Send to your admin, Get help",
    "pull-request",
    1.5,
  ],
  ["purlis", "Repository instructions: Add to memory carries no emphasis", "finished", 0.1],
  ["purlis", "private-repeat-1761-measurement-on-merge-sbrx5mhv", "pull-request", 6.8],
  [
    "purlis",
    "Read the window's timed reads on one beat, paused while it is hidden",
    "pull-request",
    2.2,
  ],
  ["purlis", "While you were away: one summary of what happened", "pull-request", 0.5],
  [
    "purlis",
    "Core: the prerequisite list and its event, with the policy prerequisite",
    "needs",
    2.7,
  ],
  [
    "purlis",
    "A window focus draws no project view, and asks stale clones for the one in front (felt speed 3, H7)",
    "finished",
    0.4,
  ],
  [
    "purlis",
    "A pool's limits: team defaults and a highest allowed on cluster pools",
    "pull-request",
    0.3,
  ],
  [
    "purlis",
    "The old-app check lets the update restart through and says why in a dialog (RN-9 fold-ins)",
    "pull-request",
    0.5,
  ],
  ["purlis", "Start chat: the Runs on stories picture the row they are about", "dormant", 0.5],
  [
    "purlis",
    "Release: a dev build's macOS leg may run on a self-hosted Mac chosen by MACOS_RELEASE_RUNNER",
    "finished",
    0.1,
  ],
  [
    "purlis",
    "Release: lighter dev builds (dependency debug info off; per-platform ships, off)",
    "pull-request",
    3.3,
  ],
  [
    "purlis",
    "A key word and a colon end a line: save no longer reads the next line as a credential's value",
    "finished",
    0.4,
  ],
  [
    "purlis",
    "Release: every checkout leaves out the story screenshot baselines (1,085 MB to 135 MB)",
    "pull-request",
    1.5,
  ],
  [
    "purlis",
    "Pool setup: Try it starts a real chat on the pool, and its last screen",
    "pull-request",
    0.5,
  ],
  [
    "purlis",
    "Remote start baseline: the step tables of the first remote-parity run",
    "finished",
    0.2,
  ],
  [
    "purlis",
    "Browser engine: confirm page state before clearing sites during a login",
    "pull-request",
    3.8,
  ],
  ["purlis", "remote-map-research-one-ssh-connection-p-cvvbbvsz", "dormant", 2.5],
  [
    "purlis",
    "CI: show the remote start's step table in the remote-parity log on a pass",
    "pull-request",
    1.3,
  ],
  [
    "purlis",
    "Fault suite that defines trust: fault script, 15 cases, missing fixtures fail in CI, remote-parity required",
    "pull-request",
    2.2,
  ],
  [
    "purlis",
    "Branch folder states answer at once and stay kept until a folder changes",
    "working",
    0.5,
  ],
  ["purlis", "Research note: where the release build's time and memory go", "working", 2],
  ["purlis", "restart-list-every-own-work-case-a-resta-hp7jtc4m", "pull-request", 3.9],
  ["purlis", "Keep a hand-set fold of the Chats list across a window reload", "dormant", 4.5],
  [
    "purlis",
    "Runners, cluster pools, the cluster operator and clones made outside purlis: sweep 10",
    "pull-request",
    0.3,
  ],
  ["purlis", "Runners: the cluster operator, first slice", "pull-request", 1.8],
  [
    "purlis",
    "Secret fill: a seed in any case, what a grant fills, the leaving ask, narrowed chats, long typed texts",
    "pull-request",
    0.5,
  ],
  [
    "purlis",
    "Browser login: a preset of secret fill, in the browser you're watching",
    "pull-request",
    0.2,
  ],
  ["purlis", "test: the Signed commits card waits for its GitHub row", "finished", 2.4],
  [
    "purlis",
    "Skill studio docs: checks, a draft's grade and purlis-skill-studio, and five mismatches put right",
    "pull-request",
    0.3,
  ],
  ["purlis", "status-reset-order-4776", "pull-request", 0.3],
  [
    "purlis",
    "Runners: --check answers in a status, --pool keeps first, a gone runner's chats, Remove on another engine",
    "pull-request",
    1.6,
  ],
  [
    "purlis",
    "Test flakes: Compared story waits for its dialog, table tests wait for rows, Label in Name check that can fail",
    "idle",
    1.3,
  ],
  [
    "purlis",
    "A table's focused control ends at one scroll, its focus ring in its frame (fixes main stories)",
    "finished",
    0.1,
  ],
  [
    "purlis",
    "train 6: the tickets' tests meet main's guards and the renamed server",
    "finished",
    0.1,
  ],
  [
    "purlis",
    "CI flake guard, train A: retry, daily ci-health, quarantine, budgets",
    "finished",
    0.4,
  ],
  ["purlis", "Story baselines for RaisedAlert and HibernatedNotice (fixes main)", "needs", 0.3],
  [
    "purlis",
    "Pool setup: Connect over SSH works from a path with a space, and says when no host key was recorded",
    "idle",
    0.5,
  ],
  [
    "purlis",
    "Fault suite B1 proves the negative; budget series and evidence kept apart by test",
    "pull-request",
    0.3,
  ],
  [
    "purlis",
    "One login: the forge route honours guards.merge (log and off forward merges)",
    "finished",
    1.5,
  ],
  ["purlis", "wash-laid-4795", "pull-request", 0.1],
  ["site", "After a conversion, ask for the old export to be removed", "dormant", 0.3],
  [
    "site",
    "Train 80 CI: every removed or added submodule pointer in the fixture names its own commit",
    "working",
    4.8,
  ],
  ["site", "M66: view frame, a view tab's back/forward and path, page tabs", "finished", 0.1],
  ["site", "Table: the row-selection check comes from the choice family", "working", 1.3],
  [
    "site",
    "ci: the outcome bars build dev-release without the crash handler's line tables",
    "idle",
    2.3,
  ],
  [
    "site",
    "projectSwitch.cost: hold the window's clock, so a slow runner's switch is not a beat late",
    "pull-request",
    1.8,
  ],
  ["site", "The brief a task was sent can be read", "finished", 0.3],
  [
    "site",
    "Onboarding: a late read before any press releases the hold, so the steps swap in (e2e flake)",
    "finished",
    3.2,
  ],
  [
    "site",
    "Held CI-file push: never revert the base; send only the branch's own changes",
    "finished",
    0.4,
  ],
  ["site", "tokens-memory-3005", "pull-request", 0.1],
  ["site", "A theme controls workspace tint", "idle", 2.1],
  [
    "site",
    "Browsers: a blanked field is painted over in a frame the page turns, scales or zooms",
    "finished",
    1.2,
  ],
  [
    "site",
    "Skills chip: read a chat's set again after a restart or a skill change",
    "finished",
    0.4,
  ],
  ["site", "Hold the later-code names by path on Linux and weigh what they hold", "dormant", 0.2],
  ["site", "HY-18: ticket and ADR issue forms", "pull-request", 2.3],
  [
    "site",
    "Title bar: an unpinned or dormant chip's edge is drawn in its muted words, 3:1 in every theme",
    "pull-request",
    4.4,
  ],
  [
    "site",
    "Restored chats: no cache-home write race, and one project's hung starts no longer hold up the others",
    "pull-request",
    0.2,
  ],
  ["site", "Age a never-started cut's reflog too in the app's unclaimed-row test", "finished", 1.2],
  ["site", "land-4506-images-are-public-wkqxt5vr", "pull-request", 0.4],
  ["site", "Expect the hand to count one thing waiting in the chat-state scenario", "idle", 0.3],
  ["site", "Show a declared harness's env namespace on its approval line", "pull-request", 0.1],
  ["site", "Web addresses in every pane are links, decided by the core", "pull-request", 1.5],
  ["site", "The working-folders lsof read has a deadline and does not block", "pull-request", 0.2],
  ["site", "dispatch: the person asks a persona from a chat's tab", "pull-request", 0.5],
  ["site", "Status bar: Reset order puts every item back in its shipped place", "working", 0.4],
  ["site", "train 44: ST-1's picked entries no longer shadow ST-3's entries()", "idle", 5.4],
  ["site", "parts-drawn-3384", "pull-request", 1.5],
  [
    "site",
    "forge and history: purlis names for new work, old names still recognised (RN-2c)",
    "working",
    0.5,
  ],
  [
    "site",
    "secret checks: every guard reads escapes, one finding per value, joined lines",
    "finished",
    0.1,
  ],
  [
    "site",
    "Drop a chat's word that its dispatch waits on memory when the chat closes",
    "finished",
    1.2,
  ],
  [
    "site",
    "Read again where a read fails once; a live switch's failed save goes to Saving",
    "pull-request",
    0.3,
  ],
  ["site", "Tint search: measure each side at the chroma it is drawn at", "working", 2.1],
  ["site", "r6b-4011", "pull-request", 1.8],
  [
    "site",
    "Tab strip marks on the tabs' line, their tooltips clear; pane header padding",
    "finished",
    1.2,
  ],
  [
    "site",
    "Theme: window creation stays inside the start budget with a project's fonts; Linux follows a contrast change",
    "finished",
    0.2,
  ],
  ["site", "combo-base", "dormant", 3.3],
  [
    "site",
    "save: the secret check also asks each decoded key and string on its own",
    "dormant",
    2.6,
  ],
  ["site", "research-tab-commands-base", "dormant", 0.2],
];

/** The groups a folder is drawn in, in the view's order, with Working's sub-groups. */
const GROUPS = [
  { id: "needs", title: "Needs you", holds: ["needs"] },
  { id: "working", title: "Working", holds: ["working", "pull-request", "idle"] },
  { id: "finished", title: "Finished", holds: ["finished"] },
  { id: "dormant", title: "Dormant", holds: ["dormant"] },
] as const;

/** Working's sub-groups' lines: what each says of how many it holds. */
const SUB_GROUPS: Record<"working" | "pull-request" | "idle", (count: number) => string> = {
  working: (count) => `${count} with a chat working`,
  "pull-request": (count) => `${count} waiting on a pull request`,
  idle: (count) => `${count} idle`,
};

/** A folder drawn as a row. */
type FolderRow = { id: string; name: string; repo: string; state: FolderState; gb: number };

/** **`count` folders**: the 168, and past them the same again, named apart, for a longer list. */
function foldersOf(count: number): FolderRow[] {
  return Array.from({ length: count }, (_, at) => {
    const [repo, name, state, gb] = FOLDERS[at % FOLDERS.length];
    const round = Math.floor(at / FOLDERS.length);
    return {
      id: `folder-${at}`,
      name: round === 0 ? name : `${name} (${round + 1})`,
      repo,
      state,
      gb,
    };
  });
}

/** A folder's row: its name, its repo and its size. */
const folderRow = (folder: FolderRow) => (
  <ListRow key={folder.id} id={folder.id} textValue={folder.name}>
    <RowLabel>{folder.name}</RowLabel>
    <RowTrail>
      <Badge>{folder.repo}</Badge>
      {`${folder.gb} GB`}
    </RowTrail>
  </ListRow>
);

/** **The groups of `folders`**, each a section whose own line folds it; Working's sub-groups
 *  are runs, each line its own, unfolded. */
function FolderGroups({ folders }: { folders: readonly FolderRow[] }) {
  return GROUPS.map((group) => {
    const held = folders.filter((one) => (group.holds as readonly string[]).includes(one.state));
    return (
      <ListFoldSection
        key={group.id}
        id={group.id}
        title={group.title}
        count={held.length}
        tone={group.id === "needs" ? "waiting" : undefined}
      >
        {group.id === "working"
          ? (["working", "pull-request", "idle"] as const).map((sub) => (
              <ListRun
                key={sub}
                id={`sub-${sub}`}
                items={held.filter((one) => one.state === sub)}
                says={SUB_GROUPS[sub]}
                defaultFolded={false}
              >
                {folderRow}
              </ListRun>
            ))
          : held.map(folderRow)}
      </ListFoldSection>
    );
  });
}

/** The stand-in pinned block's and selection bar's heights, the caller's to give the list. */
const PINNED_SIZE = "calc(var(--size-control) * 2)";
const BAR_SIZE = "calc(var(--size-control) + var(--space-4))";

/**
 * **A list of `count` folders under a stand-in pinned block, with a stand-in selection bar**,
 * in a side panel, as the Repos view (U1) will hold them: one scroller holding the block, the
 * list and the bar, which hands the list the block's and the bar's heights. The bar holds the
 * act that opens a dialog over all of it.
 */
function FoldersUnderAPinnedBlock({
  count,
  inlineSize = "22rem",
}: {
  count: number;
  /** How wide the scroller is: a side view's, or the window's, for a dialog to stand over it. */
  inlineSize?: string;
}) {
  const [asking, setAsking] = useState(false);
  return (
    <Panel variant="side">
      <div
        {...listScroller()}
        data-testid="scroller"
        style={
          {
            inlineSize,
            blockSize: "24rem",
            "--list-pinned-size": PINNED_SIZE,
            "--list-bar-size": BAR_SIZE,
          } as CSSProperties
        }
      >
        <div
          data-testid="pinned"
          style={{
            position: "sticky",
            insetBlockStart: 0,
            zIndex: 2,
            blockSize: PINNED_SIZE,
            backgroundColor: "var(--surface-base)",
          }}
        >
          <p style={{ margin: 0 }}>253 GB in 168 folders</p>
        </div>
        <List aria-label="Folders" size="sm">
          <FolderGroups folders={foldersOf(count)} />
        </List>
        <div
          data-testid="bar"
          style={{
            position: "sticky",
            insetBlockEnd: 0,
            zIndex: 2,
            display: "flex",
            alignItems: "center",
            blockSize: BAR_SIZE,
            backgroundColor: "var(--surface-base)",
          }}
        >
          <Button size="sm" onPress={() => setAsking(true)}>
            Remove 3…
          </Button>
        </div>
      </div>
      {asking && (
        <Dialog
          title="Remove 3 folders?"
          onClose={() => setAsking(false)}
          main={{ children: "Remove 3 folders", onPress: () => setAsking(false) }}
        >
          <p style={{ margin: 0 }}>Their branches are kept.</p>
        </Dialog>
      )}
    </Panel>
  );
}

/** **A list of `count` folders drawn in part**, its own scroller of a fixed height, as the
 *  window gives a long list (`AllChats`), saying which group it told its caller is open at its
 *  top, in the order it told them. */
function FoldersDrawnInPart({ count }: { count: number }) {
  const [told, setTold] = useState<readonly string[]>([]);
  return (
    <Panel variant="side">
      <div style={{ inlineSize: "22rem" }}>
        <List
          aria-label="Folders"
          size="sm"
          drawnInPart
          className="max-h-96 overflow-y-auto"
          onGroupAtTop={(group) => setTold((was) => [...was, group ?? "none"])}
        >
          <FolderGroups folders={foldersOf(count)} />
        </List>
        <p role="status" style={{ margin: 0 }}>
          {`Told: ${told.join(", ")}`}
        </p>
      </div>
    </Panel>
  );
}

const boxOf = (element: Element) => element.getBoundingClientRect();

/** Whether two boxes share any area: touching edges do not, nor do they within half a pixel. */
const intersect = (one: DOMRect, other: DOMRect) =>
  one.top < other.bottom - 0.5 &&
  other.top < one.bottom - 0.5 &&
  one.left < other.right - 0.5 &&
  other.left < one.right - 0.5;

/** The pinned block's, the bar's and every group line's that the focused row does not lie
 *  clear of, by name; nothing when it is clear. */
function coveringTheFocus(scroller: HTMLElement): string[] {
  const focused = document.activeElement?.closest<HTMLElement>('[role="row"]');
  if (focused === null || focused === undefined) return ["nothing: no row has the keyboard"];
  const row = boxOf(focused);
  const parts: [string, Element][] = [
    ["the pinned block", within(scroller).getByTestId("pinned")],
    ["the bar", within(scroller).getByTestId("bar")],
    ...[...scroller.querySelectorAll('[data-part="header"][data-fold]')]
      .filter((line) => line !== focused)
      .map((line): [string, Element] => [`the line of ${line.textContent ?? "a group"}`, line]),
  ];
  return parts
    .filter(([, part]) => intersect(row, boxOf(part)))
    .map(([name]) => `${focused.textContent ?? "the row"} is under ${name}`);
}

/** **Scrolls `scroller` until `element`'s top is `past` px above its top.** */
function scrollPast(scroller: HTMLElement, element: Element, past: number) {
  scroller.scrollTop += boxOf(element).top - boxOf(scroller).top + past;
}

/**
 * **Stops a story whose list has gone.** One that ran out of its time plays on, and the next story
 * starts beside it: it would ask for frames and press keys in that one's page (#10979).
 */
function stillHere(scroller: HTMLElement): void {
  if (!scroller.isConnected) throw new Error("This story is over: its list is gone from the page");
}

/** Waits for the scroll just made to be drawn. */
const drawn = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/**
 * **Only a group's own line sticks** (R-452): 250 folders, drawn whole, under a pinned block.
 * Scrolled well into Working, Working's own line stands at the top under the pinned block, and
 * its sub-groups' lines ("12 with a chat working", "71 waiting on a pull request") have scrolled
 * away with their rows. The picture is the list scrolled, Working's line stuck.
 */
export const only_a_group_s_own_line_sticks: Story = {
  render: () => <FoldersUnderAPinnedBlock count={250} />,
  play: async ({ canvas }) => {
    const scroller = canvas.getByTestId("scroller");
    const list = canvas.getByRole("grid", { name: "Folders" });
    const pinned = canvas.getByTestId("pinned");
    const working = within(list).getByRole("row", { name: /^Working, \d+$/ });
    const pullRequests = within(list).getByRole("row", { name: /waiting on a pull request$/ });
    const withAChat = within(list).getByRole("row", { name: /with a chat working$/ });
    // Past the pull-request sub-group's line by a few rows: well inside Working.
    scrollPast(scroller, pullRequests, boxOf(pullRequests).height * 6);
    await drawn();
    await waitFor(() => expect(boxOf(working).top).toBeCloseTo(boxOf(pinned).bottom, 0));
    await expect(boxOf(working).top).toBeGreaterThan(boxOf(scroller).top);
    // A sub-group's line is out of sight: above the group's line, under it or the block.
    for (const line of [withAChat, pullRequests])
      await expect(boxOf(line).bottom).toBeLessThanOrEqual(boxOf(working).bottom + 0.5);
  },
};

/**
 * **The same at twice the text** (R-464's stand-in, T3's `atTwiceTheText`): the group's line,
 * grown with its words, still stands under the pinned block, and nothing in sight scrolls
 * sideways or lies over a row.
 */
export const only_a_group_s_own_line_sticks_at_twice_the_text: Story = {
  decorators: [atTwiceTheText],
  render: () => <FoldersUnderAPinnedBlock count={250} />,
  play: async ({ canvas }) => {
    const scroller = canvas.getByTestId("scroller");
    const list = canvas.getByRole("grid", { name: "Folders" });
    const working = within(list).getByRole("row", { name: /^Working, \d+$/ });
    const pullRequests = within(list).getByRole("row", { name: /waiting on a pull request$/ });
    scrollPast(scroller, pullRequests, boxOf(pullRequests).height * 6);
    await drawn();
    await waitFor(() =>
      expect(boxOf(working).top).toBeCloseTo(boxOf(canvas.getByTestId("pinned")).bottom, 0),
    );
    const top = boxOf(working).bottom;
    const bottom = boxOf(canvas.getByTestId("bar")).top;
    expectReadableAtTwiceTheText(
      within(list)
        .getAllByRole("row")
        .filter((row) => row !== working && boxOf(row).top >= top && boxOf(row).bottom <= bottom),
    );
  },
};

/**
 * **Above 250 rows the list tells which group is open** (R-452): 300 folders, drawn in part in
 * their own scroller. Scrolled in a real browser into the third group, Finished, the list has
 * told its caller of each group once as its top reached it, Finished once; scrolled on inside
 * Finished, it tells nothing more; and no group's line sticks, which is the caller's to pin. The
 * picture is the list at its end.
 */
export const above_250_rows_the_list_tells_which_group_is_open: Story = {
  render: () => <FoldersDrawnInPart count={300} />,
  play: async ({ canvas }) => {
    const list = canvas.getByRole("grid", { name: "Folders" });
    const scroller = list;
    const status = canvas.getByRole("status");
    await waitFor(() => expect(within(list).getAllByRole("row").length).toBeGreaterThan(0));
    await expect(within(list).getAllByRole("row").length).toBeLessThan(100);
    // Drawn at its top, it tells of its first group.
    await waitFor(() => expect(status).toHaveTextContent(/^Told: needs$/));
    // Down a quarter of a screen at a time, as a wheel would, until the top is in Finished: 55 or
    // so steps. One that has not got there in twice as many says where it stood, rather than
    // run out of the story's time saying nothing (#10979).
    const stood: string[] = [];
    for (let step = 0; !/finished/.test(status.textContent ?? ""); step++) {
      stillHere(scroller);
      if (step === 110)
        throw new Error(
          `Not in Finished after ${step} steps. ${status.textContent}. Last at: ${stood.slice(-6).join(", ")}`,
        );
      scroller.scrollTop += scroller.clientHeight / 4;
      await drawn();
      await drawn();
      stood.push(`${Math.round(scroller.scrollTop)} of ${scroller.scrollHeight}`);
    }
    await waitFor(() => expect(status).toHaveTextContent(/^Told: needs, working, finished$/));
    // On inside Finished: told nothing more.
    scroller.scrollTop += scroller.clientHeight / 4;
    await drawn();
    await drawn();
    await expect(status).toHaveTextContent(/^Told: needs, working, finished$/);
    for (const line of list.querySelectorAll('[data-part="header"][data-fold]'))
      await expect(getComputedStyle(line).position).not.toBe("sticky");
    // Pictured at the list's end, a place no frame's timing moves.
    scroller.scrollTop = scroller.scrollHeight;
    await drawn();
    await drawn();
  },
};

/** **Waits for the keyboard to be on `row`, then for that row to lie clear of every pinned
 *  part** (`step` says where). */
async function untilOnAndClear(scroller: HTMLElement, row: Element, step: string): Promise<void> {
  await untilFocused(() => row, step);
  let why: unknown;
  try {
    await waitFor(
      () => {
        const under = coveringTheFocus(scroller);
        if (under.length > 0) throw new Error(under.join("; "));
      },
      { interval: 10 },
    );
    return;
  } catch (error) {
    why = error;
  }
  // Said after the step, with what the check last found.
  throw new Error(`${step}: ${why instanceof Error ? why.message : String(why)}`);
}

/** The rows of the list, and the plain row (never a line that folds) nearest its middle, where
 *  one half of a walk ends and the other begins. */
function rowsAndMiddle(grid: HTMLElement): { rows: HTMLElement[]; middle: number } {
  const rows = within(grid).getAllByRole("row");
  let middle = Math.floor(rows.length / 2);
  while (rows[middle].hasAttribute("data-fold")) middle += 1;
  return { rows, middle };
}

/** How many rows either side of a line that folds a walk presses its keys on. */
const AROUND_A_LINE = 3;

/**
 * **The rows a walk from `from` to `to` presses its keys on**: those at its two ends and those
 * around each line that folds, the only places where a row can come under something else than the
 * row before it did (#10979).
 */
function pressedIn(
  rows: readonly HTMLElement[],
  from: number,
  to: number,
): (at: number) => boolean {
  const lines = rows.flatMap((row, at) => (row.hasAttribute("data-fold") ? [at] : []));
  const edges = [from, to, ...lines];
  return (at) => edges.some((edge) => Math.abs(edge - at) <= AROUND_A_LINE);
}

/**
 * **Walks the keyboard from row `from` to row `to`**, the keyboard brought to `from` by Home, by
 * End or by focusing it: one ↓ or ↑ at a time around each edge (`pressedIn`), where the row each
 * key comes to lies clear of the pinned block, of every group's line and of the bar (R-392, WCAG
 * 2.4.11). Over the plain rows between two edges the keyboard is moved row by row with no key and
 * no wait, and scrolled to by React Aria's own `scrollIntoViewport`, which is what a key ends in:
 * the browser's scroll on focus leaves the list elsewhere. So each edge is met where a walk by keys
 * alone meets it, for under half its work.
 */
async function walk(
  scroller: HTMLElement,
  rows: readonly HTMLElement[],
  from: number,
  to: number,
  userEvent: { tab: () => Promise<void>; keyboard: (keys: string) => Promise<void> },
): Promise<void> {
  // Where the keyboard went, in order, so a walk that fails says how it got where it is.
  const went: string[] = [];
  const heard = (event: FocusEvent) => {
    const row = (event.target as Element | null)?.closest?.('[role="row"]');
    went.push(row?.textContent?.slice(0, 40) ?? "not a row");
  };
  document.addEventListener("focusin", heard);
  const pressed = pressedIn(rows, from, to);
  const grid = rows[0].closest<HTMLElement>('[role="grid"]') ?? undefined;
  let why: unknown;
  try {
    await userEvent.tab();
    if (from === 0) await userEvent.keyboard("{Home}");
    else if (from === rows.length - 1) await userEvent.keyboard("{End}");
    // The keyboard put on the row itself, with no pointer left over the list as it scrolls.
    else rows[from].focus();
    // Where the walk starts: brought there by focusing it, perhaps, not by a key, so only on it.
    await untilFocused(() => rows[from], `Focus: on row ${from + 1}`);
    const step = to > from ? 1 : -1;
    for (let at = from + step; at !== to + step; at += step) {
      stillHere(scroller);
      if (!pressed(at)) {
        rows[at].focus({ preventScroll: true });
        scrollIntoViewport(rows[at], { containingElement: grid });
        continue;
      }
      went.push(step > 0 ? "↓" : "↑");
      await userEvent.keyboard(step > 0 ? "{ArrowDown}" : "{ArrowUp}");
      await untilOnAndClear(scroller, rows[at], `Focus: ${step > 0 ? "↓" : "↑"} to row ${at + 1}`);
    }
    return;
  } catch (error) {
    why = error;
  } finally {
    document.removeEventListener("focusin", heard);
  }
  throw new Error(
    `${why instanceof Error ? why.message : String(why)} (the keyboard went: ${went.slice(-8).join(" → ")})`,
  );
}

/**
 * **Stands the list with `row` at its middle**, for the picture of a walk that ends there: where a
 * walk leaves the list depends on which of its scrolls the page had drawn as each key came.
 */
async function pictureTheMiddle(row: HTMLElement): Promise<void> {
  row.scrollIntoView({ block: "center" });
  await drawn();
}

/**
 * **Stands the list at its very top**, for the picture of the walk that ends on its first row: ↑
 * leaves it scrolled by as much as the row needed, its first line stuck on half a pixel, and the
 * line's words then came out a pixel apart from one run to the next (#10979).
 */
async function pictureTheTop(scroller: HTMLElement): Promise<void> {
  scroller.scrollTop = 0;
  await drawn();
}

/**
 * **The focused row is never under the sticky line or the bar** (R-392, WCAG 2.4.11): 168
 * folders under a pinned block, the selection bar up. ↓ from the first row to the middle of the
 * list, key by key at both ends and around each line that folds; the walk goes on in the three
 * stories after it, to the last row and ↑ back. Its picture is the list at its middle.
 */
export const the_focused_row_is_never_under_the_sticky_line_or_the_bar: Story = {
  render: () => <FoldersUnderAPinnedBlock count={168} />,
  play: async ({ canvas, userEvent }) => {
    const { rows, middle } = rowsAndMiddle(canvas.getByRole("grid", { name: "Folders" }));
    await walk(canvas.getByTestId("scroller"), rows, 0, middle, userEvent);
    await pictureTheMiddle(rows[middle]);
  },
};

/** **…on ↓ from the middle of the list to its last row** (R-392). Its picture is the list's end. */
export const the_focused_row_is_never_under_the_sticky_line_or_the_bar_down_to_the_last: Story = {
  render: () => <FoldersUnderAPinnedBlock count={168} />,
  play: async ({ canvas, userEvent }) => {
    const { rows, middle } = rowsAndMiddle(canvas.getByRole("grid", { name: "Folders" }));
    await walk(canvas.getByTestId("scroller"), rows, middle, rows.length - 1, userEvent);
  },
};

/** **…and ↑ back from the last row to the middle** (R-392). Its picture is the list's middle. */
export const the_focused_row_is_never_under_the_sticky_line_or_the_bar_up_from_the_last: Story = {
  render: () => <FoldersUnderAPinnedBlock count={168} />,
  play: async ({ canvas, userEvent }) => {
    const { rows, middle } = rowsAndMiddle(canvas.getByRole("grid", { name: "Folders" }));
    await walk(canvas.getByTestId("scroller"), rows, rows.length - 1, middle, userEvent);
    await pictureTheMiddle(rows[middle]);
  },
};

/** **…and ↑ from the middle to the first row** (R-392). Its picture is the list at its top. */
export const the_focused_row_is_never_under_the_sticky_line_or_the_bar_up_to_the_first: Story = {
  render: () => <FoldersUnderAPinnedBlock count={168} />,
  play: async ({ canvas, userEvent }) => {
    const { rows, middle } = rowsAndMiddle(canvas.getByRole("grid", { name: "Folders" }));
    await walk(canvas.getByTestId("scroller"), rows, middle, 0, userEvent);
    await pictureTheTop(canvas.getByTestId("scroller"));
  },
};

/**
 * **No dialog is covered** (R-590, design §12, bug 2): the list scrolled, Working's line stuck,
 * the bar up, and its act opens a family `Dialog`. At each corner of the dialog and at its
 * centre, what is drawn there is the dialog's: no sticky line, pinned block or bar is drawn over
 * any of it. The picture is the page, the dialog over the list.
 */
export const no_dialog_is_covered: Story = {
  parameters: { screenshot: "page" },
  // As wide as the window, so the dialog, at the window's middle, stands over the stuck line.
  render: () => <FoldersUnderAPinnedBlock count={168} inlineSize="calc(100vw - 4rem)" />,
  play: async ({ canvas, userEvent }) => {
    const scroller = canvas.getByTestId("scroller");
    const list = canvas.getByRole("grid", { name: "Folders" });
    const working = within(list).getByRole("row", { name: /^Working, \d+$/ });
    scrollPast(scroller, working, boxOf(working).height * 4);
    await drawn();
    await waitFor(() =>
      expect(boxOf(working).top).toBeCloseTo(boxOf(canvas.getByTestId("pinned")).bottom, 0),
    );
    await userEvent.click(canvas.getByRole("button", { name: "Remove 3…" }));
    const dialog = await within(document.body).findByRole("dialog", { name: "Remove 3 folders?" });
    await waitFor(() => expect(dialog).toBeVisible());
    await expect(list.closest("[inert]"), "the dialog makes the list inert").not.toBeNull();
    // The stuck line crosses the dialog, or the play would ask nothing of it.
    await expect(
      intersect(boxOf(working), boxOf(dialog)),
      "the stuck line stands under part of the dialog",
    ).toBe(true);
    expectDrawnWhole(dialog, "The dialog over the list", [
      canvas.getByTestId("pinned"),
      canvas.getByTestId("bar"),
      ...list.querySelectorAll('[data-part="header"][data-fold]'),
    ]);
    // The probe lifts the modal's inert only while it measures: the list is still behind the
    // dialog after it, and after a probe that throws (the pinned block, under the scrim).
    await expect(list.closest("[inert]"), "the list is inert behind the dialog").not.toBeNull();
    await expect(() =>
      expectDrawnWhole(canvas.getByTestId("pinned"), "The pinned block, under the scrim"),
    ).toThrow(/under/);
    await expect(
      list.closest("[inert]"),
      "the list is still inert after a probe that threw",
    ).not.toBeNull();
  },
};
