// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { expect } from "@wdio/globals";
import process from "node:process";
import { openThroughTheTrustQuestion } from "../opening.js";
import { inTheFirstWorkspace, twoChatsRunACommand } from "../poolchats.js";
import { forgetWhatIsLeftOf, removeThePool } from "../poolremoval.js";
import { DOCKER_THERE, onAnEngine } from "../poolrunner.js";
import {
  MAKING,
  beginAWalk,
  connectAndTryARemoteDockerPool,
  on,
  press,
  trustTheMachineOnTheMergedPage,
  typeTheMachinesAddress,
  untilTheStepSays,
} from "../poolsetup.js";
import { closeTheViewTabsOpenedSince, runFromThePalette } from "../reach.js";
import { leaveSettings } from "../settings.js";

/**
 * **A pool on Docker on another machine, from a refusal to its removal, in the real window**: the
 * address is first typed with an account that may not use Docker there, and Connect says so and
 * makes nothing; the machine is changed on the same page and the walk goes on to a real chat. Then
 * two chats on the pool each run a command, the first of them opened by Try it's own button, and
 * the pool is removed in Settings › Pools, which leaves nothing of it on the machine.
 *
 * `pool-setup-remote-docker.pool.e2e.ts` walks the two ways past Connect; this one is what comes
 * before and after. Both run on the fixture of `tests/remote-docker/up.sh`, over SSH with latency
 * and loss, **in Pool setup's own run** (`wdio.pool.conf.ts`), on Linux's scenario job.
 */

// Its own for each try: a retry never meets what the first try made.
const POOL = `scenario-ssh-used-${process.pid}`;
/** The runner image, by digest, in the registry inside dind (`tests/remote-docker/up.sh`). */
const IMAGE = process.env.PURLIS_E2E_REMOTE_POOL_IMAGE ?? "";
/** The fixture's sshd, signed in to as an account that may not use Docker, and as one that may. */
const MAY_NOT = "outsider@127.0.0.1:2222";
const MAY = "pool@127.0.0.1:2222";

describe("A pool on Docker on another machine, refused, used and removed", () => {
  let wereOpen: string[] | null = null;
  const runner = onAnEngine(DOCKER_THERE, POOL);

  after(async () => {
    await forgetWhatIsLeftOf(POOL);
    await leaveSettings();
    if (wereOpen !== null) await closeTheViewTabsOpenedSince(wereOpen);
  });

  it("says an account there can't use Docker, then is made, runs two chats' commands, and is removed with nothing left", async () => {
    expect(IMAGE).toMatch(/@sha256:[0-9a-f]{64}$/);
    await openThroughTheTrustQuestion({ within: 5_000, ifAsked: true });
    wereOpen = await beginAWalk(wereOpen);

    await inTheFirstWorkspace(async () => {
      await runFromThePalette("Add a pool", "pool.add");
      await on("Where chats run");
      await press("Another machine with Docker");
      await press("Set up Docker on another machine");

      // Refused: the account signs in there, and its group may not use Docker's socket.
      await on("Connect");
      await typeTheMachinesAddress(MAY_NOT, "127.0.0.1");
      await press("Connect to 127.0.0.1", MAKING);
      await trustTheMachineOnTheMergedPage(POOL);
      await untilTheStepSays(["Your account can't use Docker there"], MAKING);
      expect(runner.holds()).toEqual([]);

      // The second try, from the same page.
      await press("Change the machine");
      await connectAndTryARemoteDockerPool({ pool: POOL, image: IMAGE, address: MAY });

      await twoChatsRunACommand(POOL, runner, () => press(`Open a chat on ${POOL}`));
      await removeThePool(POOL, runner);
    });
  });
});
