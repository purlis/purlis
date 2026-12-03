// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PlaneId } from "./bindings";
import { Notice } from "./Notice";
import { inTheWindow } from "./personaHostsAllow";
import { READS, useRead, wroteThrough } from "./reads";
import { sandboxCommandReturned } from "./sandboxAsked";
import { inertly } from "./sandboxBlocks";

/** Whether this page may answer the project's sandbox off: the window may, a link may not. */
export const mayAnswerTeamOff = (): boolean => inTheWindow(commands, "answerTeamSandboxOff");

/** What the ask says Accept means, after the commit and its author. */
export const TEAM_OFF_MEANS =
  "Accept, and your chats here run with no sandbox from their next start: a chat can then read files on disk, plain-file vaults included. Until you answer, your chats keep their own level. Settings › Sandbox offers the other answer later.";

/**
 * **The project's sandbox off reaches each person by one ask** (#2071, the operator's ruling
 * SO-8; #2156): a committed `[sandbox] mode = "off"` turns nobody's sandbox off by itself. The
 * window asks once, in purlis's words (`said`): the commit that turned it off and its author
 * where purlis verified them on the upstream it fetched, or that the off is local. **Accept**,
 * or **Keep it on for me** (`answer_team_sandbox_off`, the window's alone). The answer is kept
 * on this machine, where no chat writes, until purlis sees the off leave; an off that comes
 * back asks again.
 */
export function TeamSandboxOffNotice({
  plane,
  canAnswer = mayAnswerTeamOff(),
}: {
  plane: PlaneId;
  /** Whether this page may answer: the window may, a link may not. */
  canAnswer?: boolean;
}) {
  const [said, setSaid] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [again, setAgain] = useState(0);
  const [hidden, setHidden] = useState(false);
  // Read with the project's sandbox state (`reads.ts`), and again after an answer refused. A
  // state that cannot be read asks nothing: until an Accept, nothing is turned off.
  const off = useRead(READS.sandboxState(plane), again)?.team_off ?? undefined;

  if (off === undefined || off.answer !== null) return null;

  const answer = (accept: boolean) => {
    if (busy) return;
    setBusy(true);
    setSaid(undefined);
    void commands
      .answerTeamSandboxOff(plane, accept)
      .then((done) => {
        if (done.status !== "ok") {
          setSaid(done.error);
          setAgain((n) => n + 1);
          return;
        }
        wroteThrough(READS.sandboxState(plane), done.data);
        sandboxCommandReturned();
      })
      .catch((err: unknown) => setSaid(`purlis could not keep your answer: ${String(err)}`))
      .finally(() => setBusy(false));
  };
  const body = (
    <p>
      {inertly(off.said)} {TEAM_OFF_MEANS}
      {!canAnswer && " Answer it from purlis's own window on this machine."}
      {said !== undefined && ` ${said}`}
    </p>
  );
  // A page that may not answer only says it, and may put it away.
  if (!canAnswer)
    return hidden ? null : (
      <Notice
        cause="sandbox-team-off"
        label="The project's sandbox off"
        onDismiss={() => setHidden(true)}
      >
        {body}
      </Notice>
    );
  return (
    <Notice
      cause="sandbox-team-off"
      label="The project's sandbox off"
      fixes={[
        { label: "Accept", onPress: () => answer(true), busy },
        { label: "Keep it on for me", onPress: () => answer(false), busy },
      ]}
    >
      {body}
    </Notice>
  );
}
