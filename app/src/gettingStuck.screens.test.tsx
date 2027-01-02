// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The screens on Usage data's list** (#10805), each as it is drawn: what each tells the core
 * where a person gets stuck on it, and that no other screen is on the list. How getting stuck is
 * told from using a screen is `ui/gettingStuck.test.tsx`'s.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { AskPersona } from "./AskPersona";
import type { StartOptions, TaskChanges } from "./bindings";
import { DoorPage } from "./DoorPage";
import { ForgeSignIn } from "./ForgeSignIn";
import { GitMissing } from "./GitMissing";
import type { GitGate } from "./gitPresence";
import { MakeItAProject } from "./MakeItAProject";
import { Notice } from "./Notice";
import { pieceDiffView } from "./pieceViews";
import { PairPhone } from "./settings/PairPhone";
import { SettingsLayout } from "./settings/components";
import { StartChat } from "./StartChat";
import { taskChangesView } from "./taskChanges";
import { tellWhereStuck } from "./tellWhereStuck";
import { Button } from "./ui/button/Button";
import { ViewPane } from "./Views";

const PLANE = "/home/dev/plane";
const none = () => undefined;

let told: string[] = [];
let answers: Record<string, (args: unknown) => unknown> = {};

beforeEach(() => {
  tellWhereStuck();
  told = [];
  answers = {};
  mockIPC((cmd, args) => {
    if (cmd === "got_stuck") {
      const { screen: on, stuck } = args as Record<string, string>;
      told.push(`${on} ${stuck}`);
      return null;
    }
    return answers[cmd]?.(args) ?? null;
  });
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const press = async (name: string | RegExp) =>
  userEvent.click(await screen.findByRole("button", { name }));

const OPTIONS: StartOptions = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      ready_to_type: true,
      harness: null,
      sandbox: null,
      approval: null,
    },
  ],
  refused: [],
  personas: ["steward"],
  persona: "steward",
  persona_profiles: {},
  ignore_fix: null,
  ignore_fix_id: null,
  declares_none: true,
};

describe("each screen on the list", () => {
  it("setup: a page left by Back or Not now", async () => {
    render(<MakeItAProject path="/home/dev/notes" onMake={none} onBack={none} making={false} />);
    await press("Back");
    await press("Not now");
    expect(told).toEqual(["setup left_unfinished", "setup left_unfinished"]);
  });

  it("setup: a refused sign-in", async () => {
    const page = (trouble?: string) => (
      <ForgeSignIn onBack={none} onSignInToForge={none} trouble={trouble} />
    );
    const { rerender } = render(page());
    await userEvent.click(screen.getByRole("heading", { level: 1 }));
    rerender(page("It would not open."));
    await waitFor(() => expect(told).toEqual(["setup refused"]));
  });

  it("starting a chat", async () => {
    render(<StartChat options={OPTIONS} onStart={none} onApprove={none} onCancel={none} />);
    await press("Cancel");
    expect(told).toEqual(["start_chat left_unfinished"]);
  });

  it("dispatching a task", async () => {
    render(
      <AskPersona
        persona="devops"
        chat="steward 3"
        asking={false}
        readPlaces={() => new Promise(none)}
        onAsk={none}
        onCancel={none}
      />,
    );
    await press("Cancel");
    expect(told).toEqual(["dispatch_task left_unfinished"]);
  });

  it("dispatching a task: not once the question is on its way", async () => {
    render(
      <AskPersona
        persona="devops"
        chat="steward 3"
        asking
        readPlaces={() => new Promise(none)}
        onAsk={none}
        onCancel={none}
      />,
    );
    await press("Cancel");
    expect(told).toEqual([]);
  });

  it("setup: the git step, by its Not now as by its Back", async () => {
    const gate: GitGate = {
      open: true,
      install: { kind: "developer-tools" },
      checking: false,
      installing: false,
      trouble: null,
      withGit: () => Promise.resolve(),
      checkAgain: () => Promise.resolve(),
      startInstall: () => Promise.resolve(),
      cancel: none,
    };
    render(
      <DoorPage title="Install git" className="git-step" screen="setup" onBack={none}>
        <GitMissing gate={gate} />
      </DoorPage>,
    );
    await press("Not now");
    await press("Back");
    expect(told).toEqual(["setup left_unfinished", "setup left_unfinished"]);
  });

  it("pairing a phone", async () => {
    render(<PairPhone onClose={none} />);
    await screen.findByRole("dialog");
    await userEvent.keyboard("{Escape}");
    expect(told).toEqual(["pair_phone left_unfinished"]);
  });

  it("reviewing changes: a merge that is refused", async () => {
    const read: TaskChanges = {
      id: "01K6TASK",
      task: "fix the queue",
      running: false,
      own: { repo: "api", branch: "fix-the-queue", standing: "kept", acts: true, left: null },
      places: [],
      elsewhere: [],
      more: false,
      said: null,
      unknown: null,
    };
    answers.task_changes = () => read;
    answers.dispatch_worktree_loss = () => Promise.reject(new Error("It is in use."));
    render(<View view={taskChangesView("01K6TASK")} />);
    await press("Discard branch…");
    await waitFor(() => expect(told).toEqual(["change_review refused"]));
  });

  it("Settings: a page on the list, and none that is not", async () => {
    const layout = (group: string) => (
      <SettingsLayout
        levels={[{ id: "you", label: "You" }]}
        level="you"
        onLevelChange={none}
        groups={[{ id: group, label: "Page" }]}
        group={group}
        onGroupChange={none}
        filter=""
        onFilterChange={none}
      >
        <Button>Save</Button>
      </SettingsLayout>
    );
    const { rerender } = render(layout("project.sandbox"));
    for (let n = 0; n < 4; n += 1) await press("Save");
    rerender(layout("you.accounts"));
    for (let n = 0; n < 4; n += 1) await press("Save");
    expect(told).toEqual([]);
    rerender(layout("you.theme"));
    for (let n = 0; n < 4; n += 1) await press("Save");
    expect(told).toEqual(["settings pressed_again"]);
  });
});

function View({ view }: { view: Parameters<typeof ViewPane>[0]["view"] }) {
  return (
    <ViewPane
      plane={PLANE}
      view={view}
      title="A view"
      waits={false}
      offered={[]}
      onOpenView={none}
      onAsk={none}
      onVaultChanged={none}
    />
  );
}

it("a comparison's tab is change review", () => {
  // Drawn by the light editor's chunk, so what is held here is the address the pane reads.
  expect(
    pieceDiffView({ workspace: "alpha", repo: "api", piece: null }, "src/lib.rs").from,
  ).toBeNull();
});

it("a Notice of trouble is drawn as what a refusal is looked for as", () => {
  render(
    <Notice cause="a-refusal" tone="trouble" onDismiss={none}>
      It was refused.
    </Notice>,
  );
  expect(
    document.querySelector('[data-scope="notice"][data-part="root"][data-variant="trouble"]'),
  ).not.toBeNull();
});

/**
 * **Who is on the list, by file.** Another is a decision: ADR 0083's 2026-12-27 amendment has it
 * first, and none is about a vault, the sandbox or a permission.
 */
it("no other screen is on the list", () => {
  const on: Record<string, string[]> = {};
  const files = readdirSync(__dirname, { recursive: true, encoding: "utf8" })
    .map((file) => file.replace(/\\/g, "/"))
    .filter((file) => file.endsWith(".tsx") && !/\.(test|stories|testkit)\.tsx$/.test(file));
  expect(files.length).toBeGreaterThan(200);
  for (const file of files) {
    const said = readFileSync(join(__dirname, file), "utf8");
    const found = [...said.matchAll(/\bscreen=(?:"(\w+)"|(\{[^}]*\}))/g)].map(
      (one) => one[1] ?? one[2],
    );
    // Some other `screen` is a terminal's, whose file knows nothing of this.
    const ours = found.some((one) => !one.startsWith("{")) || /gettingStuck"/.test(said);
    if (ours && found.length > 0) on[file] = [...new Set(found)];
  }
  expect(on).toStrictEqual({
    "AskPersona.tsx": ["dispatch_task"],
    "ChatAsk.tsx": ["{screen}"],
    "DoorPage.tsx": ["{screen}"],
    "FirstRun.tsx": ["setup"],
    "ForgeSignIn.tsx": ["setup"],
    "GetProject.tsx": ["setup"],
    "MakeItAProject.tsx": ["setup"],
    "Onboarding.tsx": ["setup"],
    "StartChat.tsx": ["start_chat"],
    "TaskChangesTab.tsx": ["change_review"],
    "Views.tsx": ["{screen}"],
    // The iPhone app's pages (#10713): it tells its own.
    "phone/NewChat.tsx": ["start_chat"],
    "phone/Page.tsx": ["{screen}"],
    "phone/Phone.tsx": ["settings"],
    "phone/UsageDataPage.tsx": ["settings"],
    "settings/PairPhone.tsx": ["pair_phone"],
    "settings/components.tsx": ["{screenOf(group)}"],
    "taskBranchActs.tsx": ["change_review"],
    "ui/dialog/Dialog.tsx": ["{screen}"],
  });
});
