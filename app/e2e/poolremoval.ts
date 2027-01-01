// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, browser, expect } from "@wdio/globals";
import type { Runner } from "./poolrunner.js";
import { pickInTheList, press } from "./poolsetup.js";
import { leaveSettings, openProjectSettings, settingsAt, settingsShows } from "./settings.js";
import { ask } from "./switching.js";

/**
 * **A pool removed in the window, and what that leaves** (Pool setup's specs): Remove pool… on the
 * pool's own page, its question answered, and then nothing of the pool's: no row here, and no
 * container, volume, claim or pod where it ran, asked of the engine or the cluster itself.
 */

/** The tab named Settings of the pool shown, where Remove pool… stands. */
const POOL_SETTINGS =
  '//*[contains(@class,"pool-detail")]//*[@role="tab"][normalize-space()="Settings"]';
/** A runner stopped and its volume removed, over the fixtures' slow links. */
const REMOVING = 120_000;

/** The name of every pool this machine keeps, as the core says it. */
export async function poolsKept(): Promise<string[]> {
  const kept = await ask<{ pools: { name: string }[]; clusters?: { name: string }[] | null }>(
    "docker_pools",
  );
  return [...kept.pools, ...(kept.clusters ?? [])].map((one) => one.name);
}

/** Removes pool `pool` in Settings › Pools, and waits until nothing of it is left. */
export async function removeThePool(pool: string, runner: Runner): Promise<void> {
  // Something to remove, seen by the same look that finds nothing after.
  expect(runner.holds()).not.toEqual([]);

  await openProjectSettings();
  await settingsAt("you", "Pools");
  await pickInTheList(pool);
  const settings = await $(POOL_SETTINGS);
  await settings.waitForClickable({
    timeout: 30_000,
    timeoutMsg: `pool ${pool}'s page never showed its tab named Settings`,
  });
  await settings.click();
  await press(`Remove pool ${pool}`);

  const question = await $(
    `//*[@role="alertdialog"][contains(normalize-space(),"Remove pool ${pool}?")]`,
  );
  await question.waitForDisplayed({
    timeout: 30_000,
    timeoutMsg: `purlis never asked whether to remove pool ${pool}`,
  });
  const yes = await question.$('.//button[normalize-space()="Remove pool"]');
  await yes.waitForClickable({
    timeout: 30_000,
    timeoutMsg: `the question never offered Remove pool`,
  });
  await yes.click();

  await browser.waitUntil(async () => !(await poolsKept()).includes(pool), {
    timeout: REMOVING,
    interval: 500,
    timeoutMsg: `pool ${pool} is still kept on this machine`,
  });
  await $(`//nav[@aria-label="Your pools"]//button[normalize-space()="${pool}"]`).waitForExist({
    reverse: true,
    timeout: 30_000,
    timeoutMsg: `Settings › Pools still lists ${pool}`,
  });
  let left: string[] = [];
  await browser
    .waitUntil(
      () => {
        left = runner.holds();
        return left.length === 0;
      },
      { timeout: REMOVING, interval: 1_000 },
    )
    .catch(() => {
      throw new Error(`removing pool ${pool} left ${left.join(", ")}`);
    });
  await leaveSettings();
}

/**
 * **For an `after`: what a failed try left of pool `pool`**, taken away by the core so that the
 * next try and the next file start without it. A pool removed already is left alone. It is no
 * part of what is tested, so what it couldn't do is printed and fails nothing.
 */
export async function forgetWhatIsLeftOf(pool: string): Promise<void> {
  try {
    if (await settingsShows()) await leaveSettings();
    if (!(await poolsKept()).includes(pool)) return;
    await ask("remove_docker_pool", {
      name: pool,
      elsewhere: false,
      discarding: [],
      despiteItsCheck: false,
    });
  } catch (trouble) {
    console.warn(`pool ${pool} was left behind: ${String(trouble)}`);
  }
}
