// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { mkdirSync, mkdtempSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import process from "node:process";

/**
 * **A folder for the whole run that only this user can write**, in the home of whoever runs it, as a
 * person's own is. purlis reads a kubeconfig, the person's or the copy a pool keeps, only where
 * nobody else on the machine can change it, which the harness's own folder isn't on Linux: it is
 * under a `/tmp` everyone shares.
 *
 * A config imports this before `harness.ts`, which takes the folder this names (`theRunsTree`).
 */
if (!process.env.CHARTER_SCENARIO_RUN) {
  const caches = join(homedir(), ".cache");
  mkdirSync(caches, { recursive: true, mode: 0o700 });
  process.env.CHARTER_SCENARIO_RUN = mkdtempSync(join(caches, "purlis-run-"));
}
