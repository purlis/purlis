// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Open Pool setup from its ready entry** (#4496): Needs you's row asks the window to go on with
 * the setup, in Settings › Pools over the project (#10265). Asked by an event the window hears, as
 * the rows that open a tab are.
 */
export const OPEN_POOL_SETUP_ASK = "purlis-open-pool-setup";

/** The event the core sends when Pool setup's ready entry comes or goes (`poolsetuptab.rs`). */
export const POOL_SETUP_READY = "pool-setup-ready";

/** The event the core sends every window when Add a pool replaced a setup (`poolsetuptab.rs`,
 *  #9952). */
export const POOL_SETUP_STARTED = "pool-setup-started";

/** The event the core sends every window when a pool gained its proof, from any chat's start
 *  (`poolsetuptab.rs`, #9952). */
export const POOL_TRIED = "pool-tried";

/** Asks the window to open project `plane`'s Pool setup. */
export function askOpenPoolSetup(plane: string): void {
  window.dispatchEvent(
    new CustomEvent<{ plane: string }>(OPEN_POOL_SETUP_ASK, { detail: { plane } }),
  );
}
