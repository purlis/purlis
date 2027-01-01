// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import type { HeldBack } from "../bindings";
import { AlertDialog } from "../ui/dialog/Dialog";
import { othersSaid } from "./heldBackWords";

/**
 * **What a yes lets phones read, asked before they can** (#10619): each open chat by name, with how much of it,
 * and what may come with it. An alert dialog, so the keyboard starts on Cancel, and its answer grants, so Return
 * never presses it.
 */
export function ShowPhonesAgain({
  held,
  onCancel,
  onShow,
}: {
  held: HeldBack;
  onCancel: () => void;
  onShow: () => void;
}) {
  const others = othersSaid(held);
  return (
    <AlertDialog
      onClose={onCancel}
      title="Let phones read these chats?"
      description={
        <p>
          purlis can't tell whether one of them was given a secret it can't mask. If one was, that
          secret may reach your paired phones as it is.
        </p>
      }
      main={{ children: "Show on phones", variant: "grants", onPress: onShow }}
    >
      {held.chats.length > 0 ? (
        <ul aria-label="What phones can read then">
          {held.chats.map(({ name, project, asks_only }, at) => (
            <li key={`${at}:${name}`}>
              <bdi>{name}</bdi> in <bdi>{project}</bdi>
              {asks_only ? ": what it asks" : ": what it says, shows and asks"}
            </li>
          ))}
        </ul>
      ) : (
        <p>None of them is open now.</p>
      )}
      {others !== "" && <p>{others}</p>}
      <p>A chat purlis knows was given such a secret stays hidden.</p>
    </AlertDialog>
  );
}
