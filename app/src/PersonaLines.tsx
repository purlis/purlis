// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import {
  commands,
  type PersonaHosts,
  type PersonaLinePress,
  type PersonaToolLine,
  type PlaneId,
  type SandboxState,
} from "./bindings";
import { asksMoved } from "./asks";
import { listedHosts } from "./personaHostsAllow";
import { Button, ButtonRow } from "./ui/button/Button";
import { NoticeMessage } from "./ui/notice/Notice";

/** What a line's state says, beside it. */
const STATE_SAID: Record<PersonaToolLine["state"], string> = {
  allowed: "Allowed on this machine",
  waiting: "Waits for you",
  refused: "You refused it on this machine",
  locked: "Locked by policy: no chat gets it",
};

/**
 * **One press on a persona's line** (`press_persona_line`, #10139): with `tool`, that tool line
 * as it was shown; without, the persona's hosts. The answer is the project's sandbox state now,
 * or the core's sentence why nothing changed. A press from here moves the persona's ask in Asks
 * too (ADR 0121, amended 2026-11-12).
 */
export async function pressPersonaLine(
  plane: PlaneId,
  persona: string,
  tool: string | null,
  digest: string,
  press: PersonaLinePress,
): Promise<{ state: SandboxState } | { refused: string }> {
  try {
    const answer = await commands.pressPersonaLine(plane, persona, tool, digest, press);
    if (answer.status === "ok") asksMoved(plane);
    return answer.status === "ok" ? { state: answer.data } : { refused: answer.error };
  } catch (err: unknown) {
    return { refused: String(err) };
  }
}

/**
 * **A persona's hosts and each of its tool lines, each answered on its own** (#10139, spec
 * #10133): the arrival Notice and Settings › Sandbox draw the same rows. Hosts keep one Allow.
 * Each tool line says where it stands here, with the core's caution for it beside it (T-4), and
 * offers Allow and Refuse while it waits; with `revoke`, as Settings draws it, an allowed or
 * refused line offers Revoke, and a refused one Allow. A line a policy locks offers nothing.
 * Every press is the person's, in the window: a chat never reaches one.
 *
 * Hosts a policy locks out whole, whose Allow is still kept, keep their row in Settings with
 * Revoke alone (#10177). Why a press changed nothing is announced, in the notice family's live
 * message, which stands from the start so its words are read as they come.
 */
export function PersonaLines({
  plane,
  one,
  hostsLocked = false,
  revoke = false,
  onPressed,
}: {
  plane: PlaneId;
  one: PersonaHosts;
  /** Whether a policy forbids persona hosts, so none is offered. */
  hostsLocked?: boolean;
  /** Whether an answered line offers Revoke: Settings does, the Notice does not. */
  revoke?: boolean;
  /** The sandbox state after a press the core took. */
  onPressed: (state: SandboxState) => void;
}) {
  const [said, setSaid] = useState<string>();
  const press = (tool: string | null, digest: string, how: PersonaLinePress) => {
    // Taken off first, so the same words said twice are a change, and are read twice.
    setSaid(undefined);
    void pressPersonaLine(plane, one.persona, tool, digest, how).then((answer) => {
      if ("state" in answer) {
        onPressed(answer.state);
        return;
      }
      setSaid(answer.refused);
    });
  };
  const hosts = !hostsLocked && one.reached.length > 0 && one.hosts_digest != null;
  const hostsDigest = one.hosts_digest ?? "";
  const held = revoke && one.hosts_held != null;
  const lines = one.lines ?? [];
  if (!hosts && !held && lines.length === 0) return null;
  return (
    <>
      <ul aria-label={`${one.persona}'s hosts and tools, one by one`}>
        {hosts && (
          <li>
            <span>
              {/* Punctuated as each tool line is (#10157). */}
              {`Hosts: ${listedHosts(one.reached)}. ${STATE_SAID[one.hosts_allowed ? "allowed" : "waiting"]}.`}
            </span>
            <ButtonRow size="sm">
              {!one.hosts_allowed && (
                <Button
                  variant="grants"
                  aria-label={`Allow ${one.persona}'s hosts`}
                  onPress={() => press(null, hostsDigest, "allow")}
                >
                  Allow
                </Button>
              )}
              {one.hosts_allowed && revoke && (
                <Button
                  aria-label={`Revoke ${one.persona}'s hosts`}
                  onPress={() => press(null, hostsDigest, "revoke")}
                >
                  Revoke
                </Button>
              )}
            </ButtonRow>
          </li>
        )}
        {held && (
          <li>
            <span>{`Hosts: ${listedHosts(one.hosts)}. Locked by policy: no chat reaches them. ${one.hosts_held === "as-listed" ? "Your Allow is kept" : "Your Allow of another list is kept"}.`}</span>
            <ButtonRow size="sm">
              <Button
                aria-label={`Revoke ${one.persona}'s hosts`}
                onPress={() => press(null, "", "revoke")}
              >
                Revoke
              </Button>
            </ButtonRow>
          </li>
        )}
        {lines.map((line) => (
          <li key={line.name}>
            <span>
              <code className="ui-text-code">{line.line}</code>
              {`. ${STATE_SAID[line.state]}.`}
              {/* T-4: the core's sentence for this line's general-purpose program. */}
              {line.caution ? ` ${line.caution}` : ""}
            </span>
            <ButtonRow size="sm">
              {(line.state === "waiting" || (revoke && line.state === "refused")) && (
                <Button
                  variant="grants"
                  aria-label={`Allow ${one.persona}'s ${line.name}`}
                  onPress={() => press(line.name, line.digest, "allow")}
                >
                  Allow
                </Button>
              )}
              {(line.state === "waiting" || (revoke && line.state === "allowed")) && (
                <Button
                  aria-label={`Refuse ${one.persona}'s ${line.name}`}
                  onPress={() => press(line.name, line.digest, "refuse")}
                >
                  Refuse
                </Button>
              )}
              {revoke && (line.state === "allowed" || line.state === "refused") && (
                <Button
                  aria-label={`Revoke ${one.persona}'s ${line.name}`}
                  onPress={() => press(line.name, line.digest, "revoke")}
                >
                  Revoke
                </Button>
              )}
            </ButtonRow>
          </li>
        ))}
      </ul>
      <NoticeMessage live cause={`persona-line-press:${one.persona}`}>
        {said}
      </NoticeMessage>
    </>
  );
}
