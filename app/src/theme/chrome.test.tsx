// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The token test, run on the window's chrome and its dialogs** (DS-1a, #956).
 *
 * `views.test.tsx` holds every view a tab can show to the rendered token check
 * (`complaints.testkit.ts`); this holds the rest of the window to it: the title bar, the three
 * strips, the explorer and its panels, the status line, the palette and the Inbox's Notices, drawn
 * by `App` itself with the core mocked — in each built-in theme, and again with a workspace
 * colour tinting the theme in force. Then every dialog the window has is opened once and checked
 * the same way, in each built-in theme.
 *
 * A dialog is drawn in a portal on `document.body`, outside the container a render hands back,
 * so everything here checks the whole body.
 *
 * **Each dialog is drawn by its own component**, open, with the props the window hands it, rather
 * than reached through the window: that is one press for a dialog that a whole-window path would
 * need a dozen mocked commands to arrive at, and it is the same markup. The three that open from
 * a view (the vault tab's, Push and Land, an extension action that asks first) are opened from
 * their own components the same way. Which files draw a dialog is read from the sources, and a
 * test below fails for a file with a dialog that has no way in here.
 */
/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "../App";
import { AboutCharter } from "../About";
import { BrowserDownloads } from "../BrowserDownloads";
import { BuildsItem } from "../BuildSlots";
import { SecretMarks } from "../SecretMarks";
import { ENDS_IT, OUTSIDE } from "../actions";
import { TitleBarSwitch, type SwitchDoes, type SwitchProject } from "../TitleBarSwitch";
import { workspaceMade } from "../actionResult";
import { InboxAlerts } from "../InboxAlerts";
import { NoticeList } from "../Notice";
import { AnswerPanel } from "../AnswerPanel";
import { ApproveExtension } from "../ApproveExtension";
import { ApprovePlane } from "../ApprovePlane";
import { HistoryDialog } from "../ArtifactHistory";
import { ArtifactLinkDialog } from "../ArtifactLinks";
import { LinkAnswer } from "../PaneLinkSurfaces";
import { PaneLinksList } from "../PaneLinksList";
import { OfferAsks } from "../ArtifactOffers";
import { AskPersona } from "../AskPersona";
import { UseSkill } from "../UseSkill";
import type { ChatCard, LandQuestion, PlaneId, StudioSkill, VaultContents } from "../bindings";
import { ClosedChatCardPopover } from "../ClosedChatCard";
import { Button } from "../ui/button/Button";
import { BriefPanel } from "../Brief";
import { LandAsk, PushAsk } from "../ChangeActions";
import { ChatAsk } from "../ChatAsk";
import { ClosingProject } from "../ClosingProject";
import { DeleteVault } from "../DeleteVault";
import { DeleteWorkspace } from "../DeleteWorkspace";
import { Health } from "../Doctor";
import { EndingChat } from "../EndingChat";
import { AskFirst } from "../ExtensionAction";
import { Extensions } from "../Extensions";
import { ForgeCiPermission } from "../ForgeCiPermission";
import { ForgeDeviceSignIn } from "../ForgeDeviceSignIn";
import { HostForge } from "../settings/HostForge";
import { RemoveSigningConfirm } from "../settings/signing";
import { SigningSetupDialog } from "../SigningSetupDialog";
import { ForgeGitLabSignIn } from "../ForgeGitLabSignIn";
import { ForgeTokenSignIn } from "../ForgeTokenSignIn";
import { UseApplication } from "../settings/oneLogin";
import { AddDockerPoolHost } from "../AddDockerPool";
import { ReportConsentDialog, WhatReportsSend } from "../ReportConsent";
import { PrivacyNoticeDialog } from "../PrivacyNotice";
import { AskingDialog, UsageDataRow } from "../UsageDataQuestion";
import { standIn as standInUsageData, standing, TERMS, USAGE_SAMPLE } from "../usageData.testkit";
import { SentReports } from "../settings/SentReports";
import { DeleteMyData } from "../settings/UsageDataRows";
import { startAddingAPool } from "../pools";
import { ReplaceRunner } from "../settings/PoolLimits";
import { PairPhone } from "../settings/PairPhone";
import { RemovePhone } from "../settings/phones";
import { DiscardHeldRunner } from "../settings/DiscardHeldRunner";
import { DiscardFoundConversations, RemoveOlderRunner } from "../settings/OlderRunners";
import { RemovePool } from "../settings/pools";
import { ForgetPoolDialog } from "../poolsetup/ForgetPool";
import { LetRunnerGo } from "../KeptRunnerNotice";
import { RemoveIdentity } from "../AgentIdentityTab";
import { RemoveGitlabAccess } from "../GitLabAccessTab";
import { RemoveProfile } from "../settings/profiles";
import { StopKeepingTaskScreens } from "../settings/taskScreens";
import { SpecimenDialog } from "../specimen/Specimen";
import { LinkWorkItem } from "../LinkWorkItem";
import { DialogEdge } from "../DialogEdges";
import { LiveDialog } from "../LiveDialog";
import { NewBranch } from "../NewBranch";
import { NewPersona } from "../NewPersona";
import { NewProject } from "../NewProject";
import { PublishProject } from "../PublishProject";
import { NewVault } from "../NewVault";
import { SecretValueDialog } from "../SecretValueDialog";
import { AddSourceDialog } from "../SkillSources";
import { NewWorkspace } from "../NewWorkspace";
import { Palette } from "../Palette";
import { PanelList } from "../PanelList";
import { PersonaProfile } from "../PersonaProfile";
import { ArtifactRegenerate } from "../ArtifactRegenerate";
import { MidTurn, QuitWarning, type Ending } from "../QuitWarning";
import { RelaunchAsk } from "../RelaunchAsk";
import { RemoveFromWorkspace } from "../RemoveFromWorkspace";
import { RemovePersona } from "../RemovePersona";
import { RenameChat } from "../RenameChat";
import { RestartWithoutSandbox } from "../RestartWithoutSandbox";
import { PinToWorkspace, UnpinArtifact } from "../PinToWorkspace";
import { ProposedPin } from "../ProposedPin";
import { WorkspaceWriteDialog } from "../WorkspaceWrites";
import { RenameWorkspace } from "../RenameWorkspace";
import { AddVision } from "../AddVision";
import { MergeChangesDialog } from "../MergeChanges";
import { ResumeQuestion } from "../GradeResume";
import { DeprecateDialog, OwnersDialog } from "../SkillPage";
import { NewSkillDialog } from "../NewSkillDialog";
import { DeleteDialog, MoveDialog, RenameDialog } from "../SkillChangeDialogs";
import { ExportDialog } from "../SkillPublish";
import { LeaveQuestion } from "../UnsavedWorkQuestion";
import { SkillCopy } from "../SkillCopy";
import { RequestMerge } from "../SavingMerge";
import { SavingView } from "../SavingView";
import { StartChat } from "../StartChat";
import { ChatsSection } from "../ChatsSection";
import { chatsTree } from "../chatsTree";
import { RenameTab } from "../RenameTab";
import { TaskEndAsk } from "../TaskEnd";
import { PinItem, UpdateItem } from "../Updates";
import { VaultTab } from "../VaultTab";
import { OpenVault } from "../Vaults";
import { AddToAChat } from "../AddToAChat";
import { SkillBudgetChange } from "../SkillBudget";
import { RouterChange } from "../SkillStudioRouting";
import { KeepAsk } from "../ThemeDraftStrip";
import { PieceDiffTab } from "../editor/PieceDiff";
import { UndoTurn } from "../editor/UndoTurn";
import { forgetThisLaunch } from "../regions";
import { complaints } from "./complaints.testkit";
import { MoveIntoReposConfirm } from "../MoveIntoReposConfirm";
import { ShowPhonesAgain } from "../settings/ShowPhonesAgain";
import { BUILT_IN, DEFAULT_THEME, drawIn, drawTint, inForce, tinted } from "./theme";
import { themeInForce } from "./inForce.testkit";
import { aTabForEachChat } from "../laidOut.testkit";
import { findRow, findTree } from "../ui/tree/tree.testkit";
import { RulesIMade } from "../AskRules";
import { ConfirmList } from "../ui/dialog/ConfirmList";
import { ChatActs } from "../phone/ChatActs";
import { Drafts } from "../phone/drafts";
import { PhoneSettings } from "../phone/Settings";
import { PhoneInbox } from "../phone/Inbox";
import { INSTALL, NESTED, sampleHome, withAsks } from "../phone/sample";
import { ChatTasks } from "../phone/Tasks";
import type { PhoneUsageData } from "../phone/usageData";
import { ON, UNASKED } from "../phone/usageData.testkit";
import { UsageDataPage } from "../phone/UsageDataPage";
import { UsageDataQuestion } from "../phone/UsageDataQuestion";

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1}>
      session {session}
    </div>
  ),
}));

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;

const CHAT = {
  session: 4,
  name: "claude 4",
  cwd: `${ALPHA}/svc`,
  harness: "claude",
  in_front: true,
  resumed: null,
  fresh: null,
  profile: "claude",
  persona: null,
  unreported: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
};

/** A task chat 4 dispatched, with no tab of its own. */
const TASK = {
  ...CHAT,
  session: 6,
  name: "devops 6",
  in_front: false,
  persona: "devops",
  label: "talk",
  from: {
    chat: 4,
    name: "claude 4",
    workspace: "alpha",
    task: true,
    tab: false,
    reported: false,
    unreported: false,
  },
};

const workspace = (name: string, colour: string | null, chats: unknown[] = []) => ({
  name,
  path: `${PLANE}/workspaces/${name}`,
  vision: "Ship the thing",
  todos: [],
  chats,
  colour,
});

/**
 * The core, for a window with one project: alpha (in `colour`, or none) with a repo, a chat in a
 * tab and a task it dispatched, and beta beside it. The project draws `theme` everywhere.
 */
function core(theme: string, colour: string | null) {
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "plane_at_launch":
          return { plane: PLANE, from: PLANE, why: null };
        case "plane_pins":
          return { project: false, workspaces: ["alpha", "beta"], missing: [] };
        case "opened_chats":
          return [CHAT];
        // The chat's tab, as the stored layout keeps it (#4758).
        case "reopened_layout":
          return aTabForEachChat([CHAT], () => "alpha");
        case "plane_sidebar":
          return {
            root: PLANE,
            personas: ["steward", "devops"],
            persona: "steward",
            unfiled: [],
            workspaces: [workspace("alpha", colour, [CHAT, TASK]), workspace("beta", null)],
          };
        case "theme_in_force":
          return themeInForce(args);
        case "project_theme_drawn":
          return theme;
        // No artifact is pinned: the real core answers a list, never nothing.
        case "artifact_pins":
          return [];
        case "workspace_panels":
          return {
            workspace: a.workspace,
            repos: ["svc"],
            paths: { svc: `${ALPHA}/svc` },
            absent: [],
            refused: [],
            todos: [],
            todos_refused: null,
            personas: ["steward", "devops"],
            persona: "steward",
            contributed: [],
          };
        case "workspace_repos":
          return { workspace: a.workspace, repos: [], cache_refused: null };
        case "alerts_everywhere":
          return [
            {
              plane: PLANE,
              alerts: [
                {
                  severity: "warn",
                  subject: "reinit",
                  detail: "1 workspace is behind the current layout: alpha",
                  workspaces: ["alpha"],
                  way: { kind: "fix", id: "workspace-reinit" },
                },
                {
                  severity: "bad",
                  subject: "save",
                  detail: "the project's save is blocked: a conflict",
                  workspaces: [],
                  way: { kind: "saving" },
                },
              ],
              stopped: null,
            },
          ];
        case "worktree_list":
        case "reopened_views":
        case "chat_states":
        case "chats_that_would_not_start":
        case "running_sessions":
        case "owed_restarts":
        case "extension_views":
        case "extension_panels":
        case "extensions_on":
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
});
afterEach(() => {
  cleanup();
  clearMocks();
  drawTint(null);
  drawIn(DEFAULT_THEME);
});

/** The window, its project open and its chat drawn, in `theme`. */
async function windowIn(theme: string, colour: string | null = null) {
  core(theme, colour);
  render(<App />);
  await waitFor(() => expect(inForce()).toBe(BUILT_IN[theme]));
  await screen.findByTestId("pane");
  // The workspace in front, a chip in the title bar (#2916), named by its words alone: the
  // layout alert on it puts a ▲ dot beside it too (#3650), which is drawn and checked here.
  await within(screen.getByTestId("title-bar")).findByRole("button", { name: "alpha" });
}

describe.each(Object.keys(BUILT_IN))("the window's chrome in %s", (theme) => {
  beforeEach(() => drawIn(BUILT_IN[theme]));

  it("draws the title bar, the strips, the explorer and the status line with tokens only", async () => {
    await windowIn(theme);

    expect(complaints(document.body)).toEqual([]);
  });

  it("draws them with tokens only with a workspace colour tinting the theme", async () => {
    await windowIn(theme, "teal");
    await waitFor(() =>
      expect(document.documentElement.style.getPropertyValue("--accent-base")).toBe(
        tinted(BUILT_IN[theme], "teal").values["accent.base"],
      ),
    );

    expect(complaints(document.body)).toEqual([]);
  });

  it("draws the palette with tokens only", async () => {
    await windowIn(theme, "teal");
    await userEvent.keyboard("{Meta>}k{/Meta}");
    await screen.findByRole("dialog");

    expect(complaints(document.body)).toEqual([]);
  });

  it("draws the Inbox's Notices, an alert among them, with tokens only", async () => {
    render(
      <NoticeList>
        <InboxAlerts
          plane={PLANE as unknown as PlaneId}
          reading={{
            at: "read",
            planes: [
              {
                plane: PLANE as unknown as PlaneId,
                stopped: null,
                alerts: [
                  {
                    severity: "bad",
                    subject: "save",
                    detail: "the project's save is blocked: a conflict",
                    workspaces: [],
                    way: { kind: "saving" },
                  },
                ],
              },
            ],
          }}
          machine={[]}
          elsewhere={[]}
          does={{
            openSettings() {},
            openProject() {},
            openSaving() {},
            reread() {},
            openInboxOf() {},
          }}
        />
      </NoticeList>,
    );
    await screen.findByText("the project's save is blocked: a conflict");

    expect(complaints(document.body)).toEqual([]);
  });
});

// ---------------------------------------------------------------------------------------------
// Every dialog, opened once.
// ---------------------------------------------------------------------------------------------

const P = PLANE as unknown as PlaneId;
const nothing = () => {};

/** A finished task's card (#6214), as the palette's finished row opens it. */
const CLOSED_CHAT_CARD: ChatCard = {
  number: 641,
  chat: "01K6W0RKER000000000000000B",
  title: "Signed commits 5607",
  ended: "2026-11-11T11:08:00",
  place: "smart-ide",
  started_by: "steward 4",
  screen_kept: true,
  chat_reopen: null,
  found_by: null,
  task: {
    id: "01K9DISPATCH0000000000000A",
    asker: 0,
    name: "Signed commits 5607",
    chat: null,
    chat_id: null,
    persona: null,
    how: "done",
    outcome: "done",
    folds: true,
    report: "Done.",
    changed: null,
    ended: "2026-11-11T11:08:00",
    place: "smart-ide",
    branch: null,
    reopens: true,
    not_reopened: null,
    did_not_start: false,
    attempts: 0,
    waits: null,
  },
};

/** A chat as the quit warning and the questions that end chats list it. */
const ENDING: Ending = {
  key: "a/4",
  name: "claude 4",
  harness: "claude",
  cwd: `${ALPHA}/svc`,
  workspace: "alpha",
  state: "running",
};

const PROFILES = [
  {
    name: "claude",
    kind: "claude" as const,
    shown: "claude",
    source: "built-in",
    is_default: true,
    ready_to_type: true,
    harness: null,
    sandbox: null,
    approval: null,
  },
];

const VAULT: VaultContents = {
  name: "ops",
  provider: "1password",
  count: 1,
  health: { ok: true, detail: "1 secret in 1Password" },
  secrets: [
    {
      key: "API_TOKEN",
      size: "16–31 bytes",
      updated: "2026-09-24T11:32:17Z",
      link: null,
      linked_by: 0,
      no_seed: false,
    },
  ],
  refused: null,
  identity_unset_elsewhere: [],
  identity: [{ variable: "service-account-token", held: "keyring", kept: true }],
  identity_in_app_env: [],
  left_behind: [],
};

const LAND: LandQuestion = {
  repo: "widget",
  number: 7,
  url: "https://github.com/acme/widget/pull/7",
  head: "6dcb09b5b57875f334f61aebed695e2e4193db5e",
  head_short: "6dcb09b5b578",
  through: "merge",
  forge: "github",
  request: "pull request",
  sigil: "#",
  queue: "merge queue",
  how: "purlis merges it now, at 6dcb09b5b578 and no other.",
  squash: true,
  said: ["checks passed"],
};

/** A project skill, for the dialogs that change one (#3685). */
const SKILL: StudioSkill = {
  name: "deploy",
  source_label: null,
  level: "project",
  label: "project",
  copy_workspace: null,
  local: false,
  grant: "root",
  granted: { to: "root" },
  turned_off: false,
  not_granted: null,
  on: true,
  left_out: null,
  accept: null,
  description: "Ships it.",
  folder: "skills/deploy",
  written: "deploy",
  named: false,
  unchecked: null,
  owner: null,
  switch: null,
  compat: [],
  lint: [],
  hidden: [],
  pinned: false,
  hidden_in: [],
  replaced_in: [],
  archived: false,
  pinned_by: [],
};

/** The core, for the dialogs that read something as they open. Anything else is refused, so a
 *  dialog that reads more draws its refusal, which is a state to check too. */
function dialogCore() {
  mockIPC((cmd) => {
    switch (cmd) {
      // A pinned artifact's Regenerate, whose code changed since it was approved (#5962).
      case "artifact_regenerate_about":
        return {
          has_command: true,
          refused: null,
          standing: "changed",
          code: "/plane/skills/report",
          fingerprint: "ab".repeat(32),
          last_good: null,
        };
      case "signing_state":
        return {
          on: false,
          title: "purlis · studio",
          accounts: [
            {
              kind: "github",
              login: "octocat",
              host: "github.com",
              forge: "GitHub",
              may_add: false,
              verified_as: null,
              verifies: true,
            },
          ],
        };
      case "installed_extensions":
        return {
          extensions: [
            {
              id: "solarized",
              name: "Solarized",
              path: "/home/dev/ext/solarized",
              standing: "trusted",
              refused: null,
              themes_in_force: [],
              theme_trouble: [],
              ask: {
                id: "solarized",
                name: "Solarized",
                path: "/home/dev/ext/solarized",
                declares: [],
                fingerprint: "a".repeat(64),
                first: false,
                runs_as_you: "runs as you do",
                fingerprint_note: "fingerprinted",
                state_note: null,
              },
            },
          ],
          built_in_themes: ["purlis-dark"],
          dropped: [],
          unreadable: null,
        };
      case "skill_routers":
        return [{ id: "relevance", name: "Relevance router" }];
      case "reachable_repos":
        return { repos: [{ name: "svc", path: "acme/svc", description: "" }], trouble: [] };
      case "skill_users":
        return {
          root: true,
          workspaces: ["ops"],
          persona: null,
          personas: ["steward"],
          skills: ["release"],
          pinned_by: [{ at: "workspace", name: "ops" }],
        };
      case "skill_move_needs_grant":
        return false;
      case "forge_device_sign_in_start":
        return {
          flow: 1,
          host: "github.com",
          title: "GitHub",
          user_code: "WDJB-MJHT",
          verification_uri: "https://github.com/login/device",
          expires_in: 900,
          scopes: ["repo", "read:org"],
        };
      case "forge_ci_permission_start":
        return {
          flow: 2,
          host: "github.com",
          title: "GitHub",
          user_code: "CIPM-4321",
          verification_uri: "https://github.com/login/device",
          expires_in: 900,
          scopes: ["repo", "read:org", "workflow"],
        };
      case "forge_ci_permission_wait":
        return new Promise(() => undefined);
      case "forge_device_sign_in_wait":
        // Still waiting for the person: the dialog is drawn with its code up.
        return new Promise(() => undefined);
      case "forge_pkce_sign_in":
        // Still waiting for the browser to come back: the dialog is drawn saying so.
        return new Promise(() => undefined);
      case "vault_open":
        return VAULT;
      case "look_at_save_request":
        return {
          head: "6dcb09b5b57875f334f61aebed695e2e4193db5e",
          merge: {
            state: "red",
            why: "1 check failed: lint",
            checks: [{ name: "lint", url: null }],
            needs: null,
            number: "#12",
            shown: "red - lint",
          },
        };
      case "plane_saving":
        return {
          stage: "committed",
          changed: [],
          ahead: 2,
          pr: null,
          request: "pull request",
          blocked: null,
          branch: "main",
          pushes: true,
          behind: 0,
          pushFailed: null,
          live: [],
          conflicts: [],
          conflictKeys: {},
          notice: null,
          mode: "push",
          modeFrom: "charter.toml",
          journal: [],
        };
      case "workspace_saving":
        return [];
      case "about_charter":
        return {
          version: "0.2.0",
          build: { kind: "release" },
          profile: "release",
          notes: {
            version: "0.2.0",
            date: "2026-10-01",
            markdown:
              "### Added\n\n- **A thing.** It does `this`, and [more](https://example.com).",
          },
        };
      case "workspace_live_preview":
        return {
          live: false,
          files: ["workspaces/alpha/workspace.md"],
          remote: "origin",
          mode: "push",
        };
      case "theme_in_force":
        return { theme: null, complaints: [], follows_system: false };
      case "extension_views":
      case "extension_panels":
        return [];
      // A file's diff with one hunk, whose discard a working chat warns of (#5406).
      case "what_changed":
        return {
          mark: "changed",
          from: null,
          uncommitted: true,
          base: "main",
          diff: {
            kind: "text",
            base: "one\n",
            head: "one\ntwo\n",
            hunks: [{ oldStart: 1, oldLines: 0, newStart: 2, newLines: 1 }],
          },
          stamp: "drawn",
          checks: {
            sets: [],
            onLines: [],
            outside: [],
            elsewhere: [],
            moreOnLines: 0,
            moreOutside: 0,
            moreElsewhere: 0,
            trouble: null,
            faults: [],
          },
          sinceTurnEnded: false,
        };
      case "discard_hunk":
        return { kind: "busy", chats: [{ name: "Fix the parser", state: "is running" }] };
      case "rules_made":
        return [
          {
            id: "rule-1",
            plane: PLANE,
            project: "plane",
            at: 1_800_000_000,
            source: "sandbox-host",
            says: "The sandbox refused api.example.com",
            label: "Allow for me on this machine",
            scope: "project",
            saved: 3,
            undoes: true,
          },
        ];
      default:
        throw new Error(`${cmd} is not answered in this test`);
    }
  });
}

/** One dialog of the window: the file it is in, and how a test opens it. */
type Opened = { name: string; file: string; open: () => Promise<unknown> };

/** Two projects as the title bar's switchers list them (#2916). */
const SWITCHING: SwitchProject[] = [
  {
    plane: "/home/dev/one",
    name: "one",
    waiting: 1,
    workspaces: {
      names: ["alpha", "beta"],
      pins: ["alpha"],
      focused: "alpha",
      waiting: { [OUTSIDE]: 0, alpha: 1, beta: 0 },
    },
  },
  { plane: "/home/dev/two", name: "two", waiting: 0 },
];
const SWITCHED: SwitchDoes = { go: nothing, choose: nothing, pin: nothing, create: nothing };

/** An iPhone that sends its Usage data, as its page holds it. */
const PHONE_USAGE: PhoneUsageData = {
  standing: ON,
  deleted: [],
  answer: () => Promise.resolve(true),
  reread: nothing,
  forgetDeleted: nothing,
};

const DIALOGS: Opened[] = [
  {
    // The families' own files are left out of the glob below, so its entry is its way in (#8118).
    name: "the confirm list (#8118)",
    file: "ui/dialog/ConfirmList.tsx",
    open: async () => {
      const size = {
        state: "known",
        total: 2.4e9,
        measured_at: 1_800_000_000,
        stale: true,
      } as const;
      render(
        <ConfirmList
          title="Put folders away?"
          description="Each folder is removed and its branch is kept, so it can be cut again from the branch."
          act="Put away"
          goes={[
            {
              id: "a",
              name: "Pane links: file-link follow-ups",
              repo: "purlis",
              branch: "kept",
              size,
              changed: true,
            },
            {
              id: "b",
              name: "Narrow windows fold panes to rails",
              repo: "site",
              branch: "deleted",
              size: { state: "not_measured" },
            },
          ]}
          stays={[{ id: "c", name: "Risk on the row", repo: "purlis", reason: "Not finished" }]}
          bytes={2.4e9}
          unmeasured={1}
          onAct={() => Promise.resolve()}
          onClose={nothing}
          returnTo={[]}
        />,
      );
      await screen.findByRole("grid", { name: /^Goes\b/ });
    },
  },
  {
    name: "About",
    file: "About.tsx",
    open: async () => {
      render(<AboutCharter />);
      await userEvent.click(screen.getByTestId("title-about"));
    },
  },
  {
    name: "a browser's secrets filled, in its count's popover (#6937)",
    file: "SecretMarks.tsx",
    open: async () => {
      const filled = (key: string) => ({
        key,
        origin: "https://dash.example.test",
        page: null,
        label: "API key",
        code: false,
      });
      render(<SecretMarks secrets={[filled("dash-api-key"), filled("dash-2fa")]} />);
      await userEvent.click(screen.getByRole("button", { name: "2 secrets" }));
    },
  },
  {
    name: "removing one paired computer from a phone, its confirm (#10101)",
    file: "phone/Settings.tsx",
    open: async () => {
      render(
        <PhoneSettings
          computers={[
            {
              id: "studio",
              name: "Studio Mac",
              address: "192.168.8.23",
              standing: { is: "reached" },
            },
          ]}
          onRemove={nothing}
          onAdd={nothing}
          look="phone"
          onLook={nothing}
        />,
      );
      await userEvent.click(screen.getByRole("button", { name: "Remove pairing…" }));
    },
  },
  {
    name: "stopping a chat from a phone, its confirm (#9912)",
    file: "phone/ChatActs.tsx",
    open: async () => {
      render(
        <ChatActs
          chat={{ chat: "c1", project: "ide", run: "r1", state: "running", turn: "t1" }}
          drafts={new Drafts()}
          reached
          waiting={0}
          act={() => new Promise(() => undefined)}
          unlock={() => new Promise(() => undefined)}
        />,
      );
      await userEvent.click(screen.getByRole("button", { name: "Stop…" }));
    },
  },
  {
    name: "an open chat's tasks on a phone (#9915)",
    file: "phone/Tasks.tsx",
    open: async () => {
      const chat = NESTED.snapshot.chats[0];
      render(<ChatTasks chat={chat} shown={NESTED} onSwitch={nothing} />);
      await userEvent.click(screen.getByRole("button", { name: /^9 tasks/ }));
    },
  },
  {
    name: "what usage data sends, before a phone's answer (#10713)",
    file: "phone/UsageDataQuestion.tsx",
    open: async () => {
      render(<UsageDataQuestion usage={{ ...PHONE_USAGE, standing: UNASKED }} />);
      await userEvent.click(screen.getByRole("button", { name: "See exactly what's sent…" }));
    },
  },
  {
    name: "a phone's ID and where to write to have what it sent deleted (#10714)",
    file: "phone/UsageDataPage.tsx",
    open: async () => {
      const back = { to: "Settings", go: nothing };
      render(<UsageDataPage usage={PHONE_USAGE} back={back} />);
      await userEvent.click(screen.getByRole("button", { name: "Delete my data…" }));
    },
  },
  {
    name: "how long to snooze an ask on a phone (#10102)",
    file: "phone/Inbox.tsx",
    open: async () => {
      const { snapshot } = withAsks([INSTALL]);
      const { act, conversation } = sampleHome();
      render(
        <PhoneInbox
          shown={{ reached: true, snapshot: { ...snapshot, finished: [] } }}
          asks={{ waiting: [INSTALL], snoozed: [] }}
          act={act}
          conversation={conversation}
          onAsk={nothing}
          onChat={nothing}
        />,
      );
      fireEvent.contextMenu(screen.getByRole("row", { name: /^Order page/ }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Snooze…" }));
    },
  },
  {
    name: "a browser's downloads, in its count's popover (#6990)",
    file: "BrowserDownloads.tsx",
    open: async () => {
      render(
        <BrowserDownloads
          downloads={[
            { id: "d1", name: "report.pdf", state: "done", received: 84_000, total: 84_000 },
            { id: "d2", name: "data.csv", state: "going", received: 1_000, total: null },
          ]}
        />,
      );
      await userEvent.click(screen.getByRole("button", { name: "2 downloads" }));
    },
  },
  {
    name: "the status bar's build slots, in its Builds item's popover (#9561)",
    file: "BuildSlots.tsx",
    open: async () => {
      render(
        <BuildsItem
          plane="/home/dev/one"
          slots={{
            slots: 2,
            builds: [
              {
                id: 1,
                chat: 3,
                name: "steward",
                workspace: "ide",
                label: "cargo test",
                standing: "held",
                place: null,
                for_secs: 90,
              },
              {
                id: 2,
                chat: null,
                name: null,
                workspace: null,
                label: "a build",
                standing: "waiting",
                place: 1,
                for_secs: 12,
              },
            ],
          }}
        />,
      );
      await userEvent.click(screen.getByRole("button", { name: /^Builds:/ }));
    },
  },
  {
    name: "the title bar's workspace popover",
    file: "TitleBarSwitch.tsx",
    open: async () => {
      render(
        <TitleBarSwitch projects={SWITCHING} inFront="/home/dev/one" railShown does={SWITCHED} />,
      );
      await userEvent.click(screen.getByRole("button", { name: "All workspaces" }));
    },
  },
  {
    name: "the title bar's two-column switcher",
    file: "TitleBarSwitch.tsx",
    open: async () => {
      render(
        <TitleBarSwitch
          projects={SWITCHING}
          inFront="/home/dev/one"
          railShown={false}
          does={SWITCHED}
        />,
      );
      await userEvent.click(screen.getByTestId("title-project"));
    },
  },
  {
    name: "a title-bar chip's card of notices (#3648)",
    file: "ChipNotices.tsx",
    open: async () =>
      render(
        <TitleBarSwitch
          projects={SWITCHING}
          inFront="/home/dev/one"
          railShown
          does={SWITCHED}
          notices={{
            on: new Map([
              [
                "alpha",
                [
                  {
                    id: 1,
                    kind: "info",
                    said: workspaceMade("alpha", ["✓ Workspace 'alpha' ready (LOCAL)"], {
                      onAddVision: nothing,
                    }),
                  },
                ],
              ],
            ]),
            open: "alpha",
            show: nothing,
            hide: nothing,
            dismiss: nothing,
            onSettings: nothing,
          }}
        />,
      ),
  },
  {
    name: "Answer",
    file: "AnswerPanel.tsx",
    open: async () =>
      render(
        <AnswerPanel
          plane={P}
          of={{ chat: 6, name: "devops 6" }}
          asking={false}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "the extension prompt",
    file: "ApproveExtension.tsx",
    open: async () =>
      render(
        <ApproveExtension
          ask={{
            id: "solarized",
            name: "Solarized",
            path: "/home/dev/ext/solarized",
            declares: ["a theme"],
            fingerprint: "a".repeat(64),
            first: true,
            runs_as_you: "runs as you do",
            fingerprint_note: "fingerprinted",
            state_note: null,
          }}
          onApprove={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "the first-open prompt",
    file: "ApprovePlane.tsx",
    open: async () =>
      render(
        <ApprovePlane
          ask={{
            path: PLANE,
            first: true,
            changes: [],
            contributes: { plugins: [], env: [], starts: [], profiles: [], grants: [], fonts: [] },
          }}
          onApprove={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "Ask a persona",
    file: "AskPersona.tsx",
    open: async () =>
      render(
        <AskPersona
          persona="devops"
          chat="claude 4"
          trouble="devops could not start: no profile"
          readPlaces={() => new Promise(() => {})}
          asking={false}
          onAsk={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "Use skill",
    file: "UseSkill.tsx",
    open: async () =>
      render(
        <UseSkill
          chat="claude 4"
          skills={{
            on: true,
            known: true,
            program: [],
            plugins_off: [],
            own: null,
            skills: [
              {
                source_label: null,
                name: "review",
                level: "project",
                label: "project",
                description: "Reviews a pull request.",
                manual: false,
                takes_arguments: true,
                arguments: ["pr"],
                hint: null,
                hidden: null,
              },
              {
                source_label: null,
                name: "release",
                level: "workspace",
                label: "workspace",
                description: "Cuts a release.",
                manual: true,
                takes_arguments: false,
                arguments: [],
                hint: null,
                hidden: null,
              },
            ],
            budget: {
              skills: 31,
              chars: 6100,
              manual: 1,
              most_skills: 30,
              most_chars: 6000,
              workspace: null,
              hidden: 0,
              still_over: null,
              pinned_by: [],
              pins_together: null,
              drops: null,
              twins: null,
              warns: "both",
            },
            repos: [],
            none_because: null,
            routing: null,
            missing: null,
          }}
          trouble="the chat is in the middle of a turn"
          busy={false}
          onUse={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a task's brief",
    file: "Brief.tsx",
    open: async () =>
      render(<BriefPanel plane={P} of={{ name: "devops 6", chat: 6 }} onClose={nothing} />),
  },
  {
    name: "Push",
    file: "ChangeActions.tsx",
    open: async () =>
      render(<PushAsk plane={P} workspace="alpha" change="tokens" onClose={nothing} />),
  },
  {
    name: "Show phones again",
    file: "settings/ShowPhonesAgain.tsx",
    open: async () =>
      render(
        <ShowPhonesAgain
          held={{
            read: "",
            cause: "",
            from_before: true,
            chats: [{ name: "Docs", project: "website", asks_only: false }],
            projects: [],
            not_open: 0,
            every_project: false,
            older_host: false,
            another_app: false,
          }}
          onCancel={nothing}
          onShow={nothing}
        />,
      ),
  },
  {
    name: "Move into repos/",
    file: "MoveIntoReposConfirm.tsx",
    open: async () =>
      render(
        <MoveIntoReposConfirm
          plans={[
            {
              workspace: "alpha",
              repos: ["api"],
              unresumable: ["In the clone"],
              open: [],
              finishing: [],
            },
            {
              workspace: "beta",
              repos: ["web"],
              unresumable: [],
              open: ["steward 2"],
              finishing: [],
            },
          ]}
          onCancel={nothing}
          onMove={nothing}
        />,
      ),
  },
  {
    name: "Land",
    file: "ChangeActions.tsx",
    open: async () =>
      render(
        <LandAsk plane={P} workspace="alpha" change="tokens" question={LAND} onClose={nothing} />,
      ),
  },
  {
    name: "a chat's question",
    file: "ChatAsk.tsx",
    open: async () =>
      render(
        <ChatAsk
          title="Approve claude's profile"
          says="claude 4 starts with this command."
          answer="Approve"
          warns="claude 4 is in the middle of a turn."
          trouble="The profile changed since it was shown."
          busy={false}
          onAnswer={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "closing a project",
    file: "ClosingProject.tsx",
    open: async () =>
      render(
        <ClosingProject name="plane" chats={[ENDING]} heard onClose={nothing} onCancel={nothing} />,
      ),
  },
  {
    name: "deleting a vault",
    file: "DeleteVault.tsx",
    open: async () =>
      render(
        <DeleteVault
          vault="ops"
          unreadable="ops could not be read"
          trouble="ops is in use"
          deleting={false}
          onDelete={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "deleting a workspace",
    file: "DeleteWorkspace.tsx",
    open: async () =>
      render(
        <DeleteWorkspace
          workspace="alpha"
          atRisk={[]}
          deleting={false}
          onDelete={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "the doctor",
    file: "Doctor.tsx",
    open: async () => {
      render(
        <Health
          doctor={{
            running: false,
            run: nothing,
            report: {
              rows: [
                {
                  name: "git",
                  status: "ok",
                  detail: "found",
                  hint: "install git",
                  checked: true,
                  settings: null,
                  fix: null,
                },
                {
                  name: "charter.toml",
                  status: "warn",
                  detail: "plane.mod in charter.toml is not read",
                  hint: "Fix or remove it",
                  checked: true,
                  settings: "project.saving",
                  fix: null,
                },
                {
                  name: "tmux",
                  status: "fail",
                  detail: "not found",
                  hint: "install tmux",
                  checked: true,
                  settings: null,
                  fix: null,
                },
              ],
              app_rows: [],
              full: false,
              path: "/usr/bin:/bin",
            },
          }}
          onOpenSettings={nothing}
        />,
      );
      await userEvent.click(screen.getByTestId("status-doctor"));
    },
  },
  {
    name: "who draws a theme draft once it is kept",
    file: "ThemeDraftStrip.tsx",
    open: async () =>
      render(
        <KeepAsk
          plane={"/home/dev/plane" as PlaneId}
          folder="dusk"
          workspace="alpha"
          keptTo="project"
          onDone={nothing}
        />,
      ),
  },
  {
    name: "the question before a chat ends",
    file: "EndingChat.tsx",
    open: async () =>
      render(
        <EndingChat
          offer={{
            id: "chat.end:4",
            title: "End chat claude 4…",
            available: true,
            reason: "",
            does: { verb: "endChat", session: 4 },
            note: ENDS_IT,
          }}
          smart={{ available: true, why: null, close_first: false }}
          running={["devops 6"]}
          closing={["steward 2"]}
          ownTabs={1}
          drafts={[
            {
              folder: "dusk",
              kept_to: "project",
              workspace: "alpha",
              replaces: true,
              changed: false,
            },
          ]}
          onEnd={() => undefined}
          onSmartClose={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "an extension action that asks first",
    file: "ExtensionAction.tsx",
    open: async () =>
      render(
        <AskFirst
          extension="persona-statistics"
          action={{ id: "drop", title: "Drop…", asks_first: true, deletes: true }}
          onRun={async () => ({ refused: "persona-statistics refused: busy" })}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "the extensions",
    file: "Extensions.tsx",
    open: async () => {
      render(<Extensions onClose={nothing} />);
      await screen.findByRole("button", { name: "Review" });
    },
  },
  {
    name: "the GitHub browser sign-in, showing its code",
    file: "ForgeDeviceSignIn.tsx",
    open: async () => {
      render(<ForgeDeviceSignIn onSignedIn={nothing} onCancel={nothing} />);
      await screen.findByText("WDJB-MJHT");
    },
  },
  {
    name: "Allow CI files, showing its code",
    file: "ForgeCiPermission.tsx",
    open: async () => {
      render(
        <ForgeCiPermission
          accountId="acct"
          login="octocat"
          host="github.com"
          onDone={nothing}
          onCancel={nothing}
        />,
      );
      await screen.findByText("CIPM-4321");
    },
  },
  {
    name: "Remove signing's confirmation",
    file: "settings/signing.tsx",
    open: async () => {
      render(
        <RemoveSigningConfirm
          accounts={[{ kind: "github", host: "github.com", login: "octocat", forge: "GitHub" }]}
          onClose={nothing}
          onRemove={nothing}
        />,
      );
      await screen.findByText(/Commits already signed stay/);
    },
  },
  {
    name: "Set up signing, at its first step",
    file: "SigningSetupDialog.tsx",
    open: async () => {
      render(<SigningSetupDialog onClose={nothing} />);
      await screen.findByText(/macOS will ask next/);
    },
  },
  {
    name: "the GitLab browser sign-in, waiting for the browser",
    file: "ForgeGitLabSignIn.tsx",
    open: async () => {
      render(<ForgeGitLabSignIn onSignedIn={nothing} onCancel={nothing} />);
      await screen.findByText(/Waiting for your browser/);
    },
  },
  {
    name: "replacing a pool's runner",
    file: "settings/PoolLimits.tsx",
    open: async () =>
      render(<ReplaceRunner pool="builds" onCancel={nothing} onReplace={nothing} />),
  },
  {
    name: "turning keeping task screens off",
    file: "settings/taskScreens.tsx",
    open: async () =>
      render(<StopKeepingTaskScreens kept={3} onDelete={nothing} onCancel={nothing} />),
  },
  {
    name: "removing a paired phone (#9759)",
    file: "settings/phones.tsx",
    open: async () =>
      render(
        <RemovePhone
          phone={{
            device: "01JB2Z3V5K7M9P1R3T5W7Y9A2A",
            name: "Sam's iPhone",
            paired_at: 1_797_000_000,
            last_seen: null,
            linked: false,
            approves: null,
            waiting_key: null,
          }}
          onCancel={nothing}
          onRemove={nothing}
        />,
      ),
  },
  {
    name: "pairing a phone, at its code (#9760)",
    file: "settings/PairPhone.tsx",
    open: async () => {
      mockIPC((cmd) =>
        cmd === "pair_phone"
          ? "PURLIS-PAIR-1:a code no computer made"
          : cmd === "phones_shown"
            ? {
                phones: [],
                route: null,
                pairing: { seconds_left: 120, used: false, waiting: null, tried: 0, ended: null },
              }
            : null,
      );
      render(<PairPhone onClose={nothing} />);
      await screen.findByRole("img", { name: "Pairing code to scan with your phone" });
    },
  },
  {
    name: "removing a Docker pool",
    file: "settings/pools.tsx",
    open: async () => render(<RemovePool name="builds" onRemove={nothing} onCancel={nothing} />),
  },
  {
    name: "forgetting a pool in Pool setup, where the machine answers (#7191)",
    file: "poolsetup/ForgetPool.tsx",
    open: async () =>
      render(
        <ForgetPoolDialog
          pool="builds"
          where="lab"
          canRemove
          onForget={nothing}
          onRemove={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "discarding a held runner's conversations",
    file: "settings/DiscardHeldRunner.tsx",
    open: async () =>
      render(
        <DiscardHeldRunner name="builds-old" ask="first" onGoOn={nothing} onCancel={nothing} />,
      ),
  },
  {
    name: "removing an older runner by hand (#10184)",
    file: "settings/OlderRunners.tsx",
    open: async () =>
      render(
        <RemoveOlderRunner
          pool="builds"
          older={{
            runner: "builds-old",
            standing: { state: "draining", chats: 0 },
            left: ["a stash in alpha"],
          }}
          onGo={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "removing an older runner whose home holds conversations, asked again (#10184)",
    file: "settings/OlderRunners.tsx",
    open: async () =>
      render(
        <DiscardFoundConversations
          runner="builds-old"
          work={false}
          unread={null}
          onGo={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "discarding a held runner's conversations, asked again",
    file: "settings/DiscardHeldRunner.tsx",
    open: async () =>
      render(
        <DiscardHeldRunner name="builds-old" ask="again" onGoOn={nothing} onCancel={nothing} />,
      ),
  },
  {
    name: "giving a machine without Docker a forge token (#10267)",
    file: "settings/HostForge.tsx",
    open: () => hostForge("Give a token: gitlab.com"),
  },
  {
    name: "revoking the forge token of a machine without Docker (#10267)",
    file: "settings/HostForge.tsx",
    open: () => hostForge("Revoke token: github.com"),
  },
  {
    name: "letting an older runner go with the work it holds",
    file: "KeptRunnerNotice.tsx",
    open: async () =>
      render(
        <LetRunnerGo
          runner="builds-old"
          pool="builds"
          left={["the project's own repository on the runner holds 1 stashed change"]}
          onGo={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "removing an agent identity",
    file: "AgentIdentityTab.tsx",
    open: async () =>
      render(<RemoveIdentity host="github.com" onClose={nothing} onRemove={nothing} />),
  },
  {
    name: "removing GitLab access",
    file: "GitLabAccessTab.tsx",
    open: async () =>
      render(<RemoveGitlabAccess host="gitlab.example.com" onClose={nothing} onRemove={nothing} />),
  },
  {
    name: "adding a pool",
    file: "AddDockerPool.tsx",
    open: async () => {
      startAddingAPool();
      render(<AddDockerPoolHost />);
      await screen.findByRole("dialog", { name: "Add a pool" });
    },
  },
  {
    name: "the first-run question about reports",
    file: "ReportConsent.tsx",
    open: async () => render(<ReportConsentDialog onSave={nothing} onNotNow={nothing} />),
  },
  {
    name: "what a report sends",
    file: "ReportConsent.tsx",
    open: async () => {
      render(<WhatReportsSend ids={{ id: "what", labelledBy: "what-label" }} />);
      fireEvent.click(screen.getByRole("button", { name: "See exactly what's sent…" }));
      await screen.findByRole("dialog", { name: "What a report sends" });
    },
  },
  {
    name: "the bytes of a report this machine sent",
    file: "settings/SentReports.tsx",
    open: async () => {
      mockIPC((cmd) =>
        cmd === "reports_sent"
          ? [
              {
                at: "2026-11-08T03:19:00Z",
                title: "purlis panicked at src/plane.rs:12:5",
                to: "intake",
                address: "purlis's report service, event 9f1c",
                bytes: '{"level":"fatal"}\n',
              },
            ]
          : null,
      );
      render(<SentReports ids={{ id: "sent", labelledBy: "sent-label" }} />);
      fireEvent.click(await screen.findByRole("row", { name: /purlis panicked/ }));
      await screen.findByRole("dialog", { name: "purlis panicked at src/plane.rs:12:5" });
    },
  },
  {
    name: "what a request to delete usage data needs",
    file: "settings/UsageDataRows.tsx",
    open: async () => {
      standInUsageData({ usage: standing("yes") });
      render(<DeleteMyData ids={{ id: "delete", labelledBy: "delete-label" }} />);
      const button = screen.getByRole("button", { name: "Delete my data…" });
      await waitFor(() => expect(button).toBeEnabled());
      fireEvent.click(button);
      await screen.findByRole("dialog", { name: "Delete my data" });
    },
  },
  {
    name: "the forge token sign-in",
    file: "ForgeTokenSignIn.tsx",
    open: async () => render(<ForgeTokenSignIn onSignedIn={nothing} onCancel={nothing} />),
  },
  {
    name: "using an owner's application",
    file: "settings/oneLogin.tsx",
    open: async () => render(<UseApplication onPinned={nothing} onCancel={nothing} />),
  },
  {
    name: "removing a profile",
    file: "settings/profiles.tsx",
    open: async () =>
      render(
        <RemoveProfile
          removal={{
            name: "work",
            adopted: false,
            folder: "/data/profiles/work",
            conversations: ["config/projects/-a/one.jsonl"],
            says: "Removing the profile 'work' deletes its folder, with its one conversation.",
          }}
          onRemove={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "linking a work item",
    file: "LinkWorkItem.tsx",
    open: async () =>
      render(
        <LinkWorkItem
          chat="claude 4"
          linked="#12"
          trouble="#99 is not a work item of this project"
          linking={false}
          onLink={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "making a workspace live",
    file: "LiveDialog.tsx",
    open: async () =>
      render(<LiveDialog plane={P} workspace="alpha" onClose={nothing} onDone={nothing} />),
  },
  {
    name: "a new branch",
    file: "NewBranch.tsx",
    open: async () =>
      render(
        <NewBranch
          repo="svc"
          trouble="fix-it already exists"
          making={false}
          onCut={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a new persona",
    file: "NewPersona.tsx",
    open: async () =>
      render(
        <NewPersona
          plane={PLANE}
          trouble="devops already exists"
          making={false}
          onCreate={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a new project",
    file: "NewProject.tsx",
    open: async () => {
      render(
        <NewProject
          trouble="the folder is not empty"
          making={false}
          onCreate={nothing}
          onOpenRepo={nothing}
          opening={false}
          onCancel={nothing}
        />,
      );
      await userEvent.click(screen.getByText("Advanced"));
    },
  },
  {
    name: "publishing a project that lives only here",
    file: "PublishProject.tsx",
    open: async () =>
      render(<PublishProject plane={PLANE} suggested="notebook" onClose={nothing} />),
  },
  {
    name: "add a skill source",
    file: "SkillSources.tsx",
    open: async () => {
      render(<AddSourceDialog plane={PLANE} busy={false} onCancel={nothing} onAdd={nothing} />);
    },
  },
  {
    name: "a new secret for a field that names a vault entry",
    file: "SecretValueDialog.tsx",
    open: async () => {
      render(
        <SecretValueDialog
          title="New secret"
          doing="Add secret"
          vaults={["ops", "team"]}
          onWrite={() => Promise.resolve(undefined)}
          onCancel={nothing}
        />,
      );
    },
  },
  {
    name: "a new vault",
    file: "NewVault.tsx",
    open: async () => {
      render(
        <NewVault
          plane={PLANE}
          trouble="ops already exists"
          making={false}
          onCreate={nothing}
          onMade={nothing}
          onCancel={nothing}
        />,
      );
      await userEvent.click(screen.getByRole("radio", { name: "1Password" }));
    },
  },
  {
    name: "a new workspace",
    file: "NewWorkspace.tsx",
    open: async () => {
      render(
        <NewWorkspace
          plane="plane"
          planeId={P}
          trouble="alpha already exists"
          making={false}
          onCreate={nothing}
          onCancel={nothing}
        />,
      );
      await userEvent.type(screen.getByLabelText("Name"), "svc");
      await screen.findByRole("checkbox", { name: "svc" });
    },
  },
  {
    name: "the palette",
    file: "Palette.tsx",
    open: async () => {
      render(<Palette offers={[]} onRun={() => ({ ok: true }) as const} />);
      await userEvent.keyboard("{F2}");
    },
  },
  {
    name: "a closed chat's card (#6214)",
    file: "ClosedChatCard.tsx",
    open: async () => {
      function Card() {
        const row = useRef<HTMLButtonElement>(null);
        const [open, setOpen] = useState(false);
        return (
          <>
            <Button ref={row} onPress={() => setOpen(true)}>
              Finished chat
            </Button>
            <ClosedChatCardPopover
              card={CLOSED_CHAT_CARD}
              triggerRef={row}
              isOpen={open}
              onOpenChange={setOpen}
              onRead={nothing}
              onReopen={nothing}
            />
          </>
        );
      }
      render(<Card />);
      await userEvent.click(screen.getByRole("button", { name: "Finished chat" }));
      await screen.findByRole("dialog", { name: /Signed commits/ });
    },
  },
  {
    name: "a list row's card",
    file: "PanelList.tsx",
    open: async () => {
      function List() {
        const [open, setOpen] = useState<string>();
        return (
          <PanelList
            rows={[
              {
                key: "a",
                text: "Review the rollout plan",
                note: "2026-09-20",
                mark: "todo",
                tone: "trouble",
                detail: { kind: "text", text: "The whole of the rollout plan." },
                runs: null,
                actions: [],
              },
            ]}
            empty={{ headline: "Nothing here", body: null, offer: null }}
            label="Todos"
            testid="list"
            open={open}
            onOpen={setOpen}
          />
        );
      }
      render(<List />);
      await userEvent.click(screen.getByRole("row", { name: /Review the rollout plan/ }));
    },
  },
  {
    name: "a persona's profile",
    file: "PersonaProfile.tsx",
    open: async () =>
      render(
        <PersonaProfile
          persona="devops"
          unreadable="devops.md could not be read"
          trouble="the profile is not one of the project's"
          saving={false}
          onSave={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "Regenerate asking before it runs code that changed",
    file: "ArtifactRegenerate.tsx",
    open: async () => {
      render(<ArtifactRegenerate plane="p" workspace="alpha" folder="board" name="Board" />);
      await userEvent.click(await screen.findByRole("button", { name: "Regenerate" }));
    },
  },
  {
    name: "an artifact's history, its versions read (#5966)",
    file: "ArtifactHistory.tsx",
    open: async () => {
      mockIPC((cmd) =>
        cmd === "artifact_history"
          ? {
              kept_most: 20,
              versions: [
                {
                  id: "data:001700004000-00",
                  at: "2026-11-09 10:00 UTC",
                  kind: "regenerated",
                  by: null,
                  said: null,
                },
              ],
            }
          : null,
      );
      render(
        <HistoryDialog
          plane="p"
          workspace="alpha"
          folder="board"
          name="Board"
          onClose={nothing}
          onAsOf={nothing}
        />,
      );
      await screen.findByText(/purlis keeps the data of your last 20 Regenerates/);
    },
  },
  {
    name: "a chat's proposed pin that cannot be made (#5963)",
    file: "ProposedPin.tsx",
    open: async () => {
      mockIPC((cmd) => {
        if (cmd === "proposed_pin") throw "that proposal was answered already";
        return null;
      });
      render(<ProposedPin plane="/x/acme" id={4} onClose={nothing} />);
      await screen.findByRole("alertdialog", { name: "This pin cannot be made" });
    },
  },
  {
    name: "a pane's link, refused",
    file: "PaneLinkSurfaces.tsx",
    open: async () =>
      render(
        <LinkAnswer
          answering={{
            answer: {
              answer: "refused",
              reason: "purlis will not open an address that carries a name or a password",
            },
            candidate: { kind: "url", text: "https://purlis.dev/account" },
            place: { left: 0, top: 0, width: 0, height: 0 },
          }}
          onClose={nothing}
          onConfirm={nothing}
        />,
      ),
  },
  {
    name: "a pane's link, asked about",
    file: "PaneLinkSurfaces.tsx",
    open: async () =>
      render(
        <LinkAnswer
          answering={{
            answer: {
              answer: "ask",
              reason: "its text names another address",
              shown: "docs.purlis.dev/setup",
              target: "https://purlis-setup.example.net/s",
              token: "a-one-use-token",
              about: { about: "link" },
            },
            candidate: { kind: "url", text: "docs.purlis.dev/setup" },
            place: { left: 0, top: 0, width: 0, height: 0 },
          }}
          onClose={nothing}
          onConfirm={nothing}
        />,
      ),
  },
  {
    name: "a pane's links, listed (#6220)",
    file: "PaneLinksList.tsx",
    open: async () =>
      render(
        <PaneLinksList
          links={[
            {
              candidate: { kind: "url", text: "https://purlis.dev/setup" },
              place: { left: 0, top: 0, width: 0, height: 0 },
              seen: {
                kind: "url",
                target: "https://purlis.dev/setup",
                shown: "https://purlis.dev/setup",
                does: { does: "opens", into: "browser" },
                chat: null,
              },
            },
            {
              candidate: { kind: "url", text: "ftp://purlis.dev/old" },
              place: { left: 0, top: 0, width: 0, height: 0 },
              seen: {
                kind: "url",
                target: "ftp://purlis.dev/old",
                shown: "ftp://purlis.dev/old",
                does: { does: "refused", reason: "purlis opens only http and https addresses" },
                chat: null,
              },
            },
          ]}
          onPick={nothing}
          onCopy={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "an artifact's link, asked about",
    file: "ArtifactLinks.tsx",
    open: async () =>
      render(
        <ArtifactLinkDialog
          link={{
            label: "artifact-1",
            url: "https://github.com/purlis/purlis/issues",
            host: "github.com",
            refused: null,
          }}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "an artifact's link, refused",
    file: "ArtifactLinks.tsx",
    open: async () =>
      render(
        <ArtifactLinkDialog
          link={{
            label: "artifact-1",
            url: null,
            host: null,
            refused:
              "purlis opens only https links from an artifact, so it will not open this file: link",
          }}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "a delete an artifact's page offered, asking first",
    file: "ArtifactOffers.tsx",
    open: async () =>
      render(
        <OfferAsks
          offer={{
            id: "todo.delete:old-one",
            title: "Delete done todo Old one",
            available: true,
            reason: "",
            does: { verb: "forgetDoneTodo", workspace: "alpha", slug: "old-one" },
            note: "Deletes it from alpha's done todos with nothing journalled. There is no undo.",
          }}
          answer="Delete"
          name="Todo board"
          onAnswer={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "the quit warning",
    file: "QuitWarning.tsx",
    open: async () => render(<QuitWarning chats={[ENDING]} onQuit={nothing} onCancel={nothing} />),
  },
  {
    name: "the ask about a chat mid-turn",
    file: "QuitWarning.tsx",
    open: async () => render(<MidTurn chats={[ENDING]} onWait={nothing} onRestart={nothing} />),
  },
  {
    name: "what stands in for a dialog that could not be drawn",
    file: "DialogEdges.tsx",
    open: async () => {
      // React says the error it caught on the console, by design.
      const said = vi.spyOn(console, "error").mockImplementation(() => undefined);
      const Broken = () => {
        throw new Error("the dialog broke");
      };
      render(
        <DialogEdge onClose={nothing}>
          <Broken />
        </DialogEdge>,
      );
      said.mockRestore();
    },
  },
  {
    name: "the question a relaunch asks",
    file: "RelaunchAsk.tsx",
    open: async () =>
      render(
        <RelaunchAsk
          question={{ projects: [{ plane: PLANE, chats: 2, views: 1 }], after_update: true }}
          nameOf={() => "plane"}
          onAnswer={nothing}
        />,
      ),
  },
  {
    name: "removing a repo from a workspace",
    file: "RemoveFromWorkspace.tsx",
    open: async () =>
      render(
        <RemoveFromWorkspace
          plane={P}
          workspace="alpha"
          repo="svc"
          onClose={nothing}
          onDone={nothing}
        />,
      ),
  },
  {
    name: "removing a persona",
    file: "RemovePersona.tsx",
    open: async () =>
      render(
        <RemovePersona
          persona="devops"
          trouble="devops has chats open"
          deleting={false}
          onDelete={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "pinning a page to a LOCAL workspace, refused (#5953)",
    file: "PinToWorkspace.tsx",
    open: async () =>
      render(
        <PinToWorkspace
          project="acme"
          workspace="alpha"
          ask={{
            live: false,
            folder: "report",
            copied: true,
            name: "Weekly report",
            icon: "chart",
            pinned: false,
          }}
          pinning={false}
          trouble="there is already a folder 'report' in artifacts/; choose another name"
          onPin={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "unpinning an artifact from a LIVE workspace (#5953)",
    file: "PinToWorkspace.tsx",
    open: async () =>
      render(
        <UnpinArtifact
          project="acme"
          workspace="alpha"
          pin={{
            id: "id-release",
            folder: "release",
            name: "Release",
            icon: "rocket",
            missing: null,
            live: true,
            too_large: null,
            fresh: null,
          }}
          live
          unpinning={false}
          onUnpin={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "renaming a chat with no tab of its own (#4753)",
    file: "RenameChat.tsx",
    open: async () =>
      render(
        <RenameChat
          name="qa 9"
          trouble="That name is too long."
          renaming={false}
          onRename={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "restarting a chat without the sandbox (#7612)",
    file: "RestartWithoutSandbox.tsx",
    open: async () =>
      render(
        <RestartWithoutSandbox
          plane="/home/dev/plane"
          session={4}
          name="qa 9"
          onRestarted={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "deleting the person's own workspace file, which a chat is writing (#5376)",
    file: "WorkspaceWrites.tsx",
    open: async () =>
      render(
        <WorkspaceWriteDialog
          asking={{
            does: {
              verb: "trashWorkspaceEntry",
              at: { workspace: "alpha", repo: "", piece: null, path: "notes/plan.md" },
              folder: false,
              touchedBy: ["steward 3"],
            },
            busy: false,
            trouble:
              "purlis did not delete 'notes/plan.md': the system would not put it in the Trash.",
          }}
          onName={nothing}
          onGoOn={nothing}
          onTrash={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "renaming a workspace",
    file: "RenameWorkspace.tsx",
    open: async () =>
      render(
        <RenameWorkspace
          workspace="alpha"
          startsFresh="claude 4 starts a fresh conversation after the rename."
          trouble="beta already exists"
          renaming={false}
          onRename={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "resuming a stopped grade, from its scorecard (#5718)",
    file: "GradeResume.tsx",
    open: async () =>
      render(
        <ResumeQuestion
          plane={PLANE}
          plan={{
            grade: "01STOPPED",
            skill: "deploy",
            ended: "Stopped at the token cap",
            refused: null,
            waits_until: null,
            left: 14,
            tokens_left: 40000,
            usd_left: 0.3,
            token_cap: 200000,
            cap_set_here: true,
            limit_usd: 1.5,
            earlier_tokens: 240000,
            earlier_usd: 1.71,
            profile: "work",
            model: "sonnet",
            consent: "be5ume",
            running: null,
          }}
          onClose={nothing}
          onResumed={nothing}
        />,
      ),
  },
  {
    name: "deprecating a skill, from its page's menu (#3682)",
    file: "SkillPage.tsx",
    open: async () =>
      render(
        <DeprecateDialog name="deploy" busy={false} onClose={nothing} onDeprecate={nothing} />,
      ),
  },
  {
    name: "leaving a view's unsaved work (#3683, #3929)",
    file: "UnsavedWorkQuestion.tsx",
    open: async () =>
      render(
        <LeaveQuestion
          names={["deploy"]}
          blocked={false}
          busy={false}
          onKeep={nothing}
          onDiscard={nothing}
          onSave={nothing}
        />,
      ),
  },
  {
    name: "naming who looks after a skill, from its page (#3682)",
    file: "SkillPage.tsx",
    open: async () =>
      render(
        <OwnersDialog
          name="deploy"
          owners={["alice"]}
          busy={false}
          onClose={nothing}
          onSave={nothing}
        />,
      ),
  },
  {
    name: "a held merge's changes",
    file: "MergeChanges.tsx",
    open: async () =>
      render(
        <MergeChangesDialog
          number={12}
          repo="o/r"
          head="0123456789abcdef0123456789abcdef01234567"
          base="main"
          changes={"+fn parse() {}\n"}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "adding a workspace's vision",
    file: "AddVision.tsx",
    open: async () =>
      render(
        <AddVision
          workspace="gamma"
          current=""
          trouble="a vision has words: nothing was written"
          saving={false}
          onSave={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "making your own copy of a built-in skill",
    file: "SkillCopy.tsx",
    open: async () =>
      render(
        <SkillCopy
          builtIns={["browser", "secrets"]}
          descriptionOf={(name) => `What ${name} does.`}
          levels={[{ level: { at: "project", local: false }, label: "project" }]}
          start={{ at: "project", local: false }}
          busy={false}
          refused="the project skills already have one named my-browser"
          onEdit={nothing}
          onCopy={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "renaming a skill, from its page's menu (#3685)",
    file: "SkillChangeDialogs.tsx",
    open: async () =>
      render(
        <RenameDialog
          plane="p"
          skill={SKILL}
          level={{ at: "project", local: false }}
          taken={["review"]}
          busy={false}
          refused="the project is opened read-only"
          onEdit={nothing}
          onRename={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "moving a skill to another level (#3685)",
    file: "SkillChangeDialogs.tsx",
    open: async () =>
      render(
        <MoveDialog
          plane="p"
          skill={SKILL}
          from={{ at: "project", local: false }}
          levels={[
            { level: { at: "project", local: false }, label: "project" },
            { level: { at: "workspace", name: "ops", local: false }, label: "workspace ops" },
          ]}
          workspaces={["ops"]}
          busy={false}
          onEdit={nothing}
          onMove={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "deleting a skill (#3685)",
    file: "SkillChangeDialogs.tsx",
    open: async () =>
      render(
        <DeleteDialog
          plane="p"
          skill={SKILL}
          level={{ at: "project", local: false }}
          busy={false}
          onDelete={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "exporting a skill (#2781)",
    file: "SkillPublish.tsx",
    open: async () =>
      render(
        <ExportDialog
          plane="p"
          name="deploy"
          level={{ at: "project", local: false }}
          onClose={nothing}
          onExported={nothing}
        />,
      ),
  },
  {
    name: "New skill…, asking how (#3684)",
    file: "NewSkillDialog.tsx",
    open: async () =>
      render(
        <NewSkillDialog
          plane="p"
          levels={[{ level: { at: "project", local: false }, label: "project" }]}
          start={{ at: "project", local: false }}
          takenAt={() => []}
          busy={false}
          onEdit={nothing}
          onMake={nothing}
          onDraft={nothing}
          onSources={nothing}
          onClose={nothing}
        />,
      ),
  },
  {
    name: "the theme specimen's dialog",
    file: "specimen/Specimen.tsx",
    open: async () => render(<SpecimenDialog />),
  },
  {
    name: "Save all",
    file: "SavingView.tsx",
    open: async () => {
      render(<SavingView plane={PLANE} workspace="alpha" />);
      await userEvent.click(await screen.findByRole("button", { name: "Save all" }));
    },
  },
  {
    name: "Merge as it stands",
    file: "SavingMerge.tsx",
    open: async () => {
      render(
        <RequestMerge
          plane={PLANE}
          workspace={null}
          repo={null}
          name="this project"
          request="pull request"
          pr="https://github.com/acme/plane/pull/12"
          target="main"
          merge={{
            state: "red",
            why: "1 check failed: lint",
            checks: [{ name: "lint", url: null }],
            needs: null,
            number: "#12",
            shown: "red - lint",
          }}
        />,
      );
      await userEvent.click(screen.getByRole("button", { name: "Merge as it stands…" }));
      await screen.findByRole("alertdialog");
    },
  },
  {
    name: "the chat picker",
    file: "StartChat.tsx",
    open: async () =>
      render(
        <StartChat
          options={{
            profiles: PROFILES,
            refused: [["broken", "declares no command"]],
            personas: ["steward"],
            persona: "steward",
            persona_profiles: {},
            ignore_fix: null,
            ignore_fix_id: null,
            declares_none: false,
          }}
          trouble="claude did not start"
          onStart={nothing}
          onApprove={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a Chats row's card",
    file: "ChatsSection.tsx",
    open: async () => {
      render(
        <ChatsSection
          rows={chatsTree([
            {
              session: 1,
              name: "steward 1",
              persona: "steward",
              workspace: "alpha",
              shell: false,
              parent: null,
              mode: null,
              from: null,
              tab: true,
              branch: null,
              report: null,
              outcome: null,
              asking: null,
              harness: "Claude Code",
            },
          ])}
          onOpen={nothing}
        />,
      );
      await userEvent.hover(await findRow(await findTree("Chats of this project"), /./));
      await screen.findByRole("tooltip", {}, { timeout: 3000 });
    },
  },
  {
    name: "a tab's name refused",
    file: "RenameTab.tsx",
    open: async () =>
      render(
        <RenameTab
          renames={{ kind: "chat", session: 4 }}
          name="claude 4"
          chat="claude 4"
          own={false}
          trouble="That name is taken"
          busy={false}
          onRename={nothing}
          onClear={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "ending a task",
    file: "TaskEnd.tsx",
    open: async () =>
      render(
        <TaskEndAsk
          asked={{
            name: "devops 6",
            working: true,
            no_report: null,
            below: ["web 7"],
            stopping: false,
            reported: false,
            can_merge: null,
            any_can_merge: null,
            session: 6,
            belowToo: false,
            busy: false,
            trouble: "devops 6 could not be told",
          }}
          onBelow={nothing}
          onAnswer={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "the update offer",
    file: "Updates.tsx",
    open: async () => {
      render(
        <UpdateItem
          updates={{
            state: {
              kind: "offered",
              offer: { version: "0.2.0", current: "0.1.0", channel: "stable", notes: "Fixes." },
            },
            channel: "stable",
            check: nothing,
            install: nothing,
            choose: nothing,
            restart: nothing,
            shown: 0,
            show: nothing,
          }}
        />,
      );
      await userEvent.click(screen.getByTestId("status-update"));
    },
  },
  {
    name: "the pin drift",
    file: "Updates.tsx",
    open: async () => {
      render(
        <PinItem
          pin={{
            drift: true,
            pinned: "0.1.0",
            brought: "0.2.0",
            said: ["the plane pins an older charter"],
          }}
          again={nothing}
        />,
      );
      await userEvent.click(screen.getByTestId("status-pin"));
    },
  },
  ...(
    [
      [
        "Add secret",
        async () => userEvent.click(await screen.findByRole("button", { name: "Add" })),
      ],
      ["Edit value", () => fromTheMenuOf("API_TOKEN", "Edit value…")],
      ["Rename", () => fromTheMenuOf("API_TOKEN", "Rename…")],
      ["Delete", () => fromTheMenuOf("API_TOKEN", "Delete…")],
      [
        "how it signs in",
        async () =>
          userEvent.click(
            await screen.findByRole("button", { name: "Change how this vault signs in" }),
          ),
      ],
    ] as const
  ).map(([what, press]): Opened => ({
    name: `the vault tab's ${what}`,
    file: "VaultTab.tsx",
    open: async () => {
      render(<VaultTab plane={PLANE} vault="ops" onChanged={nothing} />);
      await press();
    },
  })),
  {
    name: "Open vault",
    file: "Vaults.tsx",
    open: async () =>
      render(
        <OpenVault
          vaults={[
            {
              name: "ops",
              provider: "keyring",
              count: 2,
              health: { ok: true, detail: "2 secrets" },
              reads_on_open: false,
            },
            {
              name: "team",
              provider: "1password",
              count: null,
              health: { ok: false, detail: "no token" },
              reads_on_open: true,
            },
          ]}
          offers={new Map()}
          onPress={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a program's skill budget",
    file: "SkillBudget.tsx",
    open: async () =>
      render(
        <SkillBudgetChange
          plane={PLANE}
          program={{
            program: "Claude Code",
            key: "claude",
            skills: 60,
            chars: 15000,
            skills_said: "60, Claude Code's default",
            chars_said: "15,000, Claude Code's default",
            skills_here: null,
            chars_here: null,
          }}
          level={{ workspace: null, persona: null }}
          extensionRouter={false}
          onClose={nothing}
          onWrite={nothing}
        />,
      ),
  },
  {
    name: "Rules I made",
    file: "AskRules.tsx",
    open: async () => {
      render(<RulesIMade />);
      await userEvent.click(await screen.findByRole("button", { name: "Rules I made" }));
    },
  },
  {
    name: "Change the router",
    file: "SkillStudioRouting.tsx",
    open: async () =>
      render(
        <RouterChange
          plane={PLANE}
          by={{ at: "persona", name: "reviewer" }}
          written="relevance"
          onClose={nothing}
          onChoose={nothing}
        />,
      ),
  },
  {
    name: "Add to a chat's context",
    file: "AddToAChat.tsx",
    open: async () =>
      render(
        <AddToAChat
          referenced={[
            {
              plane: PLANE,
              workspace: "alpha",
              repo: "svc",
              piece: "fix-it",
              path: "src/lib.rs",
              folder: false,
            },
          ]}
          chats={[
            { session: 1, name: "steward" },
            { session: 2, name: "helper" },
          ]}
          onPick={nothing}
          onCancel={nothing}
        />,
      ),
  },
  {
    name: "a discard's warning of a working chat (#5406)",
    file: "editor/PieceDiff.tsx",
    open: async () => {
      render(
        <PieceDiffTab
          plane={P}
          cut={{ workspace: "alpha", repo: "svc", piece: "fix-it" }}
          path="src/lib.rs"
        />,
      );
      await userEvent.click(
        await screen.findByRole("button", { name: "Discard the change at line 2" }),
      );
    },
  },
  {
    name: "Undo a turn's question (#5411)",
    file: "editor/UndoTurn.tsx",
    open: async () => {
      render(<UndoTurn number={3} files={["src/lib.rs"]} undoing={false} onUndo={nothing} />);
      await userEvent.click(screen.getByRole("button", { name: "Undo turn 3…" }));
    },
  },
  {
    name: "the question about Usage data (#10707)",
    file: "UsageDataQuestion.tsx",
    open: async () => askAboutUsageData(),
  },
  {
    name: "the sample of Usage data (#10707)",
    file: "UsageDataQuestion.tsx",
    open: async () => {
      askAboutUsageData();
      await userEvent.click(screen.getByRole("button", { name: "See exactly what's sent…" }));
      await screen.findByRole("dialog", { name: "What usage data sends" });
    },
  },
  {
    name: "the privacy notice (#10707)",
    file: "PrivacyNotice.tsx",
    open: async () => render(<PrivacyNoticeDialog onClose={nothing} />),
  },
];

/** The question about Usage data, of a build that has a recipient, with nothing answered. */
function askAboutUsageData() {
  const question = { asks: true, terms: TERMS, sample: USAGE_SAMPLE };
  render(
    <AskingDialog
      title="Usage data"
      question={question}
      answered={false}
      unanswered="Choose first"
      onSave={nothing}
      onNotNow={nothing}
    >
      <UsageDataRow terms={TERMS} value={null} onChange={nothing} />
    </AskingDialog>,
  );
}

/** The forge tokens of a machine that holds GitHub's and not GitLab's, and `press` pressed. */
async function hostForge(press: string) {
  const row = (kind: string, title: string, held: string[] | null) => ({
    kind,
    title,
    host: `${kind}.com`,
    repos: ["acme/app"],
    held,
    create_at: `https://${kind}.com/new`,
    tokens_at: `https://${kind}.com/tokens`,
  });
  mockIPC((cmd) =>
    cmd === "native_host_forge"
      ? [row("github", "GitHub", ["acme/app"]), row("gitlab", "GitLab", null)]
      : null,
  );
  render(<HostForge pool="box" plane="/home/dev/plane" />);
  await userEvent.click(await screen.findByRole("button", { name: press }));
}

/** Opens the menu of the vault tab's row for `key` and picks `item`. */
async function fromTheMenuOf(key: string, item: string) {
  await userEvent.click(await screen.findByRole("button", { name: `More for ${key}` }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

/** The dialogs open on the page: a dialog, an alert dialog, or a popover's surface, whatever
 *  role what it holds has (a refused tab name's is an alert). */
const openDialogs = () =>
  document.querySelectorAll(
    '[role="dialog"], [role="alertdialog"], [data-scope="popover"][data-part="root"]',
  );

/**
 * Every source file that draws a dialog: one that uses the dialog family, the popover family's
 * popovers (#2909), or writes the role itself. Read from the files, so a dialog added tomorrow is
 * held here.
 */
const FILES_WITH_DIALOGS = Object.keys(
  // Not the families' own files and stories, which draw what every dialog is drawn with.
  import.meta.glob(["../**/*.tsx", "!../**/*.test.tsx", "!../**/*.stories.tsx", "!../ui/**"]),
)
  .map((path) => path.slice("../".length))
  .filter((path) =>
    new RegExp(
      String.raw`import \{[^}]*\b(?:Dialog|AlertDialog|DialogSurface|DialogInPlace)\b[^}]*\} from "(?:\.\.?\/)+ui\/dialog\/Dialog"|from "(?:\.\.?\/)+ui\/popover\/Popover"|role="(?:alert)?dialog"`,
    ).test(readFileSync(join(process.cwd(), "src", path), "utf8")),
  )
  .sort();

describe("every dialog is opened here", () => {
  it("has a way in for every file that draws one", () => {
    expect(FILES_WITH_DIALOGS.length).toBeGreaterThan(30);
    const here = new Set(DIALOGS.map((one) => one.file));
    expect(FILES_WITH_DIALOGS.filter((file) => !here.has(file))).toEqual([]);
  });
});

describe.each(Object.keys(BUILT_IN))("every dialog in %s", (theme) => {
  beforeEach(() => {
    drawIn(BUILT_IN[theme]);
    dialogCore();
  });

  it.each(DIALOGS)("draws $name with tokens only", async (dialog) => {
    await dialog.open();
    await waitFor(() => expect(openDialogs().length).toBeGreaterThan(0));

    expect(complaints(document.body)).toEqual([]);
  });
});
