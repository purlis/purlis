// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { appStateOf, press, theProjectsFoldersAreAccepted, untilSays } from "../acting.js";
import {
  aGitHubTokenCheck,
  aGitLabTokenCheck,
  anIssuePaneRead,
  anIssueSave,
  noForgeAnswers,
  theForgeAnswers,
} from "../recordedForge.js";
import { THE_RUNS_TREE } from "../harness.js";
import { focusWorkspace, runFromThePalette } from "../reach.js";
import {
  aProjectOfItsOwn,
  ask,
  closeTheProjectsOfItsOwn,
  inFront,
  openFromTheStrip,
  PROJECTS,
} from "../switching.js";

/**
 * **An issue's detail pane in the Work view, edited on both forges** (W12, #738's e2e).
 *
 * #738's two boxes, in the built window:
 *
 * - **An issue's body, labels and milestone are edited from purlis on both forges**: on GitLab,
 *   then on GitHub, the pane's Edit, a new description, labels and an open milestone, and Save.
 *   The forge is recorded (`recordedForge.ts`, the core's `forge_contract` recordings of
 *   `acme/api#12`): the save is answered only where the window sends exactly the change's fields,
 *   in the adapter's order, so a field too many or too few fails the spec. The pane then draws
 *   what the forge answered.
 * - **A user without triage rights sees no label control**: the item cache says the person may
 *   neither push to nor triage the GitHub repo, and its pane has no Edit and no label box.
 *
 * **The item cache is written by the spec** (W3a's file, `work/cache.rs`): its fill reads the
 * forge from the time of day, which no recording can match, and the workspace's clones have no
 * branch folder, so no fill runs over it. It is where the rights the pane is drawn by come from,
 * as the fill would have kept them.
 *
 * Nothing is left behind: both accounts are signed out, the recording taken back, and the project
 * of its own closed. It starts no chat. **The accounts file is put back as it was**: a sign-out
 * keeps the account on the list, signed out (ADR 0077 §3), and a later spec on github.com or
 * gitlab.com would read "Your sign-in … has ended" where a machine with no account says "Not
 * signed in" (`your-repos.e2e.ts`).
 */

const PANE = 'section[data-testid="work-detail"]';
const GITHUB_TITLE = "Port the picker, on GitHub";
const GITLAB_TITLE = "Port the picker, on GitLab";
const BODY = "Port the picker to React.\n\nKeys stay as they are.";
const CHANGE = { body: BODY, labels: ["bug"], milestone: "M4" };
const TOKEN = "pasted-for-the-recorded-forge";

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

/** Puts every accounts file back as `was` had it: its text, or no file where there was none. */
function theAccountsFilesAsTheyWere(was: Map<string, string | undefined>): void {
  for (const file of theAccountsFiles().keys()) {
    const text = was.get(file);
    if (text === undefined) rmSync(file, { force: true });
    else writeFileSync(file, text);
  }
}

/** Presses the tab of the project at `path`. */
async function theTabOf(path: string): Promise<void> {
  await browser.execute(
    (strip: string, at: string) =>
      document.querySelector<HTMLElement>(`${strip} [role="tab"][data-directory="${at}"]`)?.click(),
    PROJECTS,
    path,
  );
}

/** git for the project's clones: never the machine's own config. */
function git(dir: string, args: string[]): void {
  execFileSync("git", args, {
    cwd: dir,
    env: { ...process.env, GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null" },
    stdio: "ignore",
  });
}

/** A clone at `workspaces/alpha/<name>` whose `origin` is `url`, with no branch folder. */
function aClone(plane: string, name: string, url: string): void {
  const at = join(plane, "workspaces", "alpha", name);
  mkdirSync(at, { recursive: true });
  git(at, ["init", "--quiet", "--initial-branch=main"]);
  git(at, ["remote", "add", "origin", url]);
}

type Rights = { push: boolean; triage: boolean };

/**
 * **The item cache's file for `place`**, as W3a's fill writes it (`work/cache.rs`), holding issue
 * 12 titled `title`, with the person's `rights` on the repo.
 */
function cached(plane: string, place: string, title: string, url: string, rights: Rights): void {
  const dir = join(dirname(dirname(appStateOf(plane))), "item-cache");
  mkdirSync(dir, { recursive: true });
  const file = join(dir, `${createHash("sha256").update(place).digest("hex")}.json`);
  writeFileSync(
    file,
    JSON.stringify({
      v: 1,
      place,
      cursor: null,
      rights,
      visibility: "private",
      read_at: "2026-12-11T09:00:00Z",
      items: [
        {
          key: `${place}#12`,
          title,
          state: "open",
          labels: ["ws:alpha"],
          milestone: { title: "v1", due: null },
          assignees: [],
          updated_at: "2026-12-10T09:00:00Z",
          url,
        },
      ],
    }),
  );
}

const GITHUB = "github:github.com/acme/api";
const GITLAB = "gitlab:gitlab.com/acme/api";

function theGitHubRepoIs(plane: string, rights: Rights): void {
  cached(plane, GITHUB, GITHUB_TITLE, "https://github.com/acme/api/issues/12", rights);
}

/** Opens the row titled `title` in its detail pane, and waits for its description. */
async function openTheRow(title: string, said: string): Promise<void> {
  const row = await $(`//*[@role="row"][.//*[normalize-space()="${title}"]]`);
  await row.waitForDisplayed({
    timeout: 60_000,
    timeoutMsg: `the Work view never listed ${title}`,
  });
  await row.doubleClick();
  await untilSays(PANE, title);
  await untilSays(PANE, said, true, 60_000);
}

/** Edits the open pane to `CHANGE` and saves it to `forge`. */
async function editAndSave(forge: "GitHub" | "GitLab"): Promise<void> {
  await press(PANE, "Edit");
  const labels = await $(`${PANE} [data-testid="work-detail-labels-field"]`);
  await labels.waitForDisplayed({ timeout: 20_000 });
  await labels.clearValue();
  await labels.setValue(CHANGE.labels.join(", "));
  await $(`${PANE} [data-testid="work-detail-milestone-field"]`).click();
  const option = await $(`//*[@role="option"][normalize-space()="${CHANGE.milestone}"]`);
  await option.waitForDisplayed({ timeout: 20_000 });
  await option.click();
  const body = await $(`${PANE} [data-testid="work-detail-body-field"]`);
  await body.clearValue();
  await body.setValue(BODY);
  await press(PANE, `Save to ${forge}`);
  await untilSays(`${PANE} [data-testid="work-detail-labels"]`, "bug", true, 60_000);
  await untilSays(`${PANE} [data-testid="work-detail-milestone"]`, CHANGE.milestone);
  await untilSays(`${PANE} [data-testid="work-detail-body"]`, "Keys stay as they are.");
  expect(await $(PANE).getText()).not.toContain("Not saved.");
}

describe("an issue's detail pane in the Work view, on both forges (#738)", function () {
  this.timeout(600_000);

  let first = "";
  let plane = "";
  /** The run's accounts files before the spec signed in, to put back. */
  let accountsWere = new Map<string, string | undefined>();

  before(async () => {
    first = (await ask<string[]>("open_planes"))[0];
    accountsWere = theAccountsFiles();
    plane = aProjectOfItsOwn(738, (root) => {
      aClone(root, "api", "https://github.com/acme/api.git");
      aClone(root, "api-lab", "https://gitlab.com/acme/api.git");
    });
    await openFromTheStrip(plane);
    await theProjectsFoldersAreAccepted();
    // One forge at a time: both token checks ask `user`, which one recording answers once.
    theForgeAnswers(aGitHubTokenCheck());
    await ask("forge_sign_in_with_token", { kind: "github", host: "github.com", token: TOKEN });
    theForgeAnswers(aGitLabTokenCheck());
    await ask("forge_sign_in_with_token", { kind: "gitlab", host: "gitlab.com", token: TOKEN });
    theForgeAnswers([
      ...anIssuePaneRead("github"),
      ...anIssuePaneRead("gitlab"),
      ...anIssueSave("github", CHANGE),
      ...anIssueSave("gitlab", CHANGE),
    ]);
    theGitHubRepoIs(plane, { push: false, triage: false });
    cached(plane, GITLAB, GITLAB_TITLE, "https://gitlab.com/acme/api/-/issues/12", {
      push: true,
      triage: true,
    });
    await focusWorkspace("alpha");
    await runFromThePalette("Open work", "workspace.work:alpha");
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
    await step(async () => {
      for (const account of await ask<{ id: string }[]>("forge_accounts"))
        await ask("forge_sign_out", { id: account.id });
    });
    // After the sign-out, which deletes the tokens: the signed-out records go with the file.
    await step(() => theAccountsFilesAsTheyWere(accountsWere));
    noForgeAnswers();
    await step(closeTheProjectsOfItsOwn);
    await step(async () => {
      await browser.waitUntil(
        async () => {
          if ((await inFront()) === first) return true;
          await theTabOf(first);
          return false;
        },
        { timeout: 20_000, interval: 250, timeoutMsg: "the launch's project never came back" },
      );
    });
    if (failed.length > 0) throw failed[0];
  });

  it("a user without triage rights sees no label control", async () => {
    await openTheRow(GITHUB_TITLE, "What the todo said.");
    await untilSays(`${PANE} [data-testid="work-detail-labels"]`, "ws:alpha");
    expect(await $(`${PANE} [data-testid="work-detail-labels-field"]`).isExisting()).toBe(false);
    const edit = await browser.execute(
      (pane: string) =>
        [...document.querySelectorAll(`${pane} button`)].some(
          (one) => (one.textContent ?? "").trim() === "Edit",
        ),
      PANE,
    );
    expect(edit).toBe(false);
  });

  it("edits an issue's body, labels and milestone on GitLab", async () => {
    await openTheRow(GITLAB_TITLE, "What the todo said.");
    await editAndSave("GitLab");
  });

  it("edits an issue's body, labels and milestone on GitHub, once the person may", async () => {
    theGitHubRepoIs(plane, { push: true, triage: true });
    // A change in the project asks the Work model again (W6), which reads the new rights.
    writeFileSync(join(plane, "workspaces", "alpha", "rights-read-again.md"), "#738\n");
    await openTheRow(GITHUB_TITLE, "What the todo said.");
    await browser.waitUntil(
      async () =>
        browser.execute(
          (pane: string) =>
            [...document.querySelectorAll(`${pane} button`)].some(
              (one) => (one.textContent ?? "").trim() === "Edit",
            ),
          PANE,
        ),
      { timeout: 90_000, interval: 500, timeoutMsg: "the pane never offered Edit" },
    );
    await editAndSave("GitHub");
  });
});
