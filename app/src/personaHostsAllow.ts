// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { commands, type PersonaHosts, type PlaneId, type SandboxState } from "./bindings";
import { asksMoved } from "./asks";

/**
 * **Whether this page can make a window-only call** (`WINDOW_ONLY` in the session protocol): the
 * window's own client has the method, and the UI RPC's client a link gets has none of them. So a
 * control that would press one is drawn only where the press can work (#1362).
 */
export function inTheWindow(client: object, method: string): boolean {
  const call = (client as Record<string, unknown>)[method];
  // The link's client names a window-only command and marks it as one it never sends.
  return typeof call === "function" && (call as { windowOnly?: boolean }).windowOnly !== true;
}

/** Whether this page may allow a persona's hosts: the window's alone. */
export const mayAllowPersonaHosts = (): boolean => inTheWindow(commands, "allowPersonaHosts");

/** The id of `persona`'s row in Settings › Sandbox, where its hosts and tools are answered. */
export const personaRowId = (persona: string): string => `project.sandbox.persona.${persona}`;

/** "a", "a and b", "a, b and c". */
export function listedHosts(hosts: readonly string[]): string {
  if (hosts.length < 2) return hosts.join("");
  return `${hosts.slice(0, -1).join(", ")} and ${hosts[hosts.length - 1]}`;
}

/**
 * A persona's tools, each its whole line, joined so that two never run together: "a", "a; and
 * b", "a; b; and c". A tool handed several values names each on its own line, with commas and
 * "and" of its own (T-1), so the lines are kept apart by semicolons.
 */
export function listedTools(tools: readonly string[]): string {
  if (tools.length < 2) return tools.join("");
  return `${tools.slice(0, -1).join("; ")}; and ${tools[tools.length - 1]}`;
}

/**
 * **What is said beside an Allow of `one`'s tools** (T-4): the core's one sentence for each tool
 * whose program is a general-purpose one, joined; "" where none is. Said beside the tools'
 * lines, never part of what the Allow is bound to.
 */
export function cautionsSaid(one: { cautions?: readonly string[] | null }): string {
  return (one.cautions ?? []).join(" ");
}

/** Whether `one` has anything an Allow would allow: a host a chat would reach, or a tool. */
export function hasAnyToAllow(one: PersonaHosts, hostsLocked = false): boolean {
  return (!hostsLocked && one.reached.length > 0) || one.tools.length > 0;
}

/** What of `one` waits for an Allow, as a noun: its hosts, its tools, or both (D-PE-ruling-1). */
export function whatWaits(one: PersonaHosts, hostsLocked = false): string {
  const hosts = !hostsLocked && one.reached.length > 0;
  const tools = one.tools.length > 0;
  if (hosts && tools) return "hosts and tools";
  return tools ? "tools" : "hosts";
}

/** What `one` lets a chat do once allowed, as a clause: reach its hosts, run its tools. */
export function whatItLets(one: PersonaHosts, hostsLocked = false): string {
  const hosts = !hostsLocked && one.reached.length > 0 ? `reach ${listedHosts(one.reached)}` : "";
  const tools = one.tools.length > 0 ? `run ${listedTools(one.tools)}` : "";
  return hosts && tools ? `${hosts}, and ${tools}` : hosts || tools;
}

/** What an Allow of `one` is for, as its button says it. */
export function allowLabel(one: PersonaHosts): string {
  return one.default
    ? `Allow for ${one.persona} chats and chats that name no persona`
    : `Allow for ${one.persona} chats`;
}

/** Who reaches `one`'s hosts once allowed, as a clause: its chats, and for the default persona
 *  every chat that names no persona too (D-1362-12). */
export function whoReaches(one: PersonaHosts): string {
  return one.default
    ? `chats as ${one.persona}, and every chat that names no persona (${one.persona} is this project's default persona),`
    : `chats as ${one.persona}`;
}

/** When an Allow reaches a chat: a sandbox is compiled as a chat starts. */
export const FROM_NEXT_START =
  "Chats started after you allow them reach them; a chat already running takes them when it restarts.";

/**
 * **Allows what waits of `one` on this machine** as it was shown (`allow_persona_hosts`, the
 * digest of the whole list, and of each part that waited): the answer is the project's sandbox
 * state now, or the core's sentence why not.
 * Allowed from its Notice or Settings, its ask in Asks goes too (ADR 0121, amended 2026-11-12).
 */
export async function allowPersonaHosts(
  plane: PlaneId,
  one: PersonaHosts,
): Promise<{ state: SandboxState } | { refused: string }> {
  try {
    const answer = await commands.allowPersonaHosts(
      plane,
      one.persona,
      one.digest,
      one.waits ?? [],
    );
    if (answer.status === "ok") asksMoved(plane);
    return answer.status === "ok" ? { state: answer.data } : { refused: answer.error };
  } catch (err: unknown) {
    return { refused: String(err) };
  }
}
