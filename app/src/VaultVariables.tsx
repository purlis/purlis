// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import type { UnreadFor, VaultIdentity, VaultLeftItem } from "./bindings";
import { Notice } from "./Notice";
import { boxReached, focusOnTheSecondFrame } from "./vaultBoxAsk";
import { Badge, type BadgeVariant } from "./ui/badge/Badge";
import { Button, ButtonRow } from "./ui/button/Button";
import { TextField } from "./ui/field/Field";

/** `$A, $B`: variables as a sentence names them. */
const listed = (identity: VaultIdentity[]) => identity.map((one) => `$${one.variable}`).join(", ");

/**
 * **A vault read through several variables: a row for each** (#1528). A token is stored one
 * variable at a time: a row says where that variable's token is, and its box stores that one.
 *
 * Nothing here reads the keychain to draw: a badge says what the core knows from its own record
 * and from purlis's environment. Each box is uncontrolled and read once at the press.
 */
export function VaultVariables({
  identity,
  unread,
  stored,
  busy,
  focusFirst,
  onStore,
}: {
  /** Once per variable. */
  identity: VaultIdentity[];
  /** What kept the vault's contents from being read, when they were not. */
  unread?: UnreadFor;
  /** The variable whose token the last press stored. */
  stored?: string;
  busy: boolean;
  /** Put the keyboard on the first box of a variable with no token (the Doctor's Open). */
  focusFirst: boolean;
  /** Stores one variable's token; whether it was kept. */
  onStore: (variable: string, token: string) => Promise<boolean>;
}) {
  const missing = identity.filter((one) => one.held === "unset");
  return (
    <>
      <p>
        {`This vault reads through ${identity.length} variables.`}
        {missing.length > 0 ? ` It still needs ${listed(missing)}.` : ""}
      </p>
      <ul className="vault-variables" aria-label="Variables this vault reads through">
        {identity.map((one) => (
          <VariableRow
            key={one.variable}
            one={one}
            unread={unread}
            outcome={stored === one.variable ? outcomeOf(missing, unread) : undefined}
            busy={busy}
            focus={focusFirst && one.variable === missing[0]?.variable}
            onStore={onStore}
          />
        ))}
      </ul>
    </>
  );
}

/** What the read after a store came to, said on the row that stored. */
function outcomeOf(missing: VaultIdentity[], unread: UnreadFor | undefined): string {
  if (unread === undefined) return "Stored, and the vault was read.";
  if (missing.length > 0) return `Stored. The vault still needs ${listed(missing)}.`;
  return "Stored, and the vault still could not be read: the reason is above.";
}

/** A variable's badge and sentence, by where its token is. */
function stateOf(
  one: VaultIdentity,
  unread: UnreadFor | undefined,
): { badge: string; variant: BadgeVariant; says: string } {
  const name = `$${one.variable}`;
  if (one.held === "unset") {
    return {
      badge: "No token yet",
      variant: "waiting",
      says: `Paste the service-account token for ${name}. It goes straight into your system keychain.`,
    };
  }
  if (one.held === "environment") {
    return {
      badge: "In purlis's environment",
      variant: "neutral",
      says: `purlis reads ${name} from its own environment. Move it, or paste a token here.`,
    };
  }
  return unread === undefined
    ? {
        badge: "In your system keychain",
        variant: "ok",
        says: `purlis reads ${name} from your system keychain.`,
      }
    : {
        badge: "Kept, not read",
        variant: "waiting",
        says: `${name} is kept in your system keychain. The vault could not be read: the reason is above.`,
      };
}

function VariableRow({
  one,
  unread,
  outcome,
  busy,
  focus,
  onStore,
}: {
  one: VaultIdentity;
  unread?: UnreadFor;
  outcome?: string;
  busy: boolean;
  focus: boolean;
  onStore: (variable: string, token: string) => Promise<boolean>;
}) {
  const name = `$${one.variable}`;
  const { badge, variant, says } = stateOf(one, unread);
  /** A kept token's box is drawn only once Change is pressed. */
  const kept = one.held === "keyring";
  const [changing, setChanging] = useState(false);
  const [filled, setFilled] = useState(false);
  const [storing, setStoring] = useState(false);
  const box = useRef<HTMLInputElement>(null);
  const change = useRef<HTMLButtonElement>(null);
  /** Where the keyboard goes once the row is drawn again. */
  const next = useRef<"box" | "change">(undefined);
  const drawn = !kept || changing;

  useEffect(() => {
    if (next.current === "box") box.current?.focus();
    if (next.current === "change") change.current?.focus();
    next.current = undefined;
  }, [changing, kept, storing]);

  useEffect(() => {
    if (!focus) return;
    // After whatever closed to get here (the Doctor's dialog) has given the focus back.
    return focusOnTheSecondFrame(box, boxReached);
  }, [focus]);

  const store = async () => {
    const token = box.current?.value ?? "";
    if (token === "" || busy) return;
    if (box.current) box.current.value = "";
    setStoring(true);
    // A refused store goes back to the emptied box, for the token again: Store has nothing to
    // store, so it could not keep the keyboard. The refusal is said above, as an alert.
    let to: "box" | "change" = "box";
    try {
      if (await onStore(one.variable, token)) to = "change";
    } finally {
      next.current = to;
      setStoring(false);
      setFilled(false);
      if (to === "change") setChanging(false);
    }
  };

  return (
    <li className="vault-variable" data-variable={one.variable}>
      <p>
        <code>{name}</code> <Badge variant={variant}>{badge}</Badge>
      </p>
      <p>{says}</p>
      {outcome !== undefined && <p>{outcome}</p>}
      {drawn ? (
        <ButtonRow className="vault-identity-put">
          <TextField
            inputRef={box}
            className="vault-token"
            type="password"
            aria-label={`Token for ${name}`}
            placeholder="Paste the token"
            isDisabled={busy}
            onChange={setFilled}
            onKeyDown={(e) => {
              if (e.key === "Enter") void store();
              if (e.key === "Escape" && kept) {
                next.current = "change";
                setFilled(false);
                setChanging(false);
              }
            }}
          />
          <Button
            pending={storing}
            unavailable={busy}
            isDisabled={!filled}
            onPress={() => void store()}
            aria-label={`Store the token for ${name}`}
          >
            Store
          </Button>
        </ButtonRow>
      ) : (
        <Button
          ref={change}
          size="sm"
          unavailable={busy}
          onPress={() => {
            next.current = "box";
            setChanging(true);
          }}
          aria-label={`Change the token for ${name}`}
          className="panel-view"
        >
          Change
        </Button>
      )}
    </li>
  );
}

/**
 * **What a store replaced and could not remove** (#1528): one trouble Notice per item, read from
 * purlis's record each time the tab opens, until it is removed. It names that item alone.
 */
export function VaultLeftBehind({
  vault,
  items,
  removing,
  focusFirst,
  onRemove,
  onCopy,
}: {
  vault: string;
  items: VaultLeftItem[];
  /** Whether a removal is on its way: a second press sends nothing. */
  removing: boolean;
  /** Put the keyboard on the first one's Remove it again (the Doctor's Open, #9770). */
  focusFirst: boolean;
  onRemove: (item: VaultLeftItem) => void;
  onCopy: (item: VaultLeftItem) => void;
}) {
  const first = useRef<HTMLButtonElement>(null);
  const asked = focusFirst && items.length > 0;
  useEffect(() => {
    if (!asked) return;
    // After whatever closed to get here (the Doctor's dialog) has given the focus back.
    return focusOnTheSecondFrame(first, boxReached);
  }, [asked]);
  return (
    <>
      {items.map((item, at) => (
        <Notice
          key={`${item.service}/${item.account}`}
          cause={`vault-token-left:${vault}:${item.service}`}
          tone="trouble"
          fixes={[
            {
              label: "Remove it again",
              busy: removing,
              onPress: () => onRemove(item),
              button: at === 0 ? first : undefined,
            },
            { label: "Copy service and account", onPress: () => onCopy(item) },
          ]}
        >
          {`The new token is in use. purlis could not remove the old one from your system keychain: ${item.why}. It is under service ${item.service}, account ${item.account}.`}
        </Notice>
      ))}
    </>
  );
}
