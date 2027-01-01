// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { $, expect } from "@wdio/globals";
import process from "node:process";
import { openThroughTheTrustQuestion } from "../opening.js";
import { inTheFirstWorkspace, twoChatsRunACommand } from "../poolchats.js";
import { forgetWhatIsLeftOf, removeThePool } from "../poolremoval.js";
import {
  MAKING,
  TRYING,
  on,
  press,
  pressTheOneOf,
  tabsAdded,
  theStepSays,
  trustTheMachineOnTheMergedPage,
  typeTheTeamsImage,
  untilTheStepSays,
  watchTheTabs,
} from "../poolsetup.js";
import { DOCKER_THERE, onAnEngine } from "../poolrunner.js";
import { leaveSettings } from "../settings.js";
import { closeTheViewTabsOpenedSince, runFromThePalette, tabNames } from "../reach.js";

/**
 * **Pool setup's path to Docker on another machine over Docker's TLS API, walked in the real
 * window** (#6267, ADR 0123 §2–§4): from Add a pool… to Try it's last screen against the fixture of
 * `tests/remote-docker/up.sh`, docker:dind serving TLS on its port 2376 with the CA it generated.
 * Where takes Another machine with Docker; Connect takes Docker's API over TLS, the machine's
 * address and its CA, certificate and key under Options, reads the CA with Connect to and trusts
 * it. A CA that signed nothing of the machine's is given first, which Connect refuses by name, and
 * the machine is named again on the same page. The pool's runner is made there, looked for on that
 * machine itself, and a real chat starts on it. Nothing is typed into a terminal.
 *
 * **In Pool setup's own run** (`wdio.pool.conf.ts`), on Linux's scenario job, which serves the
 * fixture. Without it the spec says so and fails: that job always serves one.
 */

// Its own for each try: a retry finds the pool the first try made still there.
const POOL = `scenario-remote-tls-${process.pid}`;
/** The runner image, by digest, in the registry inside dind (`tests/remote-docker/up.sh`). */
const IMAGE = process.env.PURLIS_E2E_REMOTE_POOL_IMAGE ?? "";
/** dind's client files, as `up.sh` copied them to this machine. */
const FILES = process.env.REMOTE_DOCKER_TEST_TLS_DIR ?? "";
/** The machine, as a person types it: dind's TLS port. */
const ADDRESS = "localhost:2376";

/** Types the machine's address and its three files, the CA's being `ca`, then presses Connect to. */
async function nameTheMachine(ca: string): Promise<void> {
  const address = await $("aria/The machine's address");
  await address.waitForDisplayed({ timeout: 30_000 });
  await address.setValue(ADDRESS);
  const authority = await $("aria/Authority (CA) file");
  if (!(await authority.isDisplayed().catch(() => false))) await press("Options");
  await authority.waitForDisplayed();
  await authority.setValue(ca);
  await (await $("aria/Certificate")).setValue(`${FILES}/cert.pem`);
  await (await $("aria/Key")).setValue(`${FILES}/key.pem`);
  await press("Connect to localhost", MAKING);
}

describe("Pool setup on Docker on another machine, over TLS", () => {
  let wereOpen: string[] | null = null;
  const runner = onAnEngine(DOCKER_THERE, POOL);

  after(async () => {
    await forgetWhatIsLeftOf(POOL);
    if (wereOpen !== null) await closeTheViewTabsOpenedSince(wereOpen);
  });

  it("walks from Add a pool to a real chat on a machine reached over TLS, with no terminal", async () => {
    expect(IMAGE).toMatch(/@sha256:[0-9a-f]{64}$/);
    expect(FILES).not.toBe("");
    await openThroughTheTrustQuestion({ within: 5_000, ifAsked: true });
    wereOpen = await tabNames();
    await watchTheTabs();

    await runFromThePalette("Add a pool", "pool.add");

    await on("Where chats run");
    await press("Another machine with Docker");
    await press("Set up Docker on another machine");

    // Connect: Docker's API over TLS, the address, then the files under Options.
    await on("Connect");
    const tls = await $("aria/Docker's API over TLS");
    await tls.waitForDisplayed();
    await tls.click();
    await nameTheMachine(`${FILES}/other-ca.pem`);
    // Refused: that CA signed nothing of this machine's. purlis says so and trusts nothing.
    await untilTheStepSays(["Its certificate is from another authority"], MAKING);

    // The second try, with the machine's own CA, from the same page.
    await press("Change the machine");
    await nameTheMachine(`${FILES}/ca.pem`);
    await trustTheMachineOnTheMergedPage(POOL);

    await on("Pool", MAKING);
    const name = await $("aria/Name");
    await name.waitForDisplayed();
    await name.setValue(POOL);
    await typeTheTeamsImage(IMAGE);
    await press("Create the pool");

    await on("Sign-ins", MAKING);
    await pressTheOneOf(["Sign in 1 profile", "Save and continue", "Continue"], MAKING);

    await on("Forge sign-in", MAKING);
    await press("Skip for now");

    await on("Try it");
    await press("Start a test chat");
    await $(`aria/${POOL} works, except for this`)
      .waitForDisplayed({ timeout: TRYING, interval: 1_000 })
      .catch(async () => {
        throw new Error(`Try it never passed: ${await theStepSays()}`);
      });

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
