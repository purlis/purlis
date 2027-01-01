// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, expect } from "@wdio/globals";
import process from "node:process";
import { openThroughTheTrustQuestion } from "../opening.js";
import { inTheFirstWorkspace, twoChatsRunACommand } from "../poolchats.js";
import { forgetWhatIsLeftOf, removeThePool } from "../poolremoval.js";
import { DOCKER, anImageToDownload, onAnEngine } from "../poolrunner.js";
import {
  BEING_MADE,
  MAKING,
  TRYING,
  goOnWithTheSetup,
  on,
  pickInTheList,
  press,
  pressTheOneOf,
  tabsAdded,
  theStepSays,
  typeTheTeamsImage,
  untilTheStepSays,
  watchTheTabs,
} from "../poolsetup.js";
import { closeTheViewTabsOpenedSince, runFromThePalette, tabNames } from "../reach.js";
import { leaveSettings } from "../settings.js";
import { ask } from "../switching.js";

/**
 * **Pool setup's Docker path, walked in the real window** (#4985, #4484's first acceptance
 * criterion): from Add a pool… to Try it's last screen, each step's main button pressed, against
 * this machine's Docker and a pool of the runner image this build makes. Nothing is typed into a
 * terminal, and no tab is opened but Pool setup itself and Try it's own chat (Settings, shown to
 * reach the pool's row, is no tab): a step that needed a shell would fail here.
 *
 * Forge sign-in is the one step not set up: its main button signs in to GitHub, which no run
 * reaches, so it is skipped, as a project with no repo skips it (ruling C on #4469). Its skip is
 * what makes the last screen read "works, except for this".
 *
 * On the way, an image that isn't in its registry is refused and another given. Settings is left
 * while the pool is being made and opened again, as a person who looks at something else meanwhile
 * does.
 *
 * **A run of its own** (`wdio.pool.conf.ts`), on Linux's scenario job alone, which has Docker.
 */

// Its own for each try: a retry finds the pool the first try made still there.
const POOL = `scenario-pool-${process.pid}`;
/** The runner image, by digest, in the job's own registry (`wdio.pool.conf.ts`). */
const IMAGE = process.env.PURLIS_E2E_POOL_IMAGE ?? "";
/** The same image's name, by a digest its registry doesn't have. */
const NO_SUCH_IMAGE = IMAGE.replace(/[0-9a-f]{64}$/, "0".repeat(64));

describe("Pool setup on Docker", () => {
  let wereOpen: string[] | null = null;
  const runner = onAnEngine(DOCKER, POOL);
  let download: ReturnType<typeof anImageToDownload>;

  before(() => {
    expect(IMAGE).toMatch(/@sha256:[0-9a-f]{64}$/);
    download = anImageToDownload(IMAGE);
  });

  after(async () => {
    // First: the specs after this one pull from the registry too.
    download.letGo();
    await forgetWhatIsLeftOf(POOL);
    await leaveSettings();
    if (wereOpen !== null) await closeTheViewTabsOpenedSince(wereOpen);
  });

  it("walks from Add a pool to a real chat started on the pool, with no terminal", async () => {
    await openThroughTheTrustQuestion({ within: 5_000, ifAsked: true });
    wereOpen = await tabNames();
    await watchTheTabs();

    await runFromThePalette("Add a pool", "pool.add");

    // Where chats run: Docker, as purlis recommends.
    await on("Where chats run");
    await press("Continue with Docker");

    // Pool: its name, the runner image this build makes, and Create.
    await on("Pool");
    const name = await $("aria/Name");
    await name.waitForDisplayed();
    await name.setValue(POOL);

    // Refused: no registry has an image of this digest. purlis says so and makes nothing, and the
    // step is there to try again on.
    await typeTheTeamsImage(NO_SUCH_IMAGE);
    await press("Create the pool");
    await untilTheStepSays(["The pool wasn't made"], MAKING);
    expect(runner.holds()).toEqual([]);

    // The second try, of an image that is there.
    await typeTheTeamsImage(download.image);

    // Settings is left while the pool is being made, and opened again: the same setup, which still
    // says it is being made and asks for no pool again, then goes on by itself to the next step.
    download.hold();
    await press("Create the pool");
    await untilTheStepSays(BEING_MADE);
    await leaveSettings();
    await goOnWithTheSetup();
    await on("Pool");
    await untilTheStepSays(BEING_MADE);
    expect(await $("aria/Name").isExisting()).toBe(false);
    download.letGo();

    // Sign-ins, once the pool and its runner are made: the project's profile, ticked for it,
    // kept on the runner, which says it is signed in. The button reads as what it will do.
    await on("Sign-ins", MAKING);
    // One pool, with one runner: a container and its home volume.
    expect(runner.holds()).toHaveLength(2);
    expect(
      (await ask<{ pools: { name: string }[] }>("docker_pools")).pools.filter(
        (one) => one.name === POOL,
      ),
    ).toHaveLength(1);
    await pressTheOneOf(["Sign in 1 profile", "Save and continue", "Continue"], MAKING);
    await on("Forge sign-in", MAKING);

    // #10265: the pool made is in the list, where nothing offers to set it up again, and New pool
    // comes back to this setup where it was.
    await pickInTheList(POOL);
    // Its tabs, on whichever a pool was last left in.
    await $(`aria/Pool ${POOL}`).waitForDisplayed({ timeout: 30_000 });
    for (const offer of [`Finish setup of pool ${POOL}`, `Open setup of pool ${POOL}`])
      expect(await $(`aria/${offer}`).isExisting()).toBe(false);
    await pickInTheList("New pool");

    // Forge sign-in: skipped (above).
    await on("Forge sign-in", MAKING);
    await press("Skip for now");

    // Try it: a real chat on the pool, seen to start by its harness's start hook, then closed.
    await on("Try it");
    await press("Start a test chat");
    // Forge sign-in was skipped, so it reads "works, except for this", never "is ready".
    await $(`aria/${POOL} works, except for this`)
      .waitForDisplayed({ timeout: TRYING, interval: 1_000 })
      .catch(async () => {
        throw new Error(`Try it never passed: ${await theStepSays()}`);
      });
    await expect($("aria/" + `Open a chat on ${POOL}`)).toBeClickable();

    // Closed, the setup leaves the page on the pool it made (#10265).
    await press("Close setup");
    await $(`aria/About pool ${POOL}`).waitForDisplayed({ timeout: 30_000 });

    // No step opened a shell, or any tab but Try it's chat: Settings is no tab (#10011), and a pool
    // is set up in it (#10265). Left first, so the strip is read.
    await leaveSettings();
    const added = await tabsAdded();
    expect(added.filter((tab) => !tab.startsWith("Try it on"))).toEqual([]);
  });

  it("runs a command typed in each of two chats on it at once", async () => {
    await inTheFirstWorkspace(() => twoChatsRunACommand(POOL, runner));
  });

  it("is removed in Settings › Pools, and nothing of it is left where it ran", async () => {
    await removeThePool(POOL, runner);
  });
});
