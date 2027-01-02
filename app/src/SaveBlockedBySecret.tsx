// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { commands, type PlaneId, type SecretAt, type SecretFound } from "./bindings";
import { Notice } from "./Notice";
import { showSettingsLink } from "./settings/show";
import { CHOOSE_EDITOR, NO_EDITOR, yourEditor } from "./yourEditor";

/**
 * **The files a save holds back, and the ways out** (ADR 0141).
 *
 * The save commits everything else, so each held file is a Notice here, whatever stage the save is
 * at: the file, and for every value in it that looks like a secret its line, its kind and what was
 * matched with the value hidden, or else why the file is held back. Never the value: the core
 * sends none.
 *
 * - **Open the file** starts the person's editor on the file at that line. The core opens only
 *   a file its own reading of the project names, at the line it read, whatever this window
 *   sends.
 * - **Save again** is the save the Save button runs, for after the line is mended.
 *
 * A finding with no line is one the save read through the file's escapes: the core opens that
 * file at its top.
 */
export function SaveBlockedBySecret({
  plane,
  secrets,
  updatesWait,
  busy,
  onSaveAgain,
}: {
  plane: PlaneId;
  secrets: readonly SecretAt[];
  /** Whether the project has a remote whose changes wait while a file is not saved. */
  updatesWait: boolean;
  /** While a save runs: Save again says it is busy and a press sends nothing. */
  busy: boolean;
  onSaveAgain: () => void;
}) {
  /** What Open the file answered, for the file it answered about. */
  const [said, setSaid] = useState<{ path: string; trouble: string }>();
  const open = (one: SecretAt) => {
    const editor = yourEditor();
    if (editor === undefined) {
      setSaid({ path: one.path, trouble: NO_EDITOR });
      return;
    }
    setSaid(undefined);
    void commands
      .openBlockedFile(plane, one.path, editor)
      .then((done) => {
        if (done.status === "error") setSaid({ path: one.path, trouble: done.error });
      })
      .catch((err: unknown) => setSaid({ path: one.path, trouble: String(err) }));
  };
  return (
    <>
      {secrets.map((one) => {
        const trouble = said?.path === one.path ? said.trouble : undefined;
        return (
          <Notice
            key={one.path}
            cause={`save-blocked-secret:${one.path}`}
            tone="trouble"
            label={`The save holds back ${one.path}`}
            fixes={[
              { label: "Open the file", onPress: () => open(one) },
              { label: "Save again", onPress: onSaveAgain, busy },
            ]}
            // With no editor chosen, Open the file's answer goes where one is chosen (SE-22).
            link={
              trouble === NO_EDITOR
                ? {
                    label: "Choose your editor",
                    onPress: () => showSettingsLink(CHOOSE_EDITOR, plane),
                  }
                : undefined
            }
          >
            {whereAndWhy(one)} It stays on disk, and is not saved. {wayOut(one)}
            {one.was !== null && ` Until then it stays saved as ${one.was}.`}
            {updatesWait && " purlis brings in no updates by itself until it is settled."}
            {trouble !== undefined && ` ${trouble}`}
          </Notice>
        );
      })}
    </>
  );
}

/** Whether a held file has a value that is certainly a credential, which the marks draw red. */
export function holdsDefinite(secrets: readonly SecretAt[] | null | undefined): boolean {
  return (secrets ?? []).some((one) =>
    one.findings.some((found) => found.certainty === "definite"),
  );
}

/** "notes/a.md, line 5: credential assignment (token = ********)", and each other value after it. */
export function whereAndWhy(one: SecretAt): string {
  if (one.findings.length === 0) return `${one.path}: ${one.why}.`;
  const [first, ...others] = one.findings;
  return `${[`${one.path}, ${foundAt(first)}`, ...others.map(foundAt)].join("; ")}.`;
}

function foundAt(found: SecretFound): string {
  const where = found.line === null ? "read through its escapes" : `line ${found.line}`;
  const matched = found.shown === null ? "" : ` (${found.shown})`;
  return `${where}: ${found.kind}${matched}`;
}

/** What settles a held file, by why it is held back. */
function wayOut(one: SecretAt): string {
  switch (one.reason) {
    case "value":
      return "If it is a credential, keep it in a vault and name the vault entry here. If it is not, reword the line. Then save again.";
    case "allowlist":
      return "Read the change. To keep it, commit it yourself in a terminal. If it is not yours, undo it.";
    case "link":
      return "Put the file itself there in place of the link, then save again.";
    case "outside":
      return "Move it into the project, then save again.";
    case "unreadable":
      return "Make it plain text or remove it, then save again. If it belongs here as it is, commit it yourself in a terminal.";
    case "large":
      return "Name it in the project's .gitignore, or move it out of the project, then save again.";
    default:
      return "Settle that, then save again.";
  }
}
