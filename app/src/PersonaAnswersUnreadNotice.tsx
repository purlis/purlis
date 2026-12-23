// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { PlaneId } from "./bindings";
import { Notice } from "./Notice";
import { waitingPersonas } from "./PersonaHostsNotice";
import { mayAllowPersonaHosts, personaRowId } from "./personaHostsAllow";
import { READS, useRead } from "./reads";
import { showSettingsLink } from "./settings/show";

/**
 * **The first persona still to be answered again** (#10239), where the answers kept on this
 * machine could not be read: `undefined` where they read, or once none waits.
 */
export function usePersonaAnswersUnread(plane: PlaneId): string | undefined {
  const state = useRead(READS.sandboxState(plane));
  return state?.persona_answers_unread === true ? waitingPersonas(state)[0]?.persona : undefined;
}

/**
 * **Your answers about the personas could not be read** (#10239): the file this machine keeps
 * them in is damaged or closed to purlis, so it is set aside and every host and tool waits again,
 * the refused ones too. The Notice says so, in the project's view and in Settings › Sandbox, and
 * **Open Sandbox settings** goes to the first persona that waits. It grants nothing, and goes once
 * each one is answered; a line listed after that is new, and brings back no Notice.
 */
export function PersonaAnswersUnreadNotice({
  plane,
  at = "inbox",
}: {
  plane: PlaneId;
  at?: "inbox" | "pane";
}) {
  const persona = usePersonaAnswersUnread(plane);
  if (persona === undefined) return null;
  // A page with no Allow draws no row for a persona, so its link goes to the page alone.
  const setting = mayAllowPersonaHosts() ? { setting: personaRowId(persona) } : {};
  return (
    <Notice
      cause="sandbox-answers-unread"
      at={at}
      tone="attention"
      label="Your answers about personas could not be read"
      link={{
        label: "Open Sandbox settings",
        onPress: () => showSettingsLink({ group: "project.sandbox", ...setting }, plane),
      }}
    >
      purlis could not read what you allowed and refused of this project&apos;s personas on this
      machine. Answer each host list and tool again in Sandbox settings, the ones you refused too.
      Until you do, no new chat gets the ones that wait. Other things you allowed here may be asked
      about again too.
    </Notice>
  );
}
