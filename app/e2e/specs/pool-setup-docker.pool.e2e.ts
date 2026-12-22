// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, expect } from "@wdio/globals";
import process from "node:process";
import { openThroughTheTrustQuestion } from "../opening.js";
import {
  MAKING,
  TRYING,
  on,
  press,
  pressTheOneOf,
  tabsAdded,
  theStepSays,
  typeTheTeamsImage,
  watchTheTabs,
} from "../poolsetup.js";
import { closeTheViewTabsOpenedSince, runFromThePalette, tabNames } from "../reach.js";
import { leaveSettings } from "../settings.js";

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
 * **A run of its own** (`wdio.pool.conf.ts`), on Linux's scenario job alone, which has Docker.
 */

const POOL = "scenario-pool";
/** The runner image, by digest, in the job's own registry (`wdio.pool.conf.ts`). */
const IMAGE = process.env.PURLIS_E2E_POOL_IMAGE ?? "";
describe("Pool setup on Docker", () => {
  let wereOpen: string[] | null = null;

  after(async () => {
    await leaveSettings();
    if (wereOpen !== null) await closeTheViewTabsOpenedSince(wereOpen);
  });

  it("walks from Add a pool to a real chat started on the pool, with no terminal", async () => {
    expect(IMAGE).toMatch(/@sha256:[0-9a-f]{64}$/);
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
    await typeTheTeamsImage(IMAGE);
    await press("Create the pool");

    // Sign-ins, once the pool and its runner are made: the project's profile, ticked for it,
    // kept on the runner, which says it is signed in. The button reads as what it will do.
    await on("Sign-ins", MAKING);
    await pressTheOneOf(["Sign in 1 profile", "Save and continue", "Continue"], MAKING);
    await on("Forge sign-in", MAKING);

    // #9925: Add a pool, with this pool's setup unfinished, starts a new pool at its first step,
    // never this one's, and offers no Start over. This pool's row in Settings › Pools offers
    // Finish setup, which comes back to this setup at its first step not done.
    await runFromThePalette("Add a pool", "pool.add");
    await on("Where chats run");
    expect(await $("aria/Start over").isExisting()).toBe(false);
    await runFromThePalette("Your settings: Pools", "settings.group:you.machine.pools");
    await press(`Finish setup of pool ${POOL}`);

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

    // A real chat started on the pool, so its setup is finished: its row offers Open setup, and
    // no Finish setup (#9925).
    await runFromThePalette("Your settings: Pools", "settings.group:you.machine.pools");
    await $(`aria/Open setup of pool ${POOL}`).waitForDisplayed({ timeout: 30_000 });
    expect(await $(`aria/Finish setup of pool ${POOL}`).isExisting()).toBe(false);

    // No step opened a shell, or any tab but its own and Try it's chat. Settings, shown to reach
    // the pool's row, is no tab (#10011): left first, so the strip is read.
    await leaveSettings();
    // The watch saw the walk: Pool setup's own tab is among what it saw added.
    const added = await tabsAdded();
    expect(added).toContain("Pool setup");
    expect(added.filter((tab) => tab !== "Pool setup" && !tab.startsWith("Try it on"))).toEqual([]);
  });
});
