// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The core's words about this machine's sandbox, to every window**: what the chats left on an
 * older sandbox are asked again for (`reads.ts`, `SandboxChanged.tsx`). A leaf, so the store of
 * reads and the notices name one copy.
 */

/** What the core sends every window when this machine's sandbox policy changes (#1431). */
export const POLICY_CHANGED = "sandbox-policy-changed";

/** What the core sends every window when a cluster pool is added (#1750): a chat started
 *  before it holds none of the programs the pool runs until it restarts. */
export const CLUSTER_POOL_ADDED = "cluster-pool-added";

/** What the core sends every window when a pool on another machine, over Docker's API over TLS,
 *  is added (#6472): a chat started before it reads the files the pool connects with until it
 *  restarts. */
export const TLS_POOL_ADDED = "tls-pool-added";
