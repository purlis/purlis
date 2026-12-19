// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { LevelWhy, SwitchHeld } from "./bindings";

/**
 * **Which way a restart could switch a chat's sandbox** (#7612), and why it could not: what the
 * chat's list offers, wherever the chat is shown. A chat in the sandbox is offered a restart
 * without it, and a chat without it a restart in it, in the same place.
 */
export type SandboxSwitch = {
  to: "without" | "in";
  /** Why a restart would not switch it, in words with the way on; nothing where it would. */
  held?: string;
};

/** What holds a chat where it is, in the window's words: why, then the way on. */
export const HELD_SAID: Record<SwitchHeld, string> = {
  policy: "Policy keeps every chat sandboxed here. See who set it in Settings › Project › Policy.",
  pool: "A chat on a pool always runs sandboxed.",
  your_level:
    "Your level here is no sandbox, so a restart starts it without one. Change it in Settings › Project › Sandbox › Your level.",
  no_conversation:
    "This chat has no conversation to resume. If it has only just started, send it a message first.",
};

/** A chat that is hibernated has no program to restart. */
export const WAKE_FIRST = "Wake it first.";

/**
 * The switch a chat is offered, from what the core says of it. Nothing where the core said
 * nothing of the chat (a shell, a system with no sandbox, a chat just started) or is older and
 * does not say whether it runs in one.
 */
export function switchOf(
  level: Partial<LevelWhy> | undefined,
  hibernated: boolean,
): SandboxSwitch | undefined {
  if (level === undefined || typeof level.unsandboxed !== "boolean") return undefined;
  const to = level.unsandboxed ? "in" : "without";
  const held = level.switch_held;
  if (held != null) return { to, held: HELD_SAID[held] };
  return hibernated ? { to, held: WAKE_FIRST } : { to };
}
