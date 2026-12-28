// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { AlertDialog } from "../ui/dialog/Dialog";

/**
 * **Discard runner {name}'s conversations?**, asked twice before a held runner goes with what its
 * chats left (#4633, ruled 2026-11-02): `first`, then `again`, each with Cancel as the way back.
 */
export function DiscardHeldRunner({
  name,
  ask,
  onGoOn,
  onCancel,
}: {
  name: string;
  ask: "first" | "again";
  onGoOn: () => void;
  onCancel: () => void;
}) {
  // Each ask is a dialog of its own, so the second opens with the keyboard on its Cancel and not
  // on the button the first was answered with: two presses never discard.
  return ask === "first" ? (
    <AlertDialog
      key="first"
      onClose={onCancel}
      title={`Discard runner ${name}'s conversations?`}
      description={
        <p className="came-back ui-text-secondary">
          Its container and home are removed from your Docker, with every conversation and
          everything else its chats left in them.
        </p>
      }
      main={{ children: "Discard…", variant: "danger", onPress: onGoOn }}
    />
  ) : (
    <AlertDialog
      key="again"
      onClose={onCancel}
      title="Discard them for good?"
      description={
        <p className="came-back ui-text-secondary">
          {`Runner ${name}'s conversations cannot be brought back after this. There is no undo.`}
        </p>
      }
      main={{ children: "Discard conversations", variant: "danger", onPress: onGoOn }}
    />
  );
}
