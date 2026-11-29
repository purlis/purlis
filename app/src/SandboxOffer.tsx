// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PlaneId } from "./bindings";
import { Notice } from "./Notice";
import { READS, useRead, wroteThrough } from "./reads";

/**
 * **The one-time offer of the sandbox to a project made before it existed** (ADR 0067 §1,
 * ruling V21 1). Such a project keeps running as it did, and the first time it is opened after
 * the upgrade this asks once whether to turn it on. Nothing flips on by itself.
 *
 * **A notice, never a dialog.** It sits in the project view like "Session saved" does, asks
 * nothing until the person goes to it, and costs nothing of the first run's interrupt budget
 * (DS-9, W10). A project purlis made never shows it (Q231): it starts at the floor, and its
 * protection is chosen at setup or in Settings (Q115).
 *
 * **Answered once, either way.** "Turn the sandbox on" writes `[sandbox] mode = "on"` into the
 * project's `charter.toml`; "Keep it off" changes nothing in the project. Either answer is kept
 * on this machine, where a sandboxed chat cannot write it — the chats of a project offered it
 * are unsandboxed, and run as the person — and the notice does not come back. Closing the
 * window without answering leaves it to be asked next time.
 */
export function SandboxOffer({ plane }: { plane: PlaneId }) {
  // Read from the project's sandbox state (`reads.ts`) as it is first drawn, and again each
  // time its project comes back to the front (`projectShown.tsx`): a view that is kept is not
  // built again, and nothing else says the offer was answered elsewhere meanwhile. A project
  // whose state cannot be read is offered nothing: the offer can wait.
  const state = useRead(READS.sandboxState(plane));
  const [trouble, setTrouble] = useState<string>();

  if (state?.offer !== true) return null;
  // The harnesses never sandboxed on this machine (`sandbox::never_on`): said by name, so
  // "every new chat runs sandboxed" never reads as covering them.
  const never = state.never ?? [];

  const answer = (turnOn: boolean) =>
    void commands
      .answerSandboxOffer(plane, turnOn)
      .then((said) => {
        if (said.status === "ok") {
          wroteThrough(READS.sandboxState(plane), said.data);
          setTrouble(undefined);
        } else setTrouble(said.error);
      })
      .catch((err: unknown) => setTrouble(String(err)));

  return (
    <Notice
      cause="sandbox-offer"
      label="The sandbox offer"
      fixes={[
        { label: "Turn the sandbox on", onPress: () => answer(true) },
        { label: "Keep it off", onPress: () => answer(false) },
      ]}
    >
      <p>
        This project runs its chats in the basic sandbox: a chat reaches any host and writes any
        folder, but never reads your vaults or purlis&apos;s keys, and never writes what a program
        runs later. Turned on, the sandbox holds every new chat to model providers, your forges and
        package registries, and to its own project. You can still start one chat without it from the
        new-chat picker.
      </p>
      {never.length > 0 && (
        <p>
          Never sandboxed on this machine, so a new chat on them starts only without it:{" "}
          {never.join("; ")}.
        </p>
      )}
      {trouble && (
        <p className="honest" role="alert">
          {trouble}
        </p>
      )}
    </Notice>
  );
}
