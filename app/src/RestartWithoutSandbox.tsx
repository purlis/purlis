// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type OpenChat, type PlaneId } from "./bindings";
import { AlertDialog } from "./ui/dialog/Dialog";
import { TextField } from "./ui/field/Field";

/** The longest reason the core keeps, in characters (`OptOut::MOST_REASON_CHARS`). */
export const MOST_WHY_CHARS = 400;

/**
 * **The one question before a chat restarts without the sandbox** (#7612), from every place the
 * chat is shown: its tab's and its row's menu, the palette, a dispatch's and an ask's … and a
 * sandbox block's Notice. Nothing is restarted before its answer.
 *
 * It starts on Cancel, and Return in the Why box does nothing: the answer is a grant, which the
 * dialog family never lets Return find. What it says holds on every harness: purlis arms its
 * guards for a chat whether or not it is sandboxed, but a harness may run none until the person
 * trusts them there, which purlis cannot see, and the harness's own settings apply as they did
 * (ADR 0067, amended 2026-12-17).
 */
export function RestartWithoutSandbox({
  plane,
  session,
  name,
  onRestarted,
  onCancel,
  gone = false,
}: {
  plane: PlaneId;
  session: number;
  /** The chat's name, as the window shows it. */
  name: string;
  /** The chat started again in its place, without the sandbox. */
  onRestarted: (chat: OpenChat) => void;
  onCancel: () => void;
  /** **The chat it was opened for is no longer open** (#9813): it restarted or closed under the
   *  dialog. It says so, and offers only Cancel. */
  gone?: boolean;
}) {
  const [why, setWhy] = useState("");
  const [busy, setBusy] = useState(false);
  /** The core's refusal of the last answer, said here, where the person is. */
  const [trouble, setTrouble] = useState<string>();
  // Not while its own press is restarting it: that takes its place, and closes the dialog.
  const left = gone && !busy;
  /** What stops it, said where the person is: its chat gone, else the core's refusal. One live
   *  region, so the person hears whichever is so. */
  const said = left
    ? `${name} restarted or closed since this was opened, so there is nothing to restart here. Cancel, and choose Restart without the sandbox on the chat as it is now.`
    : trouble;
  const restart = () => {
    if (busy || left) return;
    setBusy(true);
    setTrouble(undefined);
    const reason = why.trim();
    void commands
      .restartChatWithoutSandbox(plane, session, reason === "" ? null : reason, 80, 24)
      .then((done) => {
        if (done.status === "error") setTrouble(done.error);
        else onRestarted(done.data);
      })
      .catch((err: unknown) => setTrouble(`purlis could not start the chat again: ${String(err)}`))
      .finally(() => setBusy(false));
  };
  return (
    <AlertDialog
      title={`Restart ${name} without the sandbox?`}
      onClose={() => {
        if (!busy) onCancel();
      }}
      description={
        <>
          <p className="honest">
            It restarts on the same conversation. The turn it is on and the commands it is running
            end. Anything allowed for it that it has not yet taken is dropped.
          </p>
          <p className="honest">
            Then its commands can read and write what you can, and reach any host, except where the
            harness&apos;s own settings stop them. purlis&apos;s guards still check each command
            where the harness runs them: Codex does only once you trust them there. They are not a
            sandbox.
          </p>
          <p className="honest">
            <span className="ui-text-strong">
              Until this chat is restarted, hibernated or closed.
            </span>{" "}
            Tasks it already started keep their sandbox.
          </p>
        </>
      }
      cancel={{ unavailable: busy }}
      main={{
        children: "Restart without the sandbox",
        working: "Restarting without the sandbox…",
        variant: "grants",
        // Unavailable while it works, never disabled: the keyboard stays on it, for a refusal.
        "aria-disabled": busy || left || undefined,
        "aria-busy": busy,
        onPress: restart,
      }}
    >
      <TextField
        label="Why (optional)"
        value={why}
        onChange={setWhy}
        maxLength={MOST_WHY_CHARS}
        isDisabled={busy}
        help="Kept on this machine with the record that this chat ran without the sandbox. Return here does nothing."
      />
      {said !== undefined && (
        <p className="trouble" role="alert">
          {said}
        </p>
      )}
    </AlertDialog>
  );
}
