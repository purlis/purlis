// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, browser, expect } from "@wdio/globals";
import { appStateOf, projectRoot, unapproved } from "../acting.js";
import {
  closesTheTabsItOpens,
  endTheSessionsStartedSince,
  focusWorkspace,
  runFromThePalette,
} from "../reach.js";
import { studioPage } from "../studio.js";
import { openTheStatusCard } from "../reading.js";
import { projectInFront, runningIn } from "../running.js";
import { wrapsClaudeCode } from "../harness.js";

/**
 * **Approve and start, in place** (#3942), in the built app against the real core: the Skill
 * studio's Try it starts its chat in the core, without the new-chat picker, and the core refuses a
 * profile nobody approved on this machine. The refusal's notice offers Approve and start…, whose
 * question shows the profile's command in the picker's sentence; its answer approves that line
 * and starts the chat that was asked for.
 *
 * The profile is one this spec declares, named for it alone, and its approval is taken out of
 * the project's record before it starts (`unapproved`), so nobody has approved it whichever spec
 * ran first: a fresh app's case. It runs the `scenario` profile's program. **It leaves the
 * window, the project, its Local file and its record of approvals as it found them.**
 */

const PROFILE = "e2e-studio-approval";
const NAME = "e2e-approve-in-place-probe";
/**
 * **Its offer, on the status bar's card**: the newest Skill studio start's refusal there, by the
 * box its result is drawn in (`ActionResultNotice`'s `data-from`). Not by its `data-cause`, which
 * is on the notice's sentence alone, beside its ways and not around them, so nothing under it is
 * ever a button (#8873): `SkillChatApproval.test.tsx` holds the same XPath against the card's
 * drawing. A curation action's refusal an earlier spec left stands on the card too (#8823), and
 * the newest is first.
 */
const OFFER =
  '(//*[@data-chip="status/bar/notices"]//*[@data-from="skill-chat"]//button[contains(., "Approve and start…")])[1]';

/** A draft id, as the core names a draft's folder: sixteen hex characters. */
const ID = "e2e0000000003942";

/** Puts a draft of a new project skill where the app keeps a chat's draft. */
function drafted(state: string): void {
  const at = join(state, "skill-drafts", ID);
  mkdirSync(join(at, "files"), { recursive: true });
  writeFileSync(
    join(at, "files", "SKILL.md"),
    `---\nname: ${NAME}\ndescription: Probes Approve and start.\n---\n\nSay that the probe ran.\n`,
  );
  writeFileSync(
    join(at, "draft.json"),
    JSON.stringify({
      level: { at: "Project", local: false },
      folder: NAME,
      chat: 1,
      bases: { "SKILL.md": null },
    }),
  );
}

/**
 * `local`, with a profile `PROFILE` that runs what its `scenario` profile runs. Once only: a
 * retry after an `after` that never put the file back found the profile there, and a second
 * table of the same name left a Local file no spec after it could start a chat in (#8823).
 */
function withTheProfile(local: string): string {
  if (local.includes(`[harness.${PROFILE}]`)) return local;
  const scenario = /\[harness\.scenario\]\n((?:[^[\n][^\n]*\n|\n)*)/.exec(local);
  if (scenario === null) throw new Error("the project's Local file declares no scenario profile");
  return `${local.endsWith("\n") ? local : `${local}\n`}\n[harness.${PROFILE}]\n${scenario[1].trimEnd()}\n`;
}

/**
 * **Not on Linux**, where every sandboxed Claude Code chat runs inside purlis's wrap, on a
 * sandbox-only profile (ADR 0067 as amended 2026-11-10): Try it starts its chat sandboxed, so a
 * profile a project declares, the only kind that asks for an approval, starts none there. The
 * approval in place is the same on every system, and macOS runs it.
 */
const describeHere = wrapsClaudeCode() ? describe.skip : describe;

describeHere("a Skill studio start refused for its profile's approval", function () {
  this.timeout(180_000);

  let root = "";
  let state = "";
  let plane = "";
  /** The Local file as it was, or `null` where there was none. */
  let local: string | null = null;
  let wereRunning: number[] = [];
  /** Puts the project's record of approved profiles back as it was. */
  let approvalsBack = () => {};

  // Hooks of a kind run in the order they are registered: the strip is read once alpha is
  // focused, and its view tabs are closed once the chats are ended, before the draft and the
  // Local file are put back.
  before(async () => {
    root = await projectRoot();
    state = appStateOf(root);
    await focusWorkspace("alpha");
  });

  after(async () => {
    // A dialog a failure left up is over the title bar's ⌄, and a hook that fails here skips
    // the ones that put the draft and the Local file back (#8823).
    for (let left = 0; left < 3; left++) {
      const up = await $('[role="dialog"], [role="alertdialog"]')
        .isExisting()
        .catch(() => false);
      if (!up) break;
      await browser.keys(["Escape"]);
    }
    await endTheSessionsStartedSince(wereRunning);
    await focusWorkspace("alpha");
  });

  closesTheTabsItOpens();

  before(async () => {
    plane = await projectInFront();
    wereRunning = await runningIn(plane);
    const file = join(root, "charter.local.toml");
    local = existsSync(file) ? readFileSync(file, "utf8") : null;
    approvalsBack = unapproved(root, PROFILE);
    writeFileSync(file, withTheProfile(local ?? ""));
    drafted(state);
  });

  after(() => {
    rmSync(join(state, "skill-drafts", ID), { recursive: true, force: true });
    if (root === "") return;
    const file = join(root, "charter.local.toml");
    if (local === null) rmSync(file, { force: true });
    else writeFileSync(file, local);
    approvalsBack();
  });

  it("offers Approve and start, showing what it runs, and starts the chat asked for", async () => {
    await runFromThePalette("Open Skill studio", "skills.studio");
    await studioPage("Drafts");
    const draft = await $(`[data-testid="draft-${NAME}"]`);
    await draft.waitForExist({ timeout: 20_000 });
    await draft.click();

    // Try it on the profile nobody approved. The picker must say it before Try it is pressed:
    // left on "Where it was drafted", Try it starts on another profile, which may be approved
    // already, and then no refusal comes at all.
    const page = await $('[data-testid="skill-studio-draft"]');
    const picker = await page.$(".skill-draft-try button");
    await picker.click();
    const option = await $(`//*[@role="option"][contains(., "${PROFILE}")]`);
    await option.waitForClickable({ timeout: 20_000 });
    await option.click();
    await browser.waitUntil(async () => (await picker.getText()).includes(PROFILE), {
      timeout: 20_000,
      timeoutMsg: `Try it's picker never said ${PROFILE}`,
    });
    await page.$("button=Try it").click();

    // Refused, with the approval offered beside the refusal; nothing started. The refusal pops
    // from the status bar's Notices item (#3653), on its card; the Notices centre lists it too,
    // earlier in the page's order, where its copy can stand out of its list's sight.
    // No card pops by itself (#6004): the refusal waits behind the Notices item's dot, whose
    // press shows its card, as a person opens it. The card lists every refusal still standing,
    // so the offer is this start's (`OFFER`).
    await openTheStatusCard();
    const offer = await $(OFFER);
    await offer.waitForClickable({ timeout: 30_000 }).catch(async () => {
      throw new Error(
        `the refusal offered no Approve and start…; the card said: ${await theCardSaid()}; chats started: ${
          (await runningIn(plane)).filter((one) => !wereRunning.includes(one)).length
        }`,
      );
    });
    expect(await runningIn(plane)).toEqual(wereRunning);
    await offer.click();

    // The question shows the command it approves, as the picker does.
    const ask = await $('[role="alertdialog"]');
    await ask.waitForDisplayed({ timeout: 20_000 });
    await expect(ask).toHaveText(new RegExp(`Approve ${PROFILE}\\?`));
    await expect(ask.$("p.approve code")).toHaveText(/claude-stand-in/);
    await ask.$("button=Approve and start").click();

    await browser.waitUntil(
      async () => (await runningIn(plane)).some((one) => !wereRunning.includes(one)),
      { timeout: 30_000, timeoutMsg: "Approve and start started no chat" },
    );
  });
});

/** **What the status bar's card says**, each notice on it, newest first, for a miss to name. */
async function theCardSaid(): Promise<string> {
  const said = await browser.execute(() =>
    [...document.querySelectorAll<HTMLElement>('[data-chip="status/bar/notices"] [data-from]')].map(
      (one) => `${one.getAttribute("data-from") ?? ""}: ${(one.textContent ?? "").trim()}`,
    ),
  );
  return said.length === 0 ? "nothing (no card up)" : said.join(" | ");
}
