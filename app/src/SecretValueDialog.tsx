// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useRef, useState } from "react";
import { Choice, Field, SettingRow } from "./settings/components";
import { Dialog } from "./ui/dialog/Dialog";
import { TextField } from "./ui/field/Field";

/**
 * Asking for a value: a new secret's name and value, or a held secret's new value.
 *
 * **The value box is uncontrolled** — see `VaultTab`. What the component keeps is whether the
 * box has anything in it, so the button knows; the value itself is read at the press, the box
 * is emptied, and the value is handed to the core.
 */
export function SecretValueDialog({
  title,
  secret,
  vaults,
  vault: start,
  doing,
  onWrite,
  onCancel,
}: {
  title: string;
  /** The secret whose value this replaces; a new secret's name is asked for when absent. */
  secret?: string;
  /** The vaults a new secret may be kept in, where the person chooses (#3186): a field that names
   *  an entry. A vault's own tab asks nothing. */
  vaults?: readonly string[];
  /** The vault chosen as it opens; the first when absent. */
  vault?: string;
  /** What the button says. */
  doing: string;
  /** Writes it: nothing when written, the core's sentence when refused. */
  onWrite: (key: string, value: string, vault: string) => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [name, setName] = useState("");
  const [vault, setVault] = useState(start ?? vaults?.[0] ?? "");
  const [filled, setFilled] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const [writing, setWriting] = useState(false);
  const busy = writing;
  const valueBox = useRef<HTMLInputElement>(null);
  const key = secret ?? name.trim();
  // What the act lacks: a name, and a value in the box or, from the press on, in the call. While
  // it works it is unavailable, never disabled (#9953).
  const ready = key !== "" && (filled || writing);

  const submit = async () => {
    const box = valueBox.current;
    if (!ready || writing || box === null) return;
    // **Emptied at the press**, before the core has answered: the value is in the call now, and
    // a refusal asks for it again rather than keeping it on the page for a retry.
    const value = box.value;
    box.value = "";
    setFilled(false);
    setWriting(true);
    const refused = await onWrite(key, value, vault);
    if (refused === undefined) return;
    setTrouble(refused);
    setWriting(false);
    // The value is asked for again, so the keyboard goes where it is typed.
    box.focus();
  };

  // The keyboard starts in the dialog's first box: the name box when a new secret is asked for,
  // else the value box. A click outside answers nothing (`docs/ui-primitives.md`). Escape is
  // Cancel.
  return (
    <Dialog
      onClose={() => {
        // Not while the core is writing: the answer would land on a dialog nobody is looking at.
        if (!busy) onCancel();
      }}
      title={title}
      cancel={{ unavailable: busy, onPress: onCancel }}
      main={{
        children: doing,
        // eslint-disable-next-line purlis/button-at-work -- the value leaves its box at the press, so from then on it is in the call (#9953)
        isDisabled: !ready,
        "aria-disabled": writing || undefined,
        "aria-busy": writing,
        onPress: () => void submit(),
      }}
    >
      {vaults !== undefined && (
        <SettingRow
          label="Vault"
          control={(ids) => (
            <Choice
              kind="select"
              ids={ids}
              value={vault}
              options={vaults.map((one) => ({ value: one, label: one }))}
              disabled={busy}
              onValueChange={setVault}
            />
          )}
        />
      )}
      {secret === undefined && (
        <SettingRow
          label="Name"
          control={(ids) => <Field ids={ids} kind="text" value={name} onChange={setName} />}
        />
      )}
      <SettingRow
        label={secret === undefined ? "Value" : "New value"}
        help="It goes into the vault and nowhere else. purlis never shows it here."
        control={(ids) => (
          // **A box that holds its own words, not a settings `Field`**: a `Field` is controlled,
          // and a secret's value is never held in React state (see above).
          <TextField
            id={ids.id}
            inputRef={valueBox}
            className="ui-setting-box"
            type="password"
            // What keeps a password manager from filling it; WebKit ignores `off` here.
            autoComplete="new-password"
            aria-labelledby={ids.labelledBy}
            aria-describedby={ids.describedBy}
            onChange={setFilled}
          />
        )}
      />
      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </Dialog>
  );
}
