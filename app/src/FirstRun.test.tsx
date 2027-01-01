// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { chosenIn, findSelectNamed, offeredIn, pickIn } from "./ui/select/select.testkit";
import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render as renderBare, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import { questionSettles } from "./approvePlane.testkit";
import { type Interrupts, countInterrupts, withinTheBudget } from "./interruptBudget";
import { findStripNamed, stripNamed } from "./test-strips";
import { findResult, theResult } from "./actionResult.testkit";

/**
 * The first run (FR-4, #603), now the welcome's Create a project page (#1812): a new machine
 * reaches a working chat with no prompt about accounts, cloud or telemetry. The door is pressed
 * first in every scenario, so the welcome's own press is part of each way to a chat, and it is
 * not a prompt (`interruptBudget.ts`).
 *
 * What the core does with the repo — the local plane in charter's own directory, the
 * workspace named after the repo, nothing written into it — is `purlis_core::firstrun`'s
 * and is tested there against real directories. This is about the window: what it asks, what
 * it does not, and that the first chat starts in that workspace's clone.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

/**
 * **Every path here holds W10's interrupt budget** (DS-9, #631): at most three prompts before the
 * first answered agent turn. No agent answers in this file — the pane is a stand-in — so every
 * prompt a scenario shows is one the operator meets before that turn, and a scenario that
 * shows a fourth fails, naming all four. `interruptBudget.ts` says what counts as a prompt.
 */
let interrupts: Interrupts;

beforeEach(() => {
  interrupts = countInterrupts();
});

afterEach(() => {
  interrupts.stop();
  const asked = interrupts.asked();
  cleanup();
  clearMocks();
  withinTheBudget(asked);
});

const LOCAL = "/home/dev/.local/share/purlis/local-project";
const REPO = "/home/dev/widget";
const CLONE = `${LOCAL}/workspaces/widget/widget`;

const SIDEBAR = {
  root: LOCAL,
  workspaces: [
    { name: "widget", path: `${LOCAL}/workspaces/widget`, vision: "", todos: [], chats: [] },
  ],
  personas: ["steward"],
  persona: "steward",
  unfiled: [],
};

const START_OPTIONS = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      approval: null,
    },
  ],
  refused: [],
  personas: ["steward"],
  persona: "steward",
  persona_profiles: {},
  ignore_fix: null,
  declares_none: true,
};

const FOUND = {
  harnesses: [
    { name: "claude", title: "Claude Code", installed: true, signed_in: true },
    { name: "codex", title: "Codex", installed: true, signed_in: false },
    { name: "opencode", title: "opencode", installed: false, signed_in: false },
  ],
  forges: [
    { cli: "gh", forge: "github", title: "GitHub", installed: true, signed_in: false },
    { cli: "glab", forge: "gitlab", title: "GitLab", installed: true, signed_in: false },
  ],
  templates: [
    { id: "go", title: "Go", summary: "A Go module." },
    { id: "rust", title: "Rust", summary: "A Cargo crate or workspace." },
  ],
};

const ASK = {
  path: LOCAL,
  contributes: { plugins: [], env: [], starts: [], profiles: [], grants: [], fonts: [] },
  changes: [],
  first: true,
};

/**
 * The guided steps (#1817), as a machine that has been through them once keeps them: the
 * Create page is what this file is about, and the harness step comes back only on a machine
 * with no harness (`Onboarding.test.tsx` walks every step).
 */
const BEEN_THROUGH = {
  step: "welcome",
  door: null,
  signing_in: false,
  git_missing: false,
  made: null,
  finished_once: true,
};

/** A new machine: nothing at launch, nothing to put back, nothing remembered. */
function core(answers: (cmd: string, args: Record<string, unknown>) => unknown = () => undefined) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC((cmd, args) => {
    const given = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: given });
    const answer = answers(cmd, given);
    if (answer !== undefined) return answer;
    if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
    if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
    if (cmd === "onboarding_progress") return BEEN_THROUGH;
    // Git is there (#1813): the act runs at once.
    if (cmd === "git_presence") return { kind: "present" };
    if (cmd === "first_run_found") return FOUND;
    if (cmd === "open_repo")
      return {
        opened: {
          opened: { plane: LOCAL, ask: null },
          workspace: "widget",
          cwd: CLONE,
          harness: null,
          instructions: 0,
        },
        asks_forge: null,
      };
    if (cmd === "plane_sidebar") return SIDEBAR;
    if (cmd === "start_details") return [];
    if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
    if (cmd === "start_chat") return { session: 1, label: null };
    if (cmd === "opened_chats") return [];
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    return null;
  });
  return { asked, calls: (cmd: string) => asked.filter((one) => one.cmd === cmd) };
}

/** The welcome, with its Create a project door pressed: the page this file is about. */
async function renderCreate() {
  render(<App />);
  await userEvent.setup().click(await screen.findByRole("button", { name: "Create a project" }));
  await screen.findByRole("heading", { level: 1, name: "Create a project" });
}

/** The welcome, with its sign-in entry pressed: where the forge tools' own sign-ins are. */
async function renderSignIn() {
  render(<App />);
  await userEvent
    .setup()
    .click(await screen.findByRole("button", { name: "Sign in to GitHub or GitLab" }));
  await screen.findByRole("heading", { level: 1, name: "Sign in to GitHub or GitLab" });
}

/** The guided steps' Pick your harness, skipped: the project comes to the front (#1817). */
async function skipTheHarnessStep(person: ReturnType<typeof userEvent.setup>) {
  await screen.findByRole("heading", { level: 1, name: "Pick your harness" });
  await person.click(screen.getByRole("button", { name: "Skip for now" }));
}

/** The words of every result the status bar's card draws, its card opened as a person opens it. */
function keptResultWords(): string[] {
  theResult();
  return [...document.querySelectorAll(".action-result")].map((one) => one.textContent ?? "");
}

async function openRepoByPath(path: string) {
  const person = userEvent.setup();
  await person.type(await screen.findByLabelText("Or type the repo's path"), path);
  await person.click(screen.getByRole("button", { name: "Open repo" }));
  return person;
}

describe("the first run's project template (FR-17)", () => {
  it("offers every template, starting on the one that fits the repo", async () => {
    core();
    await renderCreate();

    const select = await findSelectNamed("Project template");
    expect(chosenIn(select)).toBe(":fits");
    // What fits the repo, every template the core ships, and none.
    expect(await offeredIn(select)).toHaveLength(4);
  });

  it("draws its path and template as settings are drawn (DS-3d)", async () => {
    core();
    await renderCreate();

    const select = await findSelectNamed("Project template");
    const page = select.closest(".first-run") as HTMLElement;
    // Where it lives (#1819, ruling Q2), the Protection row (T1-24), a new project's name and
    // template, the repo's template and the path.
    expect(page.querySelectorAll(".ui-setting-row")).toHaveLength(6);
    // The deleted dialog classes are `settings/oldFormClasses.test.ts`'s to hold (#1210).
    expect(page.querySelector(".by-path")).toBeNull();
    const box = screen.getByLabelText("Or type the repo's path");
    expect(box).toHaveAccessibleDescription("A repo's folder on this machine.");
    expect(box).toHaveAttribute("placeholder", "/path/to/repo");
  });

  it("asks the template before either act that uses it (#1719)", async () => {
    core();
    await renderCreate();

    const group = await findSelectNamed("Project template");
    const pick = screen.getByRole("button", { name: "Open a repo…" });
    const box = screen.getByLabelText("Or type the repo's path");
    // Drawn before both, so a repo is never opened before the choice is seen.
    for (const after of [pick, box])
      expect(group.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("says it is reading what this machine has, where the template will be (#1719)", async () => {
    core((cmd) => (cmd === "first_run_found" ? new Promise(() => {}) : undefined));
    await renderCreate();

    expect(await screen.findByText("Reading what this machine has…")).toBeInTheDocument();
  });

  it("says a machine purlis could not look at, and still opens a repo (#1719)", async () => {
    core((cmd) => {
      if (cmd === "first_run_found") throw "the probe was refused";
      return undefined;
    });
    await renderCreate();

    expect(
      await screen.findByText("purlis could not read what this machine has: the probe was refused"),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Or type the repo's path")).toBeInTheDocument();
  });

  it("says which template fits the repo whose path is typed", async () => {
    const { calls } = core((cmd, args) =>
      cmd === "template_that_fits" ? (args.path === REPO ? "rust" : null) : undefined,
    );
    await renderCreate();

    const select = await findSelectNamed("Project template");
    await userEvent.setup().type(screen.getByLabelText("Or type the repo's path"), REPO);

    await waitFor(() => expect(select).toHaveAccessibleDescription(/Rust/));
    expect(calls("template_that_fits").at(-1)?.args).toEqual({ path: REPO });
  });

  it("opens the repo with the template the operator picked", async () => {
    const { calls } = core();
    await renderCreate();

    await pickIn(await findSelectNamed("Project template"), "Rust");
    await openRepoByPath(REPO);

    await vi.waitFor(() =>
      expect(calls("open_repo").map((one) => one.args)).toEqual([
        { path: REPO, template: { kind: "named", id: "rust" }, forge: null, protection: "floor" },
      ]),
    );
  });

  it("opens the repo with no template when the operator picks none", async () => {
    const { calls } = core();
    await renderCreate();

    await pickIn(await findSelectNamed("Project template"), "None");
    await openRepoByPath(REPO);

    await vi.waitFor(() =>
      expect(calls("open_repo").map((one) => one.args)).toEqual([
        { path: REPO, template: { kind: "no-template" }, forge: null, protection: "floor" },
      ]),
    );
  });
});

describe("the first run", () => {
  it("says what taking the repo in did to the project's forges (#1669)", async () => {
    core((cmd) =>
      cmd === "open_repo"
        ? {
            opened: {
              opened: { plane: LOCAL, ask: null },
              workspace: "widget",
              cwd: CLONE,
              harness: null,
              instructions: 0,
              forge_said: "GitLab was added to this project's forges.",
            },
            asks_forge: null,
          }
        : undefined,
    );
    await renderCreate();

    await openRepoByPath(REPO);

    expect(await findResult("GitLab was added to this project's forges.")).toBeInTheDocument();
  });

  it("keeps the forges' line when the Protection row is said in the same breath (#8500)", async () => {
    core((cmd) =>
      cmd === "open_repo"
        ? {
            opened: {
              opened: { plane: LOCAL, ask: null },
              workspace: "widget",
              cwd: CLONE,
              harness: null,
              instructions: 0,
              forge_said: "GitLab was added to this project's forges.",
              protection_said: "The local project keeps the level it has.",
            },
            asks_forge: null,
          }
        : undefined,
    );
    await renderCreate();
    await openRepoByPath(REPO);

    // The newer sentence is the line's; the forges' is kept under Results, not lost.
    expect(await findResult("The local project keeps the level it has.")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        keptResultWords().some((words) => words.includes("GitLab was added to this project")),
      ).toBe(true),
    );
  });

  it("costs three prompts at most, on its longest way to a chat (W10)", async () => {
    // A new machine, so the local project is asked about; a repo whose remote does not say
    // which forge; and two signed-in harnesses, so there is a choice to pick from.
    const { calls } = core((cmd, args) => {
      if (cmd === "open_repo" && args.forge === null)
        return { opened: null, asks_forge: `${REPO} has no \`origin\` remote` };
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: null, ask: ASK },
            workspace: "widget",
            cwd: CLONE,
            harness: null,
            instructions: 0,
          },
          asks_forge: null,
        };
      if (cmd === "approve_plane") return LOCAL;
      return undefined;
    });
    await renderCreate();

    const person = await openRepoByPath(REPO);
    const question = await screen.findByRole("group", { name: "Which forge are its repos on?" });
    await person.click(within(question).getByRole("button", { name: "GitHub" }));
    const asking = await screen.findByRole("dialog", { name: "Open this project?" });
    await questionSettles();
    await person.click(within(asking).getByRole("button", { name: "Open project" }));
    const picker = await screen.findByRole("dialog", { name: "Start a chat" });
    await person.click(within(picker).getByRole("button", { name: "Start chat" }));
    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));

    // The budget, spent to the last prompt: one more on this way fails every scenario that
    // takes it.
    expect(interrupts.asked()).toEqual([
      "Which forge are its repos on?",
      "Open this project?",
      "Start a chat",
    ]);
  });

  it("asks for a repo, says what a project is, and nothing about where it goes", async () => {
    core();
    await renderCreate();

    expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent("Create a project");
    expect(screen.getByRole("button", { name: "Open a repo…" })).toBeInTheDocument();
    // Where it lives is asked (Q1/Q2 amend W10, #1819), and "Only this Mac" is already picked,
    // so the way to a chat with no account is still the page as it opens.
    expect(screen.getByRole("radio", { name: "Only this Mac" })).toBeChecked();
    // The plane is charter's to place (W10): no folder for it, and below the question no word
    // of accounts, cloud or telemetry on the way to a chat.
    expect(screen.queryByLabelText("Folder")).not.toBeInTheDocument();
    const where = document.querySelector('[data-setting="create-project-where"]');
    const rest = (document.body.textContent ?? "").replace(where?.textContent ?? "", "");
    expect(rest).not.toMatch(/account|cloud|telemetry|sign up/i);
    // ADR 0072's words: no "plane" or "repository" on the way in.
    expect(document.body.textContent).not.toMatch(/plane|repository/i);
  });

  it("creates a project with no repo and no account, on the name alone (#1810 story 8)", async () => {
    const { calls } = core((cmd, args) => {
      if (cmd === "new_project_folder") return `/home/dev/Projects/${String(args.name)}`;
      if (cmd === "create_project")
        return { opened: { plane: "/home/dev/Projects/garden", ask: null }, asks_forge: null };
      return undefined;
    });
    await renderCreate();
    const person = userEvent.setup();

    const create = screen.getByRole("button", { name: "Create project" });
    expect(create).toBeDisabled();
    await person.type(screen.getByLabelText("Name"), "garden");
    await screen.findByText("/home/dev/Projects/garden");
    await waitFor(() => expect(create).toBeEnabled());
    await person.click(create);

    await vi.waitFor(() =>
      expect(calls("create_project").map((one) => one.args)).toEqual([
        {
          path: "/home/dev/Projects/garden",
          planeIsThisRepo: false,
          adopt: null,
          forge: "github",
          template: null,
          protection: "floor",
        },
      ]),
    );
  });

  it("lays a project made from its name out from the template picked (#4599)", async () => {
    const { calls } = core((cmd, args) => {
      if (cmd === "new_project_folder") return `/home/dev/Projects/${String(args.name)}`;
      if (cmd === "create_project")
        return { opened: { plane: "/home/dev/Projects/garden", ask: null }, asks_forge: null };
      return undefined;
    });
    await renderCreate();
    const person = userEvent.setup();

    await person.type(screen.getByLabelText("Name"), "garden");
    await screen.findByText("/home/dev/Projects/garden");
    const template = await findSelectNamed("Template");
    expect(chosenIn(template)).toBe(":none");
    await pickIn(template, "Rust");
    await person.click(screen.getByRole("button", { name: "Create project" }));

    await vi.waitFor(() =>
      expect(calls("create_project").map((one) => one.args.template)).toEqual(["rust"]),
    );
  });

  it("says why a name cannot be a project's, and keeps Create project out of reach", async () => {
    core((cmd) => {
      if (cmd === "new_project_folder") throw "A project's name cannot hold a slash.";
      return undefined;
    });
    await renderCreate();
    const person = userEvent.setup();

    await person.type(screen.getByLabelText("Name"), "a/b");

    expect(await screen.findByRole("alert")).toHaveTextContent("cannot hold a slash");
    expect(screen.getByRole("button", { name: "Create project" })).toBeDisabled();
  });

  it("opens the repo into the local project and starts the first chat in its clone", async () => {
    const { calls } = core();
    await renderCreate();

    const person = await openRepoByPath(REPO);

    expect(calls("open_repo").map((one) => one.args)).toEqual([
      { path: REPO, template: { kind: "fits" }, forge: null, protection: "floor" },
    ]);
    // The first chat is asked for by itself: the harness picker, which ADR 0022 keeps.
    const picker = await screen.findByRole("dialog", { name: "Start a chat" });
    await person.click(within(picker).getByRole("button", { name: "Start chat" }));

    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    expect(calls("start_chat")[0].args).toMatchObject({ plane: LOCAL, cwd: CLONE });
    // In the workspace named after the repo, not the project's root.
    expect(calls("workspace_focused").map((one) => one.args.workspace)).toContain("widget");
  });

  it("asks the trust question first when the local project needs it, then starts the chat", async () => {
    const { calls } = core((cmd) => {
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: null, ask: ASK },
            workspace: "widget",
            cwd: CLONE,
            harness: null,
            instructions: 0,
          },
          asks_forge: null,
        };
      if (cmd === "approve_plane") return LOCAL;
      return undefined;
    });
    await renderCreate();

    const person = await openRepoByPath(REPO);
    const asking = await screen.findByRole("dialog", { name: "Open this project?" });
    await questionSettles();
    await person.click(within(asking).getByRole("button", { name: "Open project" }));

    const picker = await screen.findByRole("dialog", { name: "Start a chat" });
    await person.click(within(picker).getByRole("button", { name: "Start chat" }));
    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    expect(calls("start_chat")[0].args).toMatchObject({ plane: LOCAL, cwd: CLONE });
  });

  it("shows the core's refusal in full and stays on the first run", async () => {
    const refusal =
      "/home/dev/papers is not the top level of a git repo, so there is nothing to open.";
    core((cmd) => {
      if (cmd === "open_repo") throw refusal;
      return undefined;
    });
    await renderCreate();

    await openRepoByPath("/home/dev/papers");

    expect(await screen.findByRole("alert")).toHaveTextContent(refusal);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Create a project");
  });

  it("goes Back to the welcome, where a project that exists opens", async () => {
    core();
    await renderCreate();

    await userEvent.click(screen.getByRole("button", { name: "Back" }));

    expect(await screen.findByRole("heading", { level: 1 })).toHaveTextContent("Welcome to purlis");
    expect(screen.getByLabelText("Or type a path")).toBeInTheDocument();
  });

  it("is one press from the welcome on a machine that remembers a project (#1812)", async () => {
    core((cmd) => {
      if (cmd === "recent_planes")
        return {
          planes: [{ name: "plane", path: "/home/dev/plane", approved: true }],
          dropped: [],
          forgetful: null,
        };
      return undefined;
    });
    await renderCreate();

    expect(await findSelectNamed("Project template")).toBeInTheDocument();
  });

  it("starts the first chat without the picker when exactly one harness is signed in", async () => {
    // W10's interrupt budget: nothing to pick, so nothing is asked (ADR 0022 still shows the
    // picker whenever there is a choice or a command to approve).
    const { calls } = core((cmd) => {
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: "claude",
            instructions: 0,
          },
          asks_forge: null,
        };
      return undefined;
    });
    await renderCreate();

    await openRepoByPath(REPO);

    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    expect(calls("start_chat")[0].args).toMatchObject({
      plane: LOCAL,
      cwd: CLONE,
      profile: "claude",
    });
    expect(screen.queryByRole("dialog", { name: "Start a chat" })).not.toBeInTheDocument();
    // A Start of its own (#7865), never one a picker's press made before it.
    expect(calls("start_chat")[0].args).toMatchObject({
      boxes: { start: expect.stringMatching(/^[0-9A-Z]{26}$/) },
    });
  });

  it("starts the first chat on a branch of its own and says which (GL-1)", async () => {
    // Nothing was asked, so the default stands, and the pane is the only place the operator
    // learns the chat is not on the repo's own branch (ADR 0072 §4).
    const line = "On branch chat-1 in widget, a branch of its own cut from main.";
    const { calls } = core((cmd) => {
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: "claude",
            instructions: 0,
          },
          asks_forge: null,
        };
      if (cmd === "start_chat") return { session: 1, label: null, notices: [line] };
      return undefined;
    });
    await renderCreate();

    await openRepoByPath(REPO);

    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    expect(calls("start_chat")[0].args).toMatchObject({
      cwd: CLONE,
      boxes: { show_footer: false, new_branch: true, without_sandbox: null },
    });
    expect(
      await screen.findByRole("status", { name: "What this chat's start found" }),
    ).toHaveTextContent(line);
  });

  it("still asks when the one signed-in harness's command has to be approved first", async () => {
    const { calls } = core((cmd) => {
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: "claude",
            instructions: 0,
          },
          asks_forge: null,
        };
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first")
        return {
          ...START_OPTIONS,
          profiles: [{ ...START_OPTIONS.profiles[0], approval: "new" }],
        };
      return undefined;
    });
    await renderCreate();

    await openRepoByPath(REPO);

    expect(await screen.findByRole("dialog", { name: "Start a chat" })).toBeInTheDocument();
    expect(calls("start_chat")).toHaveLength(0);
  });

  it("offers GitHub's own sign-in in a one-job shell beside the focused pane, and asks nothing", async () => {
    const { calls } = core((cmd) => {
      if (cmd === "open_local_project") return { plane: LOCAL, ask: null };
      if (cmd === "open_one_job_shell") return 7;
      return undefined;
    });
    await renderSignIn();

    await userEvent.click(await screen.findByRole("button", { name: "Sign in to GitHub" }));

    await vi.waitFor(() => expect(calls("send_input")).toHaveLength(1));
    // A one-job program beside the focused pane (#4761), named for the login, never recorded.
    expect(calls("open_one_job_shell")[0].args).toMatchObject({
      plane: LOCAL,
      cwd: LOCAL,
      name: "gh auth login",
    });
    expect(calls("send_input")[0].args).toEqual({
      plane: LOCAL,
      session: 7,
      text: "gh auth login\n",
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("offers GitLab's own sign-in the same way, with glab", async () => {
    const { calls } = core((cmd) => {
      if (cmd === "open_local_project") return { plane: LOCAL, ask: null };
      if (cmd === "open_one_job_shell") return 7;
      return undefined;
    });
    await renderSignIn();

    await userEvent.click(await screen.findByRole("button", { name: "Sign in to GitLab" }));

    await vi.waitFor(() => expect(calls("send_input")).toHaveLength(1));
    expect(calls("send_input")[0].args).toEqual({
      plane: LOCAL,
      session: 7,
      text: "glab auth login\n",
    });
    // With no repo to read, the forge whose sign-in was pressed is the project's (#839).
    expect(calls("open_local_project")[0].args).toEqual({ forge: "gitlab" });
  });

  it("holds the budget when the forge is signed in to first, then a chat is started (#1078)", async () => {
    // The longest way through a sign-in: a new machine, so the local project it opens is asked
    // about first; then the operator leaves the sign-in's shell tab and starts the first chat.
    const { calls } = core((cmd) => {
      if (cmd === "open_local_project") return { plane: null, ask: ASK };
      if (cmd === "approve_plane") return LOCAL;
      if (cmd === "open_one_job_shell") return 7;
      return undefined;
    });
    await renderSignIn();

    const person = userEvent.setup();
    await person.click(await screen.findByRole("button", { name: "Sign in to GitHub" }));
    const asking = await screen.findByRole("dialog", { name: "Open this project?" });
    await questionSettles();
    await person.click(within(asking).getByRole("button", { name: "Open project" }));
    await vi.waitFor(() => expect(calls("send_input")).toHaveLength(1));
    expect(calls("send_input")[0].args).toMatchObject({ plane: LOCAL, text: "gh auth login\n" });

    // The sidebar's New chat: the empty pane draws one of the same name once it is shown.
    const chats = await screen.findByRole("tabpanel", { name: "Chats" });
    await person.click(await within(chats).findByRole("button", { name: "New chat" }));
    const picker = await screen.findByRole("dialog", { name: "Start a chat" });
    await person.click(within(picker).getByRole("button", { name: "Start chat" }));
    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));

    // Two of the three: the sign-in itself asks nothing (W10's "detected and offered").
    expect(interrupts.asked()).toEqual(["Open this project?", "Start a chat"]);
  });

  it("asks which forge when the repo's remote does not say, and opens it with the answer", async () => {
    const { calls } = core((cmd, args) => {
      if (cmd === "open_repo" && args.forge === null)
        return { opened: null, asks_forge: `${REPO} has no \`origin\` remote` };
      return undefined;
    });
    await renderCreate();

    const person = await openRepoByPath(REPO);
    const question = await screen.findByRole("group", { name: "Which forge are its repos on?" });
    expect(question).toHaveTextContent(`${REPO} has no \`origin\` remote`);
    expect(calls("start_chat")).toHaveLength(0);
    await person.click(within(question).getByRole("button", { name: "GitLab" }));

    await vi.waitFor(() =>
      expect(calls("open_repo").map((one) => one.args)).toEqual([
        { path: REPO, template: { kind: "fits" }, forge: null, protection: "floor" },
        { path: REPO, template: { kind: "fits" }, forge: "gitlab", protection: "floor" },
      ]),
    );
    expect(await screen.findByRole("dialog", { name: "Start a chat" })).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Which forge are its repos on?" })).toBeNull();
  });
});

/**
 * FR-18a (#612): the agent instructions the repo carries — `CLAUDE.md`, `AGENTS.md` and
 * `.cursor/rules` — offered to the workspace's memory with a preview. What is found, what is
 * left out and what is written are `purlis_core::repoinstructions`'s, tested against real
 * directories; this is about the window: the offer asks nothing (W10's interrupt budget), and
 * nothing is written without the preview's yes.
 */
describe("the repo's agent instructions", () => {
  const FILES = [
    {
      repo: "widget",
      file: "CLAUDE.md",
      text: "# Rules\n\nRun the tests first.\n",
      standing: { kind: "offered", caution: null },
    },
    {
      repo: "widget",
      file: ".cursor/rules/style.mdc",
      text: "Use tabs.\n",
      standing: { kind: "offered", caution: null },
    },
    {
      repo: "widget",
      file: "AGENTS.md",
      text: "",
      standing: {
        kind: "left-out",
        why: "line 1 holds what looks like a secret (credential assignment), and a secret never goes into memory",
      },
    },
  ];

  function withInstructions(extra: (cmd: string) => unknown = () => undefined) {
    return core((cmd) => {
      const instead = extra(cmd);
      if (instead !== undefined) return instead;
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: "claude",
            instructions: 2,
          },
          asks_forge: null,
        };
      if (cmd === "repo_instructions") return FILES;
      if (cmd === "import_instructions") return 2;
      return undefined;
    });
  }

  it("offers them in a tab beside the first chat, and asks nothing", async () => {
    const { calls } = withInstructions();
    await renderCreate();

    await openRepoByPath(REPO);

    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    const strip = stripNamed("Tabs");
    const offer = await within(strip).findByRole("tab", { name: /Memory from the repo · widget/ });
    // Beside the chat, not in front of it: the chat is what the operator came for.
    expect(offer).toHaveAttribute("aria-selected", "false");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(calls("import_instructions")).toHaveLength(0);
  });

  it("is not offered when the repo has none", async () => {
    const { calls } = core((cmd) => {
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: "claude",
            instructions: 0,
          },
          asks_forge: null,
        };
      return undefined;
    });
    await renderCreate();

    await openRepoByPath(REPO);

    // The chat's tab is drawn, which is when an offer would have been made beside it.
    const strip = stripNamed("Tabs");
    await within(strip).findByRole("tab", { selected: true });
    await waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    // The chat, and the first task offered beside it (FR-28), and nothing else.
    await within(strip).findByRole("tab", { name: /First task · widget/ });
    expect(within(strip).getAllByRole("tab")).toHaveLength(2);
    expect(within(strip).queryByRole("tab", { name: /Memory from the repo/ })).toBeNull();
  });

  it("previews each file and writes only what is ticked, on the press", async () => {
    const { calls } = withInstructions();
    await renderCreate();
    const person = await openRepoByPath(REPO);
    const strip = stripNamed("Tabs");
    await person.click(
      await within(strip).findByRole("tab", { name: /Memory from the repo · widget/ }),
    );

    const pane = await screen.findByRole("region", { name: "Memory from the repo · widget" });
    // The whole text, before anything is written.
    expect(await within(pane).findByText(/Run the tests first\./)).toBeInTheDocument();
    expect(within(pane).getByText("Use tabs.")).toBeInTheDocument();
    // A file that cannot go into memory says why, and cannot be ticked.
    expect(within(pane).getByText(/a secret never goes into memory/)).toBeInTheDocument();
    expect(within(pane).queryByRole("checkbox", { name: "widget/AGENTS.md" })).toBeNull();
    expect(within(pane).getByText(/Nothing is written into your repo/)).toBeInTheDocument();
    expect(calls("import_instructions")).toHaveLength(0);

    await person.click(
      within(pane).getByRole("checkbox", { name: "widget/.cursor/rules/style.mdc" }),
    );
    await person.click(within(pane).getByRole("button", { name: "Add to memory" }));

    await vi.waitFor(() => expect(calls("import_instructions")).toHaveLength(1));
    expect(calls("import_instructions")[0].args).toEqual({
      plane: LOCAL,
      workspace: "widget",
      chosen: [{ repo: "widget", file: "CLAUDE.md", text: "# Rules\n\nRun the tests first.\n" }],
    });
  });

  it("uses only the first hour's words", async () => {
    withInstructions();
    await renderCreate();
    const person = await openRepoByPath(REPO);
    const strip = stripNamed("Tabs");
    await person.click(
      await within(strip).findByRole("tab", { name: /Memory from the repo · widget/ }),
    );

    const pane = await screen.findByRole("region", { name: "Memory from the repo · widget" });
    await within(pane).findByText(/Run the tests first\./);
    // ADR 0072 / V23: no "plane", "harness" or "repository" in what the tab says of its own.
    const own = [...pane.querySelectorAll("p, h2, button, label")]
      .map((one) => one.textContent ?? "")
      .join(" ");
    expect(own).not.toMatch(/plane|harness|repository/i);
  });

  it("shows invisible characters by their code point, and leaves a file with a caution unticked", async () => {
    const { calls } = withInstructions((cmd) =>
      cmd === "repo_instructions"
        ? [
            {
              repo: "widget",
              file: "CLAUDE.md",
              text: "Run\u200b the tests.\n",
              standing: {
                kind: "offered",
                caution: "line 1 holds an invisible character (U+200B)",
              },
            },
          ]
        : undefined,
    );
    await renderCreate();
    const person = await openRepoByPath(REPO);
    const strip = stripNamed("Tabs");
    await person.click(
      await within(strip).findByRole("tab", { name: /Memory from the repo · widget/ }),
    );

    const pane = await screen.findByRole("region", { name: "Memory from the repo · widget" });
    expect(await within(pane).findByText("⟦U+200B⟧", { selector: "mark" })).toBeInTheDocument();
    expect(within(pane).getByText(/holds an invisible character/)).toBeInTheDocument();
    const box = within(pane).getByRole("checkbox", { name: "widget/CLAUDE.md" });
    expect(box).not.toBeChecked();
    expect(within(pane).getByRole("button", { name: "Add to memory" })).toBeDisabled();

    await person.click(box);
    await person.click(within(pane).getByRole("button", { name: "Add to memory" }));
    await waitFor(() => expect(calls("import_instructions")).toHaveLength(1));
    expect(calls("import_instructions")[0].args.chosen).toEqual([
      { repo: "widget", file: "CLAUDE.md", text: "Run\u200b the tests.\n" },
    ]);
  });

  it("reads the files again after a refusal, so the preview is what is on disk", async () => {
    const changed = "Has changed since. Look at it again, then add it.";
    // The file changes on disk at the moment the import is refused; React's development
    // double effect asks for the files twice on mount, so it is not a count of reads.
    let refused = false;
    const { calls } = withInstructions((cmd) => {
      if (cmd === "repo_instructions")
        return refused ? [{ ...FILES[0], text: "# Rules\n\nRun the new tests.\n" }] : [FILES[0]];
      if (cmd === "import_instructions") {
        refused = true;
        throw changed;
      }
      return undefined;
    });
    await renderCreate();
    const person = await openRepoByPath(REPO);
    const strip = stripNamed("Tabs");
    await person.click(
      await within(strip).findByRole("tab", { name: /Memory from the repo · widget/ }),
    );
    const pane = await screen.findByRole("region", { name: "Memory from the repo · widget" });
    await within(pane).findByText(/Run the tests first\./);

    await person.click(within(pane).getByRole("button", { name: "Add to memory" }));

    expect(await within(pane).findByRole("alert")).toHaveTextContent(changed);
    expect(await within(pane).findByText(/Run the new tests\./)).toBeInTheDocument();
    expect(calls("import_instructions")).toHaveLength(1);
  });
});

/**
 * FR-29 (W10): a machine with no harness. The first chat is a tab with each harness's official
 * installer, run in a shell tab on a press; the harness's own login is its own first screen;
 * and a local model server already on the machine is named as the way in with no account.
 * Which installer, where it installs, and what counts as a local server are
 * `purlis_core::noharness`'s, tested there.
 */
describe("no harness found (FR-29)", () => {
  const NOTHING = {
    ...FOUND,
    harnesses: [
      {
        name: "claude",
        title: "Claude Code",
        installed: false,
        signed_in: false,
        installer: "curl -fsSL https://claude.ai/install.sh | bash",
        installer_page: "https://code.claude.com/docs/en/setup",
      },
      {
        name: "codex",
        title: "Codex",
        installed: false,
        signed_in: false,
        installer: "curl -fsSL https://chatgpt.com/codex/install.sh | sh",
        installer_page: "https://github.com/openai/codex",
      },
      {
        name: "opencode",
        title: "opencode",
        installed: false,
        signed_in: false,
        installer: "curl -fsSL https://opencode.ai/install | bash",
        installer_page: "https://opencode.ai/docs/",
      },
    ],
    local_models: [],
  };

  /** A machine with no harness: `found` is what the next look at it finds. */
  function noHarness(found: () => unknown = () => NOTHING) {
    return core((cmd) => {
      if (cmd === "first_run_found") return found();
      // The setup tab looks at harnesses and local models only, never the forge CLIs.
      if (cmd === "harness_setup_found") {
        const all = found() as typeof NOTHING;
        return { harnesses: all.harnesses, local_models: all.local_models };
      }
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first")
        return {
          ...START_OPTIONS,
          profiles: [
            ...START_OPTIONS.profiles,
            { ...START_OPTIONS.profiles[0], name: "codex", kind: "codex", is_default: false },
          ],
        };
      if (cmd === "open_repo")
        return {
          opened: {
            opened: { plane: LOCAL, ask: null },
            workspace: "widget",
            cwd: CLONE,
            harness: null,
            none_installed: true,
            instructions: 0,
          },
          asks_forge: null,
        };
      if (cmd === "open_session") return 7;
      return undefined;
    });
  }

  it("reaches a working chat: the official installer in a shell tab, then the picker", async () => {
    let installed = false;
    const { calls } = noHarness(() =>
      installed
        ? {
            ...NOTHING,
            harnesses: [
              NOTHING.harnesses[0],
              { ...NOTHING.harnesses[1], installed: true },
              NOTHING.harnesses[2],
            ],
          }
        : NOTHING,
    );
    await renderCreate();

    const person = await openRepoByPath(REPO);
    // A machine with no harness meets the guided steps' Pick your harness first (#1817); the
    // project's own tab is where it lands after Skip for now.
    await skipTheHarnessStep(person);

    // Not the picker: there is nothing on this machine it could start.
    const strip = await findStripNamed("Tabs");
    const setup = await within(strip).findByRole("tab", { name: /Set up a harness · widget/ });
    expect(setup).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("dialog", { name: "Start a chat" })).not.toBeInTheDocument();
    const pane = await screen.findByRole("region", { name: "Set up a harness · widget" });
    expect(within(pane).getByRole("heading", { name: "No harness found" })).toBeInTheDocument();
    // Each vendor's own command, shown before it is run.
    expect(
      within(pane).getByText("curl -fsSL https://claude.ai/install.sh | bash"),
    ).toBeInTheDocument();
    expect(calls("open_session")).toHaveLength(0);

    await person.click(within(pane).getByRole("button", { name: "Install Codex" }));

    // The core types its own compiled-in command (V65): the window names the harness, never
    // the words, and nothing it sends is a runnable string.
    await vi.waitFor(() => expect(calls("type_installer")).toHaveLength(1));
    expect(calls("type_installer")[0].args).toEqual({ plane: LOCAL, session: 7, harness: "codex" });
    expect(calls("send_input")).toHaveLength(0);
    // At the project's root, not in the fresh clone, whose own shell hooks never run for it.
    expect(calls("open_session")[0].args).toMatchObject({
      plane: LOCAL,
      program: null,
      cwd: LOCAL,
    });
    const forgeLooks = calls("first_run_found").length;

    // The installer finished in its shell; the operator comes back and looks again.
    installed = true;
    await person.click(within(strip).getByRole("tab", { name: /Set up a harness · widget/ }));
    const back = await screen.findByRole("region", { name: "Set up a harness · widget" });
    await person.click(within(back).getByRole("button", { name: "Check again" }));
    await person.click(await within(back).findByRole("button", { name: "Start a chat" }));
    expect(calls("first_run_found")).toHaveLength(forgeLooks);

    // The picker, as every chat's start (ADR 0022), on the harness just installed: its own
    // login is its first screen.
    const picker = await screen.findByRole("dialog", { name: "Start a chat" });
    await person.click(within(picker).getByRole("button", { name: "Start chat" }));
    await vi.waitFor(() => expect(calls("start_chat")).toHaveLength(1));
    expect(calls("start_chat")[0].args).toMatchObject({
      plane: LOCAL,
      cwd: CLONE,
      profile: "codex",
    });
  });

  it("names a local model server already on the machine as the way in with no account", async () => {
    noHarness(() => ({
      ...NOTHING,
      local_models: [
        { title: "Ollama", base_url: "http://127.0.0.1:11434/v1", harness: "opencode" },
      ],
    }));
    await renderCreate();

    await skipTheHarnessStep(await openRepoByPath(REPO));

    const pane = await screen.findByRole("region", { name: "Set up a harness · widget" });
    const local = await within(pane).findByRole("heading", { name: "A model on this machine" });
    expect(local.parentElement).toHaveTextContent(/Ollama is running on this machine/);
    expect(local.parentElement).toHaveTextContent("http://127.0.0.1:11434/v1");
    expect(local.parentElement).toHaveTextContent(/opencode/);
  });
});
