// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Fragment, useEffect, useRef, useState, type ReactNode } from "react";
import {
  commands,
  type PersonaHosts,
  type PersonaLinePress,
  type PersonaToolLine,
  type PlaneId,
  type SandboxState,
} from "./bindings";
import { asksMoved } from "./asks";
import { ROW_MOVED_JUST_NOW } from "./blockWays";
import { useSettledPlace } from "./inboxRowParts";
import { NOTICE_MOVED_JUST_NOW } from "./noticeSettle";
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

/** Which Allow of `one`'s hosts is kept while a policy locks them all out (#10177): of the hosts
 *  listed now, or why not. What is kept is a digest, so a list that differs has two reasons. */
function heldSaid(one: PersonaHosts): string {
  if (one.hosts_held === "as-listed") return "Your Allow is kept.";
  if (one.hosts_held === "default-changed")
    return one.default
      ? `Your Allow is kept, from before ${one.persona} became this project's default persona.`
      : `Your Allow is kept, from when ${one.persona} was this project's default persona.`;
  return "Your Allow is kept, for a different list: the project's file changed since, or a policy had narrowed it.";
}

/** What a press that was kept did, as Settings says it: `tool` is null for the hosts. */
function pressSaid(persona: string, tool: string | null, how: PersonaLinePress): string {
  const what = `${persona}'s ${tool ?? "hosts"}`;
  if (how === "allow") return `You allowed ${what} on this machine.`;
  if (how === "refuse") return `You refused ${what} on this machine.`;
  return tool === null
    ? `You took back your Allow of ${what} on this machine.`
    : `You took back your answer on ${what} on this machine.`;
}

/**
 * **One row: what it says, its Allow while it offers one, and its other answers** (`children`).
 * The Allow waits until it has stood where it is (#11115, ADR 0097), and a press sooner is
 * `onEarly`'s. It asks `useSettledPlace` itself, on its own box: the guard a list of Notices
 * provides reads the answers on a Notice's line, and these rows stand under it, or in Settings.
 * `here` is what the row asks about and how it stands, so an Allow drawn in the place of the
 * answer just pressed waits too. The other answers grant nothing, and never wait.
 */
function LineRow({
  here,
  says,
  allow,
  onEarly,
  children,
}: {
  here: string;
  says: ReactNode;
  allow: { label: string; onPress: () => void } | undefined;
  onEarly: () => void;
  children: ReactNode;
}) {
  const { drawnAt, tooSoon } = useSettledPlace<HTMLLIElement>(here);
  return (
    <li ref={drawnAt}>
      <span>{says}</span>
      <ButtonRow size="sm">
        {allow && (
          <Button
            variant="grants"
            aria-label={allow.label}
            onPress={() => (tooSoon() ? onEarly() : allow.onPress())}
          >
            Allow
          </Button>
        )}
        {children}
      </ButtonRow>
    </li>
  );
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
 * message, which stands from the start so its words are read as they come. In Settings, what a
 * press did is announced there too, and stays once its row has gone. A press on an Allow drawn or
 * moved just now is said there as well ({@link LineRow}).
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
  /** How many presses came too soon: each draws its words anew, so the same ones are read again. */
  const [earlyPresses, setEarlyPresses] = useState(0);
  /** How many presses here were kept. */
  const [kept, setKept] = useState(0);
  const holder = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // The button pressed goes with what it answered, and the keyboard's place with it: the rows
    // take it, so Tab goes on from here (#10177). Never from something else that has it.
    if (kept > 0 && (document.activeElement ?? document.body) === document.body)
      holder.current?.focus();
  }, [kept]);
  const press = (tool: string | null, digest: string, how: PersonaLinePress) => {
    // Taken off first, so the same words said twice are a change, and are read twice.
    setSaid(undefined);
    void pressPersonaLine(plane, one.persona, tool, digest, how).then((answer) => {
      if ("state" in answer) {
        onPressed(answer.state);
        if (revoke) {
          setSaid(pressSaid(one.persona, tool, how));
          setKept((n) => n + 1);
        }
        return;
      }
      setSaid(answer.refused);
    });
  };
  const onEarly = () => {
    setSaid(revoke ? ROW_MOVED_JUST_NOW : NOTICE_MOVED_JUST_NOW);
    setEarlyPresses((n) => n + 1);
  };
  const hosts = !hostsLocked && one.reached.length > 0 && one.hosts_digest != null;
  const hostsDigest = one.hosts_digest ?? "";
  const held = revoke && one.hosts_held != null;
  const lines = one.lines ?? [];
  const rows = hosts || held || lines.length > 0;
  // What the last press did outlives the row it took away.
  if (!rows && said === undefined) return null;
  return (
    <div ref={holder} role="group" tabIndex={-1} aria-label={`${one.persona}'s hosts and tools`}>
      {rows && (
        <ul aria-label={`${one.persona}'s hosts and tools, one by one`}>
          {hosts && (
            <LineRow
              here={`${hostsDigest} ${one.hosts_allowed === true}`}
              // Punctuated as each tool line is (#10157).
              says={`Hosts: ${listedHosts(one.reached)}. ${STATE_SAID[one.hosts_allowed ? "allowed" : "waiting"]}.`}
              allow={
                one.hosts_allowed
                  ? undefined
                  : {
                      label: `Allow ${one.persona}'s hosts`,
                      onPress: () => press(null, hostsDigest, "allow"),
                    }
              }
              onEarly={onEarly}
            >
              {one.hosts_allowed && revoke && (
                <Button
                  aria-label={`Revoke ${one.persona}'s hosts`}
                  onPress={() => press(null, hostsDigest, "revoke")}
                >
                  Revoke
                </Button>
              )}
            </LineRow>
          )}
          {held && (
            <li>
              <span>{`Hosts: ${listedHosts(one.hosts)}. Locked by policy: no chat reaches them. ${heldSaid(one)}`}</span>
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
            <LineRow
              key={line.name}
              here={`${line.digest} ${line.state}`}
              says={
                <>
                  <code className="ui-text-code">{line.line}</code>
                  {`. ${STATE_SAID[line.state]}.`}
                  {/* T-4: the core's sentence for this line's general-purpose program. */}
                  {line.caution ? ` ${line.caution}` : ""}
                </>
              }
              allow={
                line.state === "waiting" || (revoke && line.state === "refused")
                  ? {
                      label: `Allow ${one.persona}'s ${line.name}`,
                      onPress: () => press(line.name, line.digest, "allow"),
                    }
                  : undefined
              }
              onEarly={onEarly}
            >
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
            </LineRow>
          ))}
        </ul>
      )}
      <NoticeMessage live cause={`persona-line-press:${one.persona}`}>
        <Fragment key={earlyPresses}>{said}</Fragment>
      </NoticeMessage>
    </div>
  );
}
