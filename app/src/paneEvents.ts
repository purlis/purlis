// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The core's words about one chat, that its pane's notices are asked again for** (`reads.ts`,
 * FS-W4b). A leaf, so the store of reads and the notices name one copy. Each names the chat it is
 * about in its `plane` and `session`; the store reads only those, to know which chat's key to ask
 * again, and draws only the core's answer to that ask.
 */

/** A chat hibernated or woken (SC-4a, #7630). */
export const HIBERNATION_CHANGED = "chat-hibernation-changed";

/** A persona's MCP server that a chat could not start, twice (qw381). */
export const MCP_FAILED = "chat-mcp-failed";

/** A chat's program that ended with its session host (#2007). */
export const LOST = "chat-lost-with-the-host";

/** A task's quiet note that came or went (#1981). */
export const TASK_QUIET = "task-quiet";
