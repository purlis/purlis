// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PersonaHosts, type PlaneId, type SandboxState } from "./bindings";
import { useChatStarts } from "./chatStarts";
import { Notice } from "./Notice";
import { READS, readAgain, useRead, wroteThrough } from "./reads";
import {
  allowLabel,
  allowPersonaHosts,
  cautionsSaid,
  FROM_NEXT_START,
  listedHosts,
  mayAllowPersonaHosts,
  whatItLets,
  whatWaits,
  whoReaches,
} from "./personaHostsAllow";
import { asksMoved } from "./asks";
import { PersonaLines } from "./PersonaLines";

/** The personas whose hosts or tools this machine has not allowed as they stand: hosts a chat
 *  would reach (none under a policy that forbids them), or tools (D-PE-ruling-1). */
export function waitingPersonas(state: SandboxState | null | undefined): PersonaHosts[] {
  if (!state) return [];
  const hostsLocked = state.policy?.persona_hosts === true;
  return (state.persona_hosts ?? []).filter(
    (one) => !one.allowed && ((!hostsLocked && one.reached.length > 0) || one.tools.length > 0),
  );
}

/**
 * **A persona's hosts wait for you** (#1362, D-1362-7): one Notice per persona whose hosts the
 * project's committed settings list and this machine has not allowed as they stand. A teammate
 * can change that file, and these hosts reach past the presets (a cluster over a VPN, say), so
 * a chat as that persona reaches none of them here until you press **Allow**. For the project's
 * default persona the Allow is also for every chat that names no persona, and says so
 * (D-1362-12).
 *
 * Allow sends back the digest of what the Notice showed and of each part of it that waited
 * (`allow_persona_hosts`). The core allows those parts alone, and only if the list is still what
 * stands: otherwise it is refused, and the Notice shows it as it is now. An Allow whose list
 * changed since is said as such, and asks anew (D-1362-13).
 * A persona's tools (#1407), the programs its chats run with a credential from a vault, wait for
 * the same Allow, on the same Notice (D-PE-ruling-1): one Allow is of its hosts and tools as
 * shown. **Not now** hides it until the project is opened again; nothing is kept. Allow is the
 * window's alone: on a link, whose client has no such call, the Notice says where to allow it.
 *
 * **One line at a time** (#10139, spec #10133): under the Allow of everything shown, the Notice
 * lists the persona's hosts and each tool line with where it stands, each with its own Allow and
 * Refuse ({@link PersonaLines}), so a person can allow a read tool and leave a write tool waiting.
 * The one Allow never undoes a line refused. It goes once nothing waits.
 *
 * **It follows the project live** (#1407): the state is read again when the project's settings
 * change on disk (a pull, a branch switched, a hand's edit) and each time the window comes back
 * into focus, so a list a teammate changed is asked about while the project is open; and when a
 * chat starts, so a list allowed in another window is not still asked about here.
 *
 * **It is a Blocking ask too** (ADR 0121, amended 2026-11-12): the core lists each such persona
 * among the project's asks, so the ✋ counts it and its row in Asks answers it. In the window
 * the Notice is drawn from that same ask (`asked`): a persona whose ask is gone, allowed or put
 * away in either place, has no Notice either. Not now here says so to the core, which puts the
 * ask away while the project is open and the list stands.
 */
export function PersonaHostsNotice({
  plane,
  canAllow = mayAllowPersonaHosts(),
  asked,
}: {
  plane: PlaneId;
  /** Whether this page may press Allow: the window may, a link may not. */
  canAllow?: boolean;
  /** The personas whose Allow the project's asks list now, where they have been read: in the
   *  window, only those have a Notice. A link reads no asks, and draws each that waits. */
  asked?: readonly string[];
}) {
  const [later, setLater] = useState<readonly string[]>([]);
  const [said, setSaid] = useState<Readonly<Record<string, string>>>({});
  // Read with the project's sandbox state (`reads.ts`), and again when a chat starts (#1407): a
  // list allowed from another window is not asked about again. A project whose state cannot be
  // read asks nothing here: no persona's host reaches a chat until it is allowed, so saying
  // nothing is the safe way to be wrong.
  const started = useChatStarts();
  const state: SandboxState | undefined = useRead(READS.sandboxState(plane), started);

  const allow = (one: PersonaHosts) =>
    void allowPersonaHosts(plane, one).then((answer) => {
      if ("state" in answer) {
        wroteThrough(READS.sandboxState(plane), answer.state);
        setSaid((now) => ({ ...now, [one.persona]: "" }));
        return;
      }
      setSaid((now) => ({ ...now, [one.persona]: answer.refused }));
      readAgain(READS.sandboxState(plane));
    });

  const hostsLocked = state?.policy?.persona_hosts === true;
  return (
    <>
      {waitingPersonas(state)
        .filter((one) => !later.includes(one.persona))
        .filter((one) => !canAllow || asked === undefined || asked.includes(one.persona))
        .map((one) => {
          const notNow = {
            label: "Not now",
            onPress: () => {
              setLater((now) => [...now, one.persona]);
              // And its ask in Asks, put away with it (ADR 0121, amended 2026-11-12).
              if (canAllow)
                void commands
                  .personaAllowNotNow(plane, one.persona, one.digest)
                  .then(() => asksMoved(plane))
                  .catch(() => {});
            },
          };
          const what = whatWaits(one, hostsLocked);
          const tools = one.tools.length > 0;
          const byLine = canAllow && (one.lines ?? []).length > 0;
          return (
            <Notice
              key={one.persona}
              cause={`sandbox-hosts:persona:${one.persona}`}
              label={`${one.persona}'s ${what} wait for you`}
              persona={one.persona}
              fixes={
                canAllow
                  ? [{ label: allowLabel(one), onPress: () => allow(one), allows: true }, notNow]
                  : [notNow]
              }
              // Under the line, outside its live region: a press's refusal is then read alone, and
              // not the whole Notice again (#10177).
              under={
                canAllow && (byLine || one.hosts_digest != null) ? (
                  <PersonaLines
                    plane={plane}
                    one={one}
                    hostsLocked={hostsLocked}
                    onPressed={(now) => wroteThrough(READS.sandboxState(plane), now)}
                  />
                ) : undefined
              }
            >
              <p>
                {one.waiting
                  ? tools
                    ? `You allowed ${one.persona}'s ${what} on this machine, and they have changed since, so no chat gets any of them until you allow them again. `
                    : `You allowed ${one.persona}'s hosts on this machine, and they have changed since, so no chat reaches any of them until you allow them again. `
                  : ""}
                {tools ? (
                  <>
                    The project's settings let {whoReaches(one)} {whatItLets(one, hostsLocked)},
                    through purlis with a credential from the vault.{" "}
                    {/* T-4: the core's sentence for each general-purpose tool, then a space;
                        where its lines are listed one by one, each is said beside its own. */}
                    {byLine ? "" : cautionsSaid(one) ? `${cautionsSaid(one)} ` : ""}Anyone who can
                    change those settings can change this, so no chat here gets these {what} until
                    you allow them on this machine. A change asks again. {FROM_NEXT_START}
                  </>
                ) : (
                  <>
                    The project's settings let {whoReaches(one)} reach {listedHosts(one.reached)}.
                    Anyone who can change those settings can change this, so no chat here reaches
                    these hosts until you allow them on this machine. A change asks again.{" "}
                    {FROM_NEXT_START}
                  </>
                )}
                {canAllow ? "" : " Allow them from purlis's own window on this machine."}
                {/* The core's sentence for each tool refused for the program it runs here,
                    which is not among what this Allow is of. */}
                {(one.refused ?? []).map((why) => ` ${why}.`).join("")}
                {said[one.persona] ? <> {said[one.persona]}</> : null}
              </p>
            </Notice>
          );
        })}
    </>
  );
}
