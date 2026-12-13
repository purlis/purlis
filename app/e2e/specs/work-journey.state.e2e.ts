// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { execFileSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { theProjectsFoldersAreAccepted } from "../acting.js";
import { READY, THE_RUNS_GIT_CONFIG, THE_RUNS_GIT_IDENTITY, THE_RUNS_TREE } from "../harness.js";
import { pickAndStart } from "../opening.js";
import { focusWorkspace, runFromThePalette } from "../reach.js";
import { runningIn } from "../running.js";
import { gitConfigForServed, type ServedForge, serveTheForge } from "../servedForge.js";
import { bringChatForward, endChatById } from "../started.js";
import {
  aProjectOfItsOwn,
  ask,
  closeTheProjectsOfItsOwn,
  inFront,
  openFromTheStrip,
  PROJECTS,
} from "../switching.js";

/**
 * **From an issue to its merged request, through the window, on GitHub's fake** (#739's
 * WebDriver spec, #9501).
 *
 * W16's journey (`src-tauri/src/workstart/tests/journey.rs`) walks the same steps through the
 * window's command bodies in-process. Here the fake forge stands behind the built window,
 * served over loopback ({@link serveTheForge}): the Work view lists an issue of `acme/app`,
 * Start a chat on this cuts its branch and starts the chat there, the chat commits (the spec
 * commits for it, in its folder), the Changes view's Push opens the request with `Closes #n`,
 * and the row's card shows the chat running, its request open, its CI failing and then that it
 * needs the person. Merging on the forge closes the issue, and the row reads closed.
 *
 * **Why the state run**: a chat needs the person only once its harness's turn ends, and only the
 * state run's harness reports its `Stop` (`writeReportingShell`). It reports its turn's start as
 * it starts, so the chat runs from its first moment.
 *
 * **Before the start**, the clone has a branch folder of its own (`e2e-side`): the merge watch,
 * whose reads fill the Work view's items, watches only a clone with one (`mergewatch.rs`).
 *
 * Nothing is left behind: the chat ended, the sign-in signed out and the accounts files put back,
 * the run's git config put back, the server ended (the window's calls go back to the recording)
 * and the project of its own closed.
 */

const TITLE = "Fix the login page";
const TOKEN = "pasted-for-the-served-forge";
const CHANGES = '[data-testid="view-pane-charter-changes-alpha"]';

/** git as the person's or the chat's, never the machine's own config. */
function git(dir: string, args: string[]): void {
  execFileSync("git", args, {
    cwd: dir,
    env: {
      ...process.env,
      GIT_CONFIG_NOSYSTEM: "1",
      GIT_CONFIG_GLOBAL: "/dev/null",
      GIT_AUTHOR_NAME: THE_RUNS_GIT_IDENTITY.name,
      GIT_AUTHOR_EMAIL: THE_RUNS_GIT_IDENTITY.email,
      GIT_COMMITTER_NAME: THE_RUNS_GIT_IDENTITY.name,
      GIT_COMMITTER_EMAIL: THE_RUNS_GIT_IDENTITY.email,
    },
    stdio: "ignore",
  });
}

/** The forge accounts file of every config home of the run, with its text, or none where absent. */
function theAccountsFiles(): Map<string, string | undefined> {
  const found = new Map<string, string | undefined>();
  for (const home of readdirSync(THE_RUNS_TREE).filter((one) => one.startsWith("config-"))) {
    const at = join(THE_RUNS_TREE, home);
    if (!statSync(at).isDirectory()) continue;
    for (const dir of readdirSync(at)) {
      if (!statSync(join(at, dir)).isDirectory()) continue;
      const file = join(at, dir, "forge-accounts.json");
      found.set(file, existsSync(file) ? readFileSync(file, "utf8") : undefined);
    }
  }
  return found;
}

function theAccountsFilesAsTheyWere(was: Map<string, string | undefined>): void {
  for (const file of theAccountsFiles().keys()) {
    const text = was.get(file);
    if (text === undefined) rmSync(file, { force: true });
    else writeFileSync(file, text);
  }
}

/** Opens the workspace's Work view. */
async function theWorkView(): Promise<void> {
  await focusWorkspace("alpha");
  await runFromThePalette("Open work", "workspace.work:alpha");
}

/**
 * **Waits until issue `number`'s row shows its chat's card saying `states`**, in the card's own
 * order (needs you, running, request, CI), and says what it showed instead if it never does.
 * The Work model is asked again now and then by a change in the workspace (W6).
 */
async function untilTheCardSays(
  plane: string,
  number: number,
  states: string[],
  timeout = 180_000,
): Promise<void> {
  const row = `[data-testid="work-acme/app#${number}"]`;
  let said: string[] = [];
  let asked = 0;
  try {
    await browser.waitUntil(
      async () => {
        said = await browser.execute(
          (at: string) =>
            [...document.querySelectorAll(`${at} [data-chat-state]`)].map((badge) =>
              (badge.textContent ?? "").trim(),
            ),
          row,
        );
        if (JSON.stringify(said) === JSON.stringify(states)) return true;
        asked += 1;
        if (asked % 10 === 0)
          writeFileSync(join(plane, "workspaces", "alpha", "work-read-again.md"), `${asked}\n`);
        return false;
      },
      { timeout, interval: 500 },
    );
  } catch {
    throw new Error(
      `the card of #${number} never said ${JSON.stringify(states)}; it said ${JSON.stringify(said)}`,
    );
  }
}

/** Presses Push on the change `change` in the Changes view, checks its question, and pushes. */
async function push(change: string, closes: string): Promise<void> {
  await focusWorkspace("alpha");
  await runFromThePalette("Open changes", "workspace.changes:alpha");
  const button = await $(CHANGES).$(`button=Push ${change}…`);
  await button.waitForClickable({
    timeout: 60_000,
    timeoutMsg: `the Changes view never offered Push ${change}…`,
  });
  await button.click();
  const asking = await $('[role="alertdialog"]');
  await asking.waitForDisplayed({ timeout: 20_000 });
  /** Waits for `done`, and says what the question said instead, the question then cancelled. */
  const until = async (
    done: (said: string) => boolean | Promise<boolean>,
    what: string,
    timeout: number,
  ) => {
    let said = "";
    try {
      await browser.waitUntil(
        async () => {
          said = await asking.getText().catch(() => said);
          return await done(said);
        },
        { timeout, interval: 500 },
      );
    } catch {
      await asking
        .$("button=Cancel")
        .click()
        .catch(() => asking.$("button=Close").click())
        .catch(() => undefined);
      throw new Error(`${what}; it said: ${JSON.stringify(said)}`);
    }
  };
  await until((said) => said.includes(closes), `the push question never said ${closes}`, 60_000);
  const yes = await asking.$("button=Push");
  await yes.waitForEnabled({ timeout: 20_000 });
  await yes.click();
  const happened = await asking.$('ul[aria-label="What happened"]');
  await until(async () => happened.isExisting(), "the push never said what happened", 120_000);
  expect(await asking.getText()).not.toMatch(/could not|failed|refused/i);
  await asking.$("button=Close").click();
}

describe("an issue started in the Work view is pushed with Closes and merged (#739, #9501)", function () {
  this.timeout(900_000);

  let forge: ServedForge | undefined;
  let first = "";
  let plane = "";
  let number = 0;
  let branch = "";
  let folder = "";
  let session = 0;
  let request = 0;
  let gitConfigWas = "";
  let accountsWere = new Map<string, string | undefined>();

  before(async () => {
    first = (await ask<string[]>("open_planes"))[0];
    accountsWere = theAccountsFiles();
    gitConfigWas = readFileSync(THE_RUNS_GIT_CONFIG, "utf8");
    const served = await serveTheForge();
    forge = served;
    writeFileSync(THE_RUNS_GIT_CONFIG, gitConfigWas + gitConfigForServed(served.root));
    const issue = (await served.github("POST", "issues", { title: TITLE })) as { number: number };
    number = issue.number;
    branch = `${number}-fix-the-login-page`;
    // Signed in before the project opens: the merge watch resolves a clone's account once.
    await ask("forge_sign_in_with_token", { kind: "github", host: "github.com", token: TOKEN });
    plane = aProjectOfItsOwn(9501, (root) => {
      // The run's profile, as its own project has it: the reporting harness, which tells its
      // turn's start and its Stop.
      copyFileSync(join(first, "charter.local.toml"), join(root, "charter.local.toml"));
      const ws = join(root, "workspaces", "alpha");
      mkdirSync(ws, { recursive: true });
      const clone = join(ws, "app");
      git(ws, ["clone", "--quiet", served.bare, clone]);
      git(clone, ["remote", "set-url", "origin", "https://github.com/acme/app.git"]);
      mkdirSync(join(ws, ".worktrees", "app"), { recursive: true });
      git(clone, [
        "worktree",
        "add",
        "--quiet",
        "-b",
        "e2e-side",
        join(ws, ".worktrees", "app", "e2e-side"),
      ]);
    });
    folder = join(plane, "workspaces", "alpha", ".worktrees", "app", branch);
    await openFromTheStrip(plane);
    await theProjectsFoldersAreAccepted();
    await theWorkView();
  });

  after(async () => {
    const failed: unknown[] = [];
    const step = async (act: () => unknown) => {
      try {
        await act();
      } catch (err: unknown) {
        failed.push(err);
      }
    };
    if (session > 0) await step(() => endChatById(session, plane));
    await step(async () => {
      for (const account of await ask<{ id: string }[]>("forge_accounts"))
        await ask("forge_sign_out", { id: account.id });
    });
    await step(() => theAccountsFilesAsTheyWere(accountsWere));
    await step(() => writeFileSync(THE_RUNS_GIT_CONFIG, gitConfigWas));
    await step(() => forge?.stop());
    await step(closeTheProjectsOfItsOwn);
    await step(async () => {
      await browser.waitUntil(
        async () => {
          if ((await inFront()) === first) return true;
          await browser.execute(
            (strip: string, at: string) =>
              document
                .querySelector<HTMLElement>(`${strip} [role="tab"][data-directory="${at}"]`)
                ?.click(),
            PROJECTS,
            first,
          );
          return false;
        },
        { timeout: 20_000, interval: 250, timeoutMsg: "the launch's project never came back" },
      );
    });
    if (failed.length > 0) throw failed[0];
  });

  it("lists the forge's issue in the Work view", async () => {
    const row = await $(`[data-testid="work-acme/app#${number}"]`);
    await row.waitForDisplayed({
      timeout: 180_000,
      timeoutMsg: `the Work view never listed acme/app#${number}`,
    });
    expect(await row.getText()).toContain(TITLE);
  });

  it("starts a chat on it, on the issue's branch, and the card shows it running", async () => {
    const before = new Set(await runningIn(plane));
    await $(`button[aria-label="Start a chat on this: acme/app#${number}"]`).click();
    await pickAndStart();
    let fresh: number[] = [];
    await browser.waitUntil(
      async () => {
        fresh = (await runningIn(plane)).filter((one) => !before.has(one));
        return fresh.length > 0;
      },
      { timeout: 60_000, interval: 250, timeoutMsg: "Start a chat on this started no chat" },
    );
    expect(fresh).toHaveLength(1);
    session = fresh[0];
    await browser.waitUntil(async () => existsSync(folder), {
      timeout: 60_000,
      timeoutMsg: `the issue's branch was never cut at ${folder}`,
    });
    await theWorkView();
    await untilTheCardSays(plane, number, ["Running"]);
  });

  it("pushes the chat's commit with Closes, and the card shows its request", async () => {
    writeFileSync(join(folder, "login.rs"), "pub fn login() {}\n");
    git(folder, ["add", "login.rs"]);
    git(folder, ["commit", "--quiet", "-m", TITLE]);
    await push(branch, `Closes #${number}`);
    const pulls = (await forge?.github("GET", `pulls?state=all&head=acme:${branch}`)) as {
      number: number;
      body: string | null;
    }[];
    expect(pulls).toHaveLength(1);
    expect((pulls[0].body ?? "").split(`Closes #${number}`)).toHaveLength(2);
    request = pulls[0].number;
    await theWorkView();
    await untilTheCardSays(plane, number, ["Running", `PR #${request} open`]);
  });

  it("pushes again once CI fails on the branch, keeps the one request, and the card shows CI failing", async () => {
    await forge?.ciOnPush(branch, "test", "failure");
    writeFileSync(join(folder, "login.rs"), "pub fn login() -> bool { true }\n");
    git(folder, ["commit", "--quiet", "-am", "Check the password"]);
    await push(branch, `Closes #${number}`);
    const pulls = (await forge?.github("GET", `pulls?state=all&head=acme:${branch}`)) as unknown[];
    expect(pulls).toHaveLength(1);
    await theWorkView();
    await untilTheCardSays(plane, number, ["Running", `PR #${request} open`, "CI failing"]);
  });

  it("shows the chat needing the person once its turn ends", async () => {
    await bringChatForward(session);
    const pane = `[data-testid="pane"][data-session="${session}"]`;
    await $(pane).click();
    // Through the terminal's own hidden input, as `chat.state.e2e.ts` releases its harness.
    await $(`${pane} .xterm-helper-textarea`).addValue("\n");
    await browser.waitUntil(
      async () => (await $(`${pane} .xterm-rows`).getText()).includes(READY),
      { timeout: 60_000, interval: 250, timeoutMsg: "the harness never finished its turn" },
    );
    await theWorkView();
    await untilTheCardSays(plane, number, ["Needs you", `PR #${request} open`, "CI failing"]);
  });

  it("reads the issue closed once its request is merged on the forge", async () => {
    await forge?.github("PUT", `pulls/${request}/merge`, { merge_method: "merge" });
    const issue = (await forge?.github("GET", `issues/${number}`)) as { state: string };
    expect(issue.state).toBe("closed");
    await theWorkView();
    await $('//*[@role="radio"][contains(normalize-space(), "Closed")]').click();
    const row = await $(`[data-testid="work-acme/app#${number}"]`);
    await browser.waitUntil(
      async () => (await row.isExisting()) && (await row.getText()).includes("closed"),
      {
        timeout: 240_000,
        interval: 1_000,
        timeoutMsg: `the Work view never read acme/app#${number} closed`,
      },
    );
    expect(await forge?.unknown()).toEqual([]);
  });
});
