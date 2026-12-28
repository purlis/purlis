// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The step between Allow and the act** (#9763, ADR 0135): the phone asks for its own unlock,
 * and this says so, what came of it, and the ways on. It draws the step and asks nothing itself:
 * the card that holds it asks the injected unlock.
 */
import { Button, ButtonRow } from "../ui/button/Button";
import { asASentence } from "./said";

/** Where the step is: the phone is asking, it was not unlocked, or it could not ask. */
export type UnlockAt = { is: "asking" } | { is: "declined" } | { is: "failed"; why: string };

export function UnlockStep({
  at,
  name,
  label,
  onAgain,
  onCancel,
}: {
  at: UnlockAt;
  /** What the phone's unlock is called: "Face ID". */
  name: string;
  /** The answer it is for: "Allow once". */
  label: string;
  onAgain: () => void;
  onCancel: () => void;
}) {
  return (
    <>
      <p role="status" className="ui-text-body">
        {at.is === "asking"
          ? `Use ${name} to answer: ${label}.`
          : at.is === "declined"
            ? `${name} didn't go through, so nothing was sent.`
            : `Nothing was sent. ${asASentence(at.why)}`}
      </p>
      <ButtonRow size="touch" role="group" aria-label="Unlock">
        {at.is !== "asking" && <Button onPress={onAgain}>Try again</Button>}
        <Button variant="ghost" onPress={onCancel}>
          Cancel
        </Button>
      </ButtonRow>
    </>
  );
}
