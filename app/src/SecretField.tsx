// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useId, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { commands, type PlaneId } from "./bindings";
import { SecretValueDialog } from "./SecretValueDialog";
import type { RowIds } from "./settings/components";
import { NEW_VAULT, PICK_VAULT, askSettingsAction, openVault } from "./settings/links";
import { Button } from "./ui/button/Button";
import { VaultEntryPicker, type VaultEntries, type VaultEntry } from "./VaultEntryPicker";

/** What a pasted literal is answered with. It is never said back. */
const LITERAL =
  "This field names a vault entry and never holds a secret itself, so nothing was pasted. Keep the secret in a vault with New secret…, then pick it here.";

const NO_VAULT = "This project has no vault yet. Make one with New vault… first.";

type Listed = { entries?: readonly VaultEntries[]; refused?: string };

/** `entries` with the one the field holds, which stays shown before the vaults are read and where
 *  no list holds it. */
function withHeld(
  entries: readonly VaultEntries[],
  held: VaultEntry | undefined,
): readonly VaultEntries[] {
  if (held === undefined) return entries;
  const own = entries.find((one) => one.vault === held.vault);
  if (own?.keys.includes(held.key)) return entries;
  const shown = { ...own, vault: held.vault, keys: [...(own?.keys ?? []), held.key] };
  return own === undefined
    ? [...entries, shown]
    : entries.map((one) => (one === own ? shown : one));
}

/**
 * **A field whose value is a secret names a vault entry** (#3186; spec #1221, story 36): a picker
 * of the person's entries, vault by vault, with **New secret…** last, which keeps a value in a
 * vault and has the field name it. The field holds two names and never a value.
 *
 * **A pasted literal is refused**, on the closed field and in its list's filter alike: nothing is
 * taken, the words that say so never quote it, and a link goes to the vault. Text that names an
 * entry listed is no literal: a key's name filters, and `vault:<vault>/<key>` picks it.
 *
 * **Nothing typed at the closed field picks** (a select's typeahead, ← and →): a secret typed
 * where it does not go would name whatever entry it starts like.
 *
 * The vaults are read as the list opens, or a paste is judged, never before: a 1Password vault's
 * keys are its program's answer, which may ask the person.
 */
export function SecretField({
  ids,
  plane,
  picked,
  required,
  onPick,
  onLeave,
  onNew,
}: {
  ids: Pick<RowIds, "id" | "labelledBy" | "describedBy" | "label">;
  plane: PlaneId;
  picked: VaultEntry | undefined;
  /** The field cannot go without an entry, so its list offers no None. */
  required?: boolean;
  onPick: (to: VaultEntry | undefined) => void;
  /** The person follows the link to the vault: what stands over the project (a dialog) closes. */
  onLeave?: () => void;
  /** New secret… was picked, with the vaults it may be kept in: for a field in a dialog, whose
   *  owner steps it aside and asks with {@link NewSecret}, as no dialog opens another. A field
   *  outside one asks itself. */
  onNew?: (vaults: readonly string[]) => void;
}) {
  const [listed, setListed] = useState<Listed>({});
  const [open, setOpen] = useState(false);
  const [pasted, setPasted] = useState(false);
  const [making, setMaking] = useState(false);
  const line = useId();
  const reading = useRef(0);
  const entries = listed.entries ?? [];
  const noVault = listed.entries?.length === 0;

  /** Reads the vaults' entries; what was listed stays shown meanwhile. */
  const read = async (): Promise<readonly VaultEntries[]> => {
    const mine = ++reading.current;
    const said = await commands
      .vaultEntries(plane)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    const now = said.status === "ok" && Array.isArray(said.data) ? said.data : [];
    if (mine === reading.current)
      setListed(said.status === "error" ? { refused: said.error } : { entries: now });
    return now;
  };
  const pick = (to: VaultEntry | undefined) => {
    setPasted(false);
    onPick(to);
  };
  const onPaste = (event: ClipboardEvent) => {
    const text = event.clipboardData.getData("text").trim();
    if (text === "") return;
    const typed = text.toLowerCase();
    if (open && entries.some(({ keys }) => keys.some((key) => key.toLowerCase().includes(typed))))
      return;
    event.preventDefault();
    setOpen(false);
    const namedIn = (of: readonly VaultEntries[]) =>
      of
        .flatMap(({ vault, keys }) => keys.map((key) => ({ vault, key })))
        .find((one) => text === `vault:${one.vault}/${one.key}`);
    const named = namedIn(entries);
    if (named !== undefined) return pick(named);
    setPasted(true);
    // Not read yet, the vaults say whether it names an entry, and which way there is to one.
    if (listed.entries === undefined)
      void read().then((now) => {
        const found = namedIn(now);
        if (found !== undefined) pick(found);
      });
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (open || making) return;
    const types = event.key.length === 1 && event.key !== " ";
    const held = event.metaKey || event.ctrlKey || event.altKey;
    if ((types && !held) || event.key === "ArrowLeft" || event.key === "ArrowRight") {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  const leaveFor = (action: string) => {
    onLeave?.();
    askSettingsAction(plane, action);
  };

  return (
    // The list and its filter are portaled, and React hands their paste up to here.
    <div
      className="secret-field"
      onPaste={making ? undefined : onPaste}
      onKeyDownCapture={onKeyDown}
    >
      <VaultEntryPicker
        id={ids.id}
        aria-label={ids.label}
        aria-labelledby={ids.labelledBy}
        aria-describedby={[ids.describedBy, line].filter(Boolean).join(" ")}
        entries={withHeld(entries, picked)}
        picked={picked}
        isInvalid={pasted}
        isOpen={open}
        onOpenChange={(to) => {
          setOpen(to);
          if (to) void read();
        }}
        onPick={pick}
        onClear={required ? undefined : () => pick(undefined)}
        onNew={() => {
          setPasted(false);
          if (onNew) onNew(entries.map((one) => one.vault));
          else setMaking(true);
        }}
        newOff={
          noVault
            ? NO_VAULT
            : listed.entries === undefined
              ? (listed.refused ?? "Reading your vaults…")
              : undefined
        }
      />
      {pasted ? (
        <div id={line} className="ui-setting-error" role="alert">
          <p>{LITERAL}</p>
        </div>
      ) : (
        <p id={line} className="ui-text-meta" role="status">
          {listed.refused !== undefined
            ? `purlis could not list your vaults' entries: ${listed.refused}`
            : noVault
              ? NO_VAULT
              : picked === undefined
                ? "The secret stays in its vault. This only names its entry."
                : `In vault ${picked.vault}.`}
        </p>
      )}
      {(noVault || (pasted && (listed.entries ?? listed.refused) !== undefined)) && (
        <Button
          size="sm"
          onPress={() =>
            leaveFor(
              noVault ? NEW_VAULT : picked === undefined ? PICK_VAULT : openVault(picked.vault),
            )
          }
        >
          {noVault
            ? "New vault…"
            : picked === undefined
              ? "Open vault…"
              : `Open vault ${picked.vault}`}
        </Button>
      )}
      {making && (
        <NewSecret
          plane={plane}
          vaults={entries.map((one) => one.vault)}
          vault={picked?.vault}
          onMade={(to) => {
            setMaking(false);
            pick(to);
            void read();
          }}
          onCancel={() => setMaking(false)}
        />
      )}
    </div>
  );
}

/** **A new secret for a field to name**: kept in the vault chosen, then handed back as its entry,
 *  never its value. */
export function NewSecret({
  plane,
  vaults,
  vault: start,
  onMade,
  onCancel,
}: {
  plane: PlaneId;
  vaults: readonly string[];
  vault?: string;
  onMade: (entry: VaultEntry) => void;
  onCancel: () => void;
}) {
  return (
    <SecretValueDialog
      title="New secret"
      doing="Add secret"
      vaults={vaults}
      vault={start}
      onWrite={async (key, value, vault) => {
        const said = await commands
          .vaultSecretAdd(plane, vault, key, value)
          .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
        if (said.status === "error") return said.error;
        onMade({ vault, key });
        return undefined;
      }}
      onCancel={onCancel}
    />
  );
}
