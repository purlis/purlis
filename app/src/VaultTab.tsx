// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { Eye, EyeOff, KeyRound, LoaderCircle, Plus, Search } from "lucide-react";
import { EmptyState } from "./ui/empty-state/EmptyState";
import {
  commands,
  type NeedPersona,
  type PlaneId,
  type UnreadFor,
  type VaultContents,
  type VaultIdentity,
  type VaultLeftItem,
  type VaultLink,
  type VaultSecret,
} from "./bindings";
import { SAID, SUBMENU } from "./menuWords";
import { SecretNeedLine } from "./SecretNeedLine";
import { Field, SettingRow } from "./settings/components";
import { counted } from "./Vaults";
import { saidOfTheOldExport, saidOfTheOthers, VaultSignIn } from "./VaultSignIn";
import { boxReached, focusOnTheSecondFrame, useAskedBox } from "./vaultBoxAsk";
import { VaultLeftBehind, VaultVariables } from "./VaultVariables";
import { providerName } from "./vaultProviders";
import { Button, ButtonRow, ToggleButton } from "./ui/button/Button";
import { AlertDialog, Dialog } from "./ui/dialog/Dialog";
import { TextField } from "./ui/field/Field";
import { Menu, MenuItem, MenuSeparator, MenuWords, Submenu } from "./ui/menu/Menu";
import { MenuTip, useRested } from "./ui/menu/MenuTip";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "./ui/table/Table";

/**
 * **One vault, in a tab of its own** (charter-app#235): its name, its provider and how many
 * secrets it holds, a search box, **Add**, and a table of NAME / SIZE / UPDATED whose rows each
 * have a menu — Edit value, Rename, Copy, Delete — and an eye that reveals the value.
 *
 * A view like the persona's (`tabs.ts`: `{ from: null, view: "vault", key: <name> }`), opened
 * by the one `open_view` path the palette, the Vaults panel and a relaunch all take — but drawn
 * by this component rather than from panel blocks, because a table the operator writes to is
 * not something the panel vocabulary has words for, and should not grow them.
 *
 * **No value is in the document unless the operator asked to see it.** Nothing this tab reads
 * carries one: `vault_open`, every write and a copy answer with names, size bands and times, and
 * `vaults.rs`'s test serializes every answer looking for the values it wrote. A value comes in
 * two ways only:
 *
 * - **the eye** (charter-app#236): `vault_secret_reveal` answers with that one value, which is
 *   shown for {@link SHOWN_FOR_MS} and then dropped from state and the page. Pressing the eye
 *   again, or Escape, drops it sooner; revealing another drops it first; so does any write.
 * - **a box the operator types into**, which is **uncontrolled**: React writes a controlled
 *   input's value into its `value` attribute, which is markup — a copy of the page, a devtools
 *   snapshot, an accessibility dump would all carry it. Read from the element once, at the press,
 *   and emptied there.
 *
 * **Copy never brings the value here.** The core reads it, puts it on the clipboard itself, and
 * a minute later clears the clipboard if it still holds it (`vaults.rs`, `clear_later`). The
 * timer is the core's, so a tab or a window that closes within the minute leaves nothing behind.
 *
 * **A 1Password token moves into your system keychain from here** (charter-app#237). Where the vault is
 * read through an identity variable charter's environment carries (`$OP_TEAM_TOKEN`), the header
 * offers "Move this token into your system keychain": `vault_identity_move` reads the token in the core,
 * stores it in the keyring and answers with the vault's names. The token never comes here, and
 * no chat carries an `OP_*` variable, so after the move the keyring is where every `charter
 * secret` finds it.
 *
 * **A vault whose contents could not be read still says whose token it needs** (#1526). Reading
 * a 1Password vault takes its token, so the tab of a vault whose token is nowhere is the one tab
 * that must draw the box that stores it: the core answers such a vault with `refused` (why, and
 * what kind of failure), no secrets and its identity all the same, and the tab draws the
 * refusal, the box and nothing that would read as an empty vault. A stored token's answer is the
 * vault read again, so the table follows by itself. What is said beside the box follows the
 * kind: a program that is missing, a network that is down and a refused sign-in are not the
 * same advice, and only the last is the token's fault.
 *
 * **A token is stored for this vault alone.** Other vaults read through the same variable that
 * still have none are named under it, each a link to its own tab, where its token is put in.
 * A tab already open hears of a store made in another ({@link STORED}) and reads again, so
 * what it points at is not stale.
 *
 * **How a 1Password vault signs in is changed from here** (#1527): *Change how this vault signs
 * in* opens {@link VaultSignIn} for this vault, which is also how a vault bound to an environment
 * variable comes to keep its token in your system keychain. The token is handed to the core there and is
 * never in this tab; the answer is the vault read again, with no restart.
 *
 * **A tab a launch put back reads nothing until the person presses for it** (#1660), where
 * reading the vault reads more than files: a 1Password vault's table is `op`'s answer, which
 * takes the vault's token — a Keychain read macOS may ask about — and `op` may read the
 * 1Password app's own data. A tab nobody opened at this launch must not make macOS ask
 * anything, so it waits ({@link Waiting}) and reads on *Read*, as an extension's put-back view
 * asks its program on a press. What the vault is comes from `vault_list`, which reads no secret
 * and runs no provider, and says of each vault whether opening it reads a secret
 * (`reads_on_open`, as the core knows its provider): one that does not is read at once, and one
 * the listing does not name waits.
 *
 * **A key's value can be marked as no 2FA seed from its row's menu** (#5237), the one way a mark
 * is made: a plain fill refuses a value that looks like a seed, and its refusal sends the person
 * here. The row says it is marked, by name: nothing is read to say so.
 *
 * **Every write answers with the vault as it now is**, so the table is redrawn from the core's
 * answer and never patched by hand here; `onChanged` tells the window, whose Vaults panel counts
 * the secrets too.
 */
export function VaultTab({
  plane,
  vault,
  onChanged,
  onOpenVault,
  actions,
  waits = false,
  onAsk,
}: {
  plane: PlaneId;
  vault: string;
  /** Put back by a launch and not pressed for yet (`tabs.Content.waits`, #1660). */
  waits?: boolean;
  /** The person pressed *Read* on a tab that waits: the window stops it waiting. */
  onAsk?: () => void;
  /** Open another vault's tab: what a vault named as still having no token is a link to. */
  onOpenVault?: (vault: string) => void;
  /** A write changed the vault: the window reads its vault list again. */
  onChanged: () => void;
  /** Buttons for the heading — Delete vault… (SI-3), the catalogue's row drawn by the view. */
  actions?: ReactNode;
}) {
  const [said, setSaid] = useState<{ contents?: VaultContents; trouble?: string }>();
  /** For a put-back tab, whether its vault is read from files alone: `undefined` until the
   *  listing answers. */
  const [fromFiles, setFromFiles] = useState<boolean>();
  const [query, setQuery] = useState("");
  const [asking, setAsking] = useState<Asking>();
  const [shown, setShown] = useState<Shown>();
  const [note, setNote] = useState<{ said: string; trouble?: boolean }>();
  /** The personas a key here may be remembered for (#5240): a row offers those that do not
   *  declare its key. Names only. */
  const [needPersonas, setNeedPersonas] = useState<NeedPersona[]>([]);
  /** The line being read and edited, from a row's *Offer as a Secret need*. */
  const [remembering, setRemembering] = useState<{ persona: NeedPersona; key: string }>();
  const [moving, setMoving] = useState(false);
  /** Whether an old token's removal is on its way. */
  const [removing, setRemoving] = useState(false);
  const removingNow = useRef(false);
  const tab = useRef<HTMLElement>(null);
  /** The variable whose token the last press stored, for its row to say what came of it. */
  const [storedFor, setStoredFor] = useState<string>();
  /** Whether the Doctor asked for this vault's empty box. */
  const boxAsked = useAskedBox(plane, vault);
  /** Whether *Change how this vault signs in* is open, and whether the core is at work for it. */
  const [changing, setChanging] = useState(false);
  const [changingBusy, setChangingBusy] = useState(false);
  /** Bumped to read the vault again: Read again, and a token stored in another vault's tab. */
  const [again, setAgain] = useState(0);
  /** Whether this vault is read through a token, for the listener below to ask. */
  const declares = useRef(false);
  /** Which press of an eye is the latest, so an answer to an earlier one is dropped. */
  const pressed = useRef(0);
  /** The secret whose reveal is on its way, so a second press cancels it rather than asks again. */
  const coming = useRef<string | undefined>(undefined);

  const hide = useCallback(() => {
    pressed.current += 1;
    coming.current = undefined;
    setShown(undefined);
  }, []);

  const reveal = async (key: string) => {
    const again = shown?.key === key || coming.current === key;
    hide();
    if (again) return;
    const mine = pressed.current;
    coming.current = key;
    setNote(undefined);
    const answer = await settled(commands.vaultSecretReveal(plane, vault, key));
    if (mine !== pressed.current) return;
    coming.current = undefined;
    if (answer.status === "error") setNote({ said: answer.error, trouble: true });
    else {
      setShown({ key, value: answer.data });
      void readForNote();
    }
  };

  /** After a reveal or a copy from a keyring vault, its vault read again: the read may have
   *  moved its items under purlis's access rule, and the core hands over the one note that says
   *  so to the next answer that reads the vault (#1180). Said after `done`, what the press
   *  already said, when there is one. */
  const readForNote = async (done?: string) => {
    if (said?.contents?.provider !== "keyring") return;
    const answer = await settled(commands.vaultOpen(plane, vault));
    if (answer.status !== "ok") return;
    setSaid({ contents: answer.data });
    const note = answer.data.note;
    if (note != null) setNote({ said: done === undefined ? note : `${done} ${note}` });
  };

  useEffect(() => {
    if (shown === undefined) return;
    const gone = setTimeout(hide, SHOWN_FOR_MS);
    // Escape anywhere in the window, not only in this tab: it only ever hides, and a value on
    // the screen is the one thing an operator reaching for Escape wants gone.
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") hide();
    };
    window.addEventListener("keydown", escape);
    return () => {
      clearTimeout(gone);
      window.removeEventListener("keydown", escape);
    };
  }, [shown, hide]);

  const copy = async (key: string) => {
    setNote(undefined);
    const answer = await settled(commands.vaultSecretCopy(plane, vault, key));
    if (answer.status === "error") {
      setNote({ said: answer.error, trouble: true });
      return;
    }
    const copied = `Copied ${key}. The clipboard clears in a minute, unless something else is copied first.`;
    setNote({ said: copied });
    void readForNote(copied);
  };

  /** Store a token the operator pasted, or move the one charter's environment already has. The
   *  answer's `identity_in_app_env` decides the note: a paste keeps the token out of the app's
   *  environment, so no chat can read it; a move leaves the export in the app's process, so the
   *  note says to relaunch (#271 review, U3). */
  const store = async (how: "put" | "move", token?: string, variable?: string) => {
    setMoving(true);
    setNote(undefined);
    setStoredFor(undefined);
    const answer = await settled(
      how === "put"
        ? commands.vaultIdentityPut(plane, vault, variable ?? null, token ?? "")
        : commands.vaultIdentityMove(plane, vault),
    );
    setMoving(false);
    if (answer.status === "error") {
      setNote({ said: answer.error, trouble: true });
      return false;
    }
    setSaid({ contents: answer.data });
    onChanged();
    // The other open vault tabs of this project read again: what they point at has changed.
    window.dispatchEvent(new CustomEvent<Stored>(STORED, { detail: { plane, vault } }));
    setStoredFor(variable);
    const names = variable === undefined ? named(answer.data.identity) : `$${variable}`;
    const stillExported = answer.data.identity_in_app_env;
    const relaunch =
      stillExported.length > 0
        ? ` Your shell still exports ${stillExported.map((v) => `$${v}`).join(", ")}, which a chat can still read from purlis's own environment — quit and relaunch purlis from a shell that does not, and remove the export from your shell's startup files.`
        : "";
    // Never "stored" alone beside a refusal: the token is in your system keychain and the read that
    // followed still failed, and the reason for that is the sentence above the box.
    const unread = answer.data.refused !== null;
    const moved = answer.data.note == null ? "" : ` ${answer.data.note}`;
    setNote({
      said: unread
        ? `${sentence(names)} is stored in your system keychain, and the vault still could not be read: the reason is above.${relaunch}${moved}`
        : `Stored ${names} in your system keychain. purlis reads it from there, and no chat is given the token.${relaunch}${moved}`,
      trouble: unread || relaunch !== "",
    });
    return true;
  };

  /** Remove again an item a store left behind; the answer is the vault as it now is. */
  const removeLeft = async (item: VaultLeftItem) => {
    if (removingNow.current) return;
    removingNow.current = true;
    setRemoving(true);
    setNote(undefined);
    const answer = await settled(
      commands.vaultIdentityRemoveLeft(plane, vault, item.service, item.account),
    );
    removingNow.current = false;
    setRemoving(false);
    if (answer.status === "error") {
      setNote({ said: answer.error, trouble: true });
      return;
    }
    setSaid({ contents: answer.data });
    setNote({ said: "Removed the old token from your system keychain." });
    // The Notice that held the pressed button is gone: the keyboard stays in this tab.
    tab.current?.focus();
    onChanged();
  };

  const copyLeft = async (item: VaultLeftItem) => {
    try {
      await navigator.clipboard.writeText(`service ${item.service}\naccount ${item.account}`);
      setNote({ said: "Copied the service and account." });
    } catch (err) {
      setNote({ said: `Could not copy: ${String(err)}`, trouble: true });
    }
  };

  useEffect(() => {
    if (note === undefined || note.trouble) return;
    const gone = setTimeout(() => setNote(undefined), NOTE_FOR_MS);
    return () => clearTimeout(gone);
  }, [note]);

  useEffect(() => {
    if (!waits) return;
    let gone = false;
    void commands
      .vaultList(plane)
      .then((answer) => {
        if (gone) return;
        const listed =
          answer.status === "ok" ? answer.data.find((one) => one.name === vault) : undefined;
        setFromFiles(listed !== undefined && !listed.reads_on_open);
      })
      .catch(() => {
        if (!gone) setFromFiles(false);
      });
    return () => {
      gone = true;
    };
  }, [plane, vault, waits]);

  /** Whether the vault may be read now: asked for, or put back and read from files alone. */
  const mayRead = !waits || fromFiles === true;

  useEffect(() => {
    if (!mayRead) return;
    // No reset to "opening" here: the tab is keyed by plane and vault (`Views.tsx`), so a pane
    // that comes to show another vault is a new tab from its first render.
    let gone = false;
    void commands
      .vaultOpen(plane, vault)
      .then((answer) => {
        if (gone) return;
        setSaid(answer.status === "error" ? { trouble: answer.error } : { contents: answer.data });
        // The one note that the vault's items were moved (#1180), when this read took it.
        if (answer.status === "ok" && answer.data.note != null) setNote({ said: answer.data.note });
      })
      .catch((err: unknown) => {
        if (!gone) setSaid({ trouble: String(err) });
      });
    return () => {
      gone = true;
    };
  }, [plane, vault, again, mayRead]);

  useEffect(() => {
    if (!mayRead) return;
    let gone = false;
    void commands
      .secretNeedPersonas(plane, vault)
      .then((answer) => {
        // A list, or nothing to offer: a mock or an older core that answers none draws no row.
        if (!gone && answer.status === "ok" && Array.isArray(answer.data))
          setNeedPersonas(answer.data);
      })
      .catch(() => {});
    return () => {
      gone = true;
    };
  }, [plane, vault, again, mayRead]);

  useEffect(() => {
    declares.current = (said?.contents?.identity.length ?? 0) > 0;
  }, [said]);

  useEffect(() => {
    // A token stored in ANOTHER vault's tab of this project: a vault read through a token reads
    // again, since which vaults still have none is part of what it shows.
    const stored = (event: Event) => {
      const from = (event as CustomEvent<Stored>).detail;
      if (from.plane === plane && from.vault !== vault && declares.current) {
        setAgain((was) => was + 1);
      }
    };
    window.addEventListener(STORED, stored);
    return () => window.removeEventListener(STORED, stored);
  }, [plane, vault]);

  /**
   * One write, answered: the vault as it now is replaces the table and the dialog closes, or the
   * core's sentence comes back for the dialog to show beside what the operator was doing.
   */
  const write = async (asked: Promise<VaultAnswer>): Promise<string | undefined> => {
    try {
      const answer = await asked;
      if (answer.status === "error") return answer.error;
      setSaid({ contents: answer.data });
      if (answer.data.note != null) setNote({ said: answer.data.note });
      setAsking(undefined);
      // The value shown may be the one just replaced, or under a name that has gone.
      hide();
      onChanged();
      return undefined;
    } catch (err) {
      return String(err);
    }
  };

  /** Taking the mark off narrows what a chat can fill, so it asks nothing first. */
  const unmarkNoSeed = async (key: string) => {
    setNote(undefined);
    const refused = await write(commands.vaultSecretUnmarkNoSeed(plane, vault, key));
    if (refused !== undefined) setNote({ said: refused, trouble: true });
  };

  const contents = said?.contents;
  const secrets = useMemo(() => {
    const wanted = query.trim().toLowerCase();
    const all = contents?.secrets ?? [];
    return wanted === "" ? all : all.filter((one) => one.key.toLowerCase().includes(wanted));
  }, [contents, query]);
  const add = () => setAsking({ doing: "add" });

  /** What the last press was answered with: a refusal, or what was done. Under the tools of a
   *  vault that was read, and under the box of one that was not. */
  const noted = (
    <>
      {note?.trouble && (
        <p className="trouble" role="alert">
          {note.said}
        </p>
      )}
      <p className="vault-note" role="status">
        {note?.trouble ? "" : note?.said}
      </p>
    </>
  );

  const leftBehind = contents && (
    <VaultLeftBehind
      vault={vault}
      items={contents.left_behind}
      removing={removing}
      // The Doctor asked for this tab, and it has no box to fill: what is left to do is here.
      focusFirst={boxAsked && !hasBoxToFill(contents.identity, contents.refused !== null)}
      onRemove={(item) => void removeLeft(item)}
      onCopy={(item) => void copyLeft(item)}
    />
  );

  /** The way to the set-up, under what the tab says of the token: a 1Password vault's alone. */
  const changeSignIn = contents?.provider === "1password" && (
    <p className="vault-identity-change">
      <Button
        size="sm"
        isDisabled={moving}
        onPress={() => setChanging(true)}
        className="panel-view"
      >
        Change how this vault signs in
      </Button>
    </p>
  );

  /** Read the vault again, beside a refusal or a health line that may pass (NO-8's follow-up,
   *  #1296): a provider signed in or unlocked meanwhile is read without reopening the tab. */
  const readAgain = (
    <p>
      <Button size="sm" onPress={() => setAgain((was) => was + 1)} className="panel-view">
        Read again
      </Button>
    </p>
  );

  return (
    <section
      ref={tab}
      tabIndex={-1}
      className="view-pane vault-tab"
      data-testid={`vault-tab-${vault}`}
      aria-label={`Vault ${vault}`}
    >
      {/* **Its first row, with no title in it** (#3147): the tab says which vault this is.
          What kind of vault it is and how much it holds stay, as quiet words. */}
      <div className="view-head">
        {contents && (
          <span className="view-head-says">
            {contents.refused === null
              ? `${providerName(contents.provider)} · ${counted(contents.count)}`
              : providerName(contents.provider)}
          </span>
        )}
        {actions}
      </div>
      <div className="view-body">
        {!mayRead ? (
          fromFiles === false ? (
            <Waiting vault={vault} onAsk={onAsk} />
          ) : (
            // Only the listing is asked, which reads no secret: what kind of vault this is.
            <p className="pending" aria-busy="true">
              <LoaderCircle className="node-icon spinning" />
              Looking up the vault…
            </p>
          )
        ) : said === undefined ? (
          <p className="pending" aria-busy="true">
            <LoaderCircle className="node-icon spinning" />
            Opening the vault…
          </p>
        ) : contents === undefined || contents.refused !== null ? (
          // The core's sentence, which names the vault and what to do. An empty table here would
          // read as a vault with nothing in it.
          <>
            <p className="trouble" role="alert">
              {contents === undefined ? said.trouble : contents.refused?.why}
            </p>
            {/* Not opened at all: no box below to read again from (#1296). */}
            {contents === undefined && readAgain}
            {/* Not read, and read through a token (#1526): under why, the box that stores the
                token, which is the way out. No table, no search and no Add: none of them has
                a vault to act on. */}
            {contents && (
              <>
                {leftBehind}
                <IdentityPanel
                  identity={contents.identity}
                  inAppEnv={contents.identity_in_app_env}
                  unread={contents.refused?.kind ?? "other"}
                  elsewhere={[]}
                  busy={moving}
                  onPut={(token) => void store("put", token)}
                  onPutFor={(variable, token) => store("put", token, variable)}
                  stored={storedFor}
                  focusBox={boxAsked}
                  onMove={() => void store("move")}
                  onAgain={() => setAgain((was) => was + 1)}
                />
                {changeSignIn}
                {noted}
              </>
            )}
          </>
        ) : (
          <>
            {!contents.health.ok && (
              <>
                <p className="trouble" role="alert">
                  {contents.health.detail}
                </p>
                {readAgain}
              </>
            )}
            {leftBehind}
            <IdentityPanel
              identity={contents.identity}
              inAppEnv={contents.identity_in_app_env}
              elsewhere={contents.identity_unset_elsewhere}
              onOpenVault={onOpenVault}
              busy={moving}
              onPut={(token) => void store("put", token)}
              onPutFor={(variable, token) => store("put", token, variable)}
              stored={storedFor}
              focusBox={boxAsked}
              onMove={() => void store("move")}
            />
            {changeSignIn}
            <div className="vault-tools">
              {/* One size for the row: the box is as small as Add beside it. */}
              <TextField
                className="panel-search"
                type="search"
                size="sm"
                icon={<Search aria-hidden="true" />}
                keepsFocus={`vault-search:${vault}`}
                value={query}
                aria-label={`Search secrets in ${vault}`}
                placeholder={`Search ${counted(contents.count)}`}
                onChange={setQuery}
              />
              <Button
                size="sm"
                onPress={add}
                icon={<Plus className="node-icon" aria-hidden="true" />}
                className="panel-view"
              >
                Add
              </Button>
            </div>

            {noted}

            {contents.secrets.length === 0 ? (
              <EmptyState
                mark={KeyRound}
                headline={`${vault} holds no secrets yet`}
                body="A secret's value goes into the vault and is never shown here."
                action={
                  <Button variant="primary" onPress={add}>
                    Add a secret
                  </Button>
                }
                testid="vault-empty"
              />
            ) : secrets.length === 0 ? (
              // Not the empty state: the vault holds secrets, and the search found none of them.
              <p className="none">
                Nothing in {vault} matches “{query.trim()}”.
              </p>
            ) : (
              // A grid of the secrets: one Tab stop, the arrows along the rows and into a row's eye
              // and its ⋯; the ⋯, a right-click or the menu key open the row's menu.
              <Table aria-label={`Secrets in ${vault}`} className="vault-secrets" rowMenus>
                <TableHeader>
                  <TableColumn isRowHeader>Name</TableColumn>
                  <TableColumn>Size</TableColumn>
                  <TableColumn>Updated</TableColumn>
                  <TableColumn hideName>Reveal</TableColumn>
                </TableHeader>
                <TableBody>
                  {secrets.map((one) => (
                    <SecretRow
                      key={one.key}
                      secret={one}
                      value={shown?.key === one.key ? shown.value : undefined}
                      onAsk={setAsking}
                      onReveal={() => void reveal(one.key)}
                      onCopy={() => void copy(one.key)}
                      onUnmarkNoSeed={() => void unmarkNoSeed(one.key)}
                      offerTo={needPersonas.filter((need) => !need.declares.includes(one.key))}
                      onOffer={(persona) => setRemembering({ persona, key: one.key })}
                    />
                  ))}
                </TableBody>
              </Table>
            )}
          </>
        )}
      </div>

      {remembering !== undefined && (
        <RememberDialog
          secret={remembering.key}
          persona={remembering.persona}
          vault={vault}
          onAdd={async (purpose) => {
            const { persona, key } = remembering;
            const answer = await settled(
              commands.rememberSecretNeed(plane, vault, persona.persona, key, purpose),
            );
            if (answer.status === "error") return answer.error;
            setRemembering(undefined);
            setNote({ said: answer.data });
            // Declared as committed, so it isn't read back until it is saved: not offered again.
            setNeedPersonas((was) =>
              was.map((one) =>
                one.persona === persona.persona
                  ? { ...one, declares: [...one.declares, key] }
                  : one,
              ),
            );
            return undefined;
          }}
          onCancel={() => setRemembering(undefined)}
        />
      )}
      {changing && (
        <Dialog
          onClose={() => {
            if (!changingBusy) setChanging(false);
          }}
          title={`How ${vault} signs in`}
        >
          <VaultSignIn
            plane={plane}
            vault={vault}
            name={vault}
            onBusy={setChangingBusy}
            onCancel={() => setChanging(false)}
            onDone={(done) => {
              setChanging(false);
              setChangingBusy(false);
              setSaid({ contents: done.contents });
              hide();
              onChanged();
              // The other open vault tabs read again: a ticked one now has its token.
              window.dispatchEvent(new CustomEvent<Stored>(STORED, { detail: { plane, vault } }));
              const others = [saidOfTheOthers(done), saidOfTheOldExport(done)]
                .filter((said) => said !== "")
                .join(" ");
              const unread = done.contents.refused !== null;
              setNote({
                said: `${
                  unread
                    ? "How this vault signs in is stored, and the vault still could not be read: the reason is above."
                    : "How this vault signs in is stored. purlis reads the vault with it from now on, with no restart."
                }${others === "" ? "" : ` ${others}`}`,
                // An export left to remove is asked of the person: it stays until read.
                trouble: unread || done.skipped.length > 0 || done.no_longer_read.length > 0,
              });
            }}
          />
        </Dialog>
      )}
      {asking?.doing === "add" && (
        <ValueDialog
          title={`Add a secret to ${vault}`}
          doing="Add secret"
          onWrite={(key, value) => write(commands.vaultSecretAdd(plane, vault, key, value))}
          onCancel={() => setAsking(undefined)}
        />
      )}
      {asking?.doing === "edit" && (
        <ValueDialog
          title={`Edit the value of ${asking.secret}`}
          secret={asking.secret}
          doing="Save value"
          onWrite={(key, value) => write(commands.vaultSecretSet(plane, vault, key, value))}
          onCancel={() => setAsking(undefined)}
        />
      )}
      {asking?.doing === "rename" && (
        <RenameDialog
          secret={asking.secret}
          onRename={(to) => write(commands.vaultSecretRename(plane, vault, asking.secret, to))}
          onCancel={() => setAsking(undefined)}
        />
      )}
      {asking?.doing === "no-seed" && (
        <NoSeedDialog
          secret={asking.secret}
          onMark={() => write(commands.vaultSecretMarkNoSeed(plane, vault, asking.secret))}
          onCancel={() => setAsking(undefined)}
        />
      )}
      {asking?.doing === "delete" && (
        <DeleteDialog
          vault={vault}
          secret={asking.secret}
          held={said?.contents?.secrets.find((one) => one.key === asking.secret)}
          onDelete={() => write(commands.vaultSecretDelete(plane, vault, asking.secret))}
          onCancel={() => setAsking(undefined)}
        />
      )}
    </section>
  );
}

/** Identity variables as the tab names them: `$OP_TEAM_TOKEN, $OP_OTHER_TOKEN`. A token kept
 *  in your system keychain and read through no variable (#1527) is "this vault's token". */
function named(identity: VaultIdentity[]): string {
  return byVariable(identity)
    .map((one) => (one.kept ? "this vault's token" : `$${one.variable}`))
    .join(", ");
}

/**
 * The vault's identity once per variable (#1528): two targets bound to one variable are one
 * token. The core decides the box by distinct variables (`identity::sole_source`), so the tab
 * counts the same way, and never draws "needs 2" for a vault one box can store.
 */
function byVariable(identity: VaultIdentity[]): VaultIdentity[] {
  return identity.filter(
    (one, at) => identity.findIndex((other) => other.variable === one.variable) === at,
  );
}

/** Whether the tab draws a box with a token still to paste: the one variable's while its token is
 *  not in the keychain or the vault was not read, or a row's whose token is nowhere. */
function hasBoxToFill(identity: VaultIdentity[], unread: boolean): boolean {
  if (byVariable(identity).length === 1)
    return unread || identity.some((one) => one.held !== "keyring");
  return identity.some((one) => one.held === "unset");
}

/** What a token is for, where a sentence says "the token for …": the variable, or the vault. */
function tokenFor(identity: VaultIdentity[]): string {
  return identity.every((one) => one.kept) ? "this vault" : named(identity);
}

/** `text` with its first letter in upper case, for a name that begins a sentence. */
function sentence(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/**
 * Where the vault's identity token is, under the header, and how to put it in your system keychain
 * (charter-app#237, hardened after the #271 review).
 *
 * **The primary way is a password box**: the operator pastes the token and it goes straight to
 * the keyring, so it never sits in the app's environment where a same-user process could read it.
 * The box is uncontrolled and read once at the press, so the value is not in the page's markup.
 *
 * **Moving the token charter's environment already has** stays as a second offer, for an app
 * launched from a shell that exports it — but it leaves the export in the app's own process, so
 * the note after a move (and this line, while `inAppEnv` is non-empty) says to relaunch.
 *
 * **A vault that could not be read keeps the box** (`unread`, #1526), wherever its token is: with
 * the token nowhere the box is the only way to read the vault at all, and with a token in the
 * Keychain it is how the token is replaced. **What is said beside it is what is known**
 * ({@link KEPT_AND_UNREAD}): the refusal above is the provider's own reason, and most reasons are
 * not the token's, so only a refused sign-in says to replace it.
 *
 * **A vault read through several variables has a row for each** ({@link VaultVariables},
 * #1528), each with its own box, so a token is stored one variable at a time.
 *
 * **Other vaults that still have no token are named, never written** (`elsewhere`): each is a
 * link to its own tab. A vault read through no identity variable shows nothing here.
 */
function IdentityPanel({
  identity,
  inAppEnv,
  unread,
  elsewhere,
  busy,
  onPut,
  onPutFor,
  stored,
  focusBox,
  onMove,
  onAgain,
  onOpenVault,
}: {
  identity: VaultIdentity[];
  inAppEnv: string[];
  /** What kept the vault's contents from being read, when they were not: the box is then drawn
   *  wherever the token is. */
  unread?: UnreadFor;
  /** Other vaults read through the same variable whose token is nowhere. */
  elsewhere: string[];
  busy: boolean;
  onPut: (token: string) => void;
  /** Stores the token of one variable of several; whether it was kept. */
  onPutFor: (variable: string, token: string) => Promise<boolean>;
  /** The variable whose token the last press stored. */
  stored?: string;
  /** The Doctor's Open: put the keyboard on the empty box. */
  focusBox: boolean;
  onMove: () => void;
  /** Read the vault again, for a failure that may pass. */
  onAgain?: () => void;
  onOpenVault?: (vault: string) => void;
}) {
  const box = useRef<HTMLInputElement>(null);
  const oneEmptyBox =
    focusBox && byVariable(identity).length === 1 && hasBoxToFill(identity, unread !== undefined);
  useEffect(() => {
    if (!oneEmptyBox) return;
    // After whatever closed to get here (the Doctor's dialog) has given the focus back.
    return focusOnTheSecondFrame(box, boxReached);
  }, [oneEmptyBox]);
  if (identity.length === 0) return null;
  const variables = byVariable(identity);
  const several = variables.length > 1;

  const stillExported =
    inAppEnv.length > 0 ? (
      <span className="trouble">
        {` Your shell still exports ${inAppEnv.map((v) => `$${v}`).join(", ")}; quit and relaunch purlis without it so no chat can read it from purlis's environment.`}
      </span>
    ) : null;

  const inKeychain = identity.every((one) => one.held === "keyring");
  const others = elsewhere.map((other) => (
    <p key={other}>
      {onOpenVault ? (
        <Button size="sm" onPress={() => onOpenVault(other)} className="panel-view">
          {other}
        </Button>
      ) : (
        other
      )}
      {` also reads through ${named(identity)} and has no token yet. A token is stored per vault: put it in from that vault's tab.`}
    </p>
  ));
  const readAgain = unread !== undefined && onAgain && (
    <Button isDisabled={busy} onPress={onAgain} className="panel-view">
      Read again
    </Button>
  );

  if (several) {
    return (
      <div className="vault-identity">
        {stillExported && <p>{stillExported}</p>}
        <VaultVariables
          identity={variables}
          unread={unread}
          stored={stored}
          busy={busy}
          focusFirst={focusBox}
          onStore={onPutFor}
        />
        <ButtonRow className="vault-identity-put">
          {identity.some((one) => one.held === "environment") && (
            <Button isDisabled={busy} onPress={onMove} className="panel-view">
              Move the tokens from purlis's environment
            </Button>
          )}
          {readAgain}
        </ButtonRow>
        {others}
      </div>
    );
  }

  if (inKeychain && unread === undefined) {
    return (
      <div className="vault-identity">
        <p>
          {`purlis reads ${named(identity)} from your system keychain.`}
          {stillExported}
        </p>
        {others}
      </div>
    );
  }

  const put = () => {
    const token = box.current?.value ?? "";
    if (box.current) box.current.value = "";
    if (token !== "") onPut(token);
  };

  const inEnv = identity.some((one) => one.held === "environment");
  const say = inKeychain
    ? KEPT_AND_UNREAD[unread ?? "other"](named(identity))
    : identity.every((one) => one.held === "unset")
      ? `Paste the service-account token for ${tokenFor(identity)} here. It goes straight into your system keychain; purlis reads it from there, and no chat is given it.`
      : `Read through ${named(identity)}. Put the token in your system keychain, where no chat can read it and purlis finds it for every command.`;
  return (
    <div className="vault-identity">
      <p>
        {say}
        {stillExported}
      </p>
      {/* One size for the row, the field's (#2897): the token box and its ways out line up. */}
      <ButtonRow className="vault-identity-put">
        {/* Holds its own words: a token is never held in React state. */}
        <TextField
          inputRef={box}
          className="vault-token"
          type="password"
          aria-label={`Token for ${tokenFor(identity)}`}
          placeholder="Paste the token"
          isDisabled={busy}
          onKeyDown={(e) => {
            if (e.key === "Enter") put();
          }}
        />
        <Button isDisabled={busy} onPress={put}>
          Put this vault's token in your system keychain
        </Button>
        {inEnv && (
          <Button isDisabled={busy} onPress={onMove} className="panel-view">
            Move the token from purlis's environment
          </Button>
        )}
        {readAgain}
      </ButtonRow>
    </div>
  );
}

/**
 * What the box of a vault says when its token IS in your system keychain and its contents still could
 * not be read, by what kept them (#1526). The reason itself is the core's sentence, drawn above;
 * this says what the box is for in that case, and never blames the token for a failure that is
 * not known to be the token's.
 */
const KEPT_AND_UNREAD: Record<UnreadFor, (names: string) => string> = {
  // Not reached with a token in your system keychain; said plainly all the same.
  "no-token": (names) => `Paste the token for ${names} here.`,
  program: (names) =>
    `purlis reads ${names} from your system keychain, and could not run the program that reads this vault. Nothing says the token is wrong. Storing the token again here pins the program purlis finds now.`,
  "try-again": (names) =>
    `purlis reads ${names} from your system keychain. Nothing says the token is wrong: read again in a moment. The box replaces the token, should you need it.`,
  "sign-in": (names) =>
    `purlis reads ${names} from your system keychain, and the sign-in with it was refused. Paste the right token here to replace it.`,
  other: (names) =>
    `purlis reads ${names} from your system keychain. If it is the token that is wrong, paste the right one here to replace it.`,
};

/** The window event a tab sends when it has stored a token, for the other vault tabs. */
const STORED = "purlis:vault-token-stored";

/** What {@link STORED} carries: whose token was stored. Names, never a value. */
type Stored = { plane: PlaneId; vault: string };

/** What the core answers every vault command with: the vault as it now is, or its refusal. */
type VaultAnswer = Awaited<ReturnType<typeof commands.vaultOpen>>;

/** How long a revealed value stays on the page. */
const SHOWN_FOR_MS = 30_000;

/** A put-back vault tab that has read nothing yet, and the press that reads it (#1660). */
function Waiting({ vault, onAsk }: { vault: string; onAsk?: () => void }) {
  return (
    <EmptyState
      mark={KeyRound}
      headline={`${vault} was open when purlis last quit`}
      body={`Reading it uses its token, which macOS may ask you about, so purlis reads it only when you press Read ${vault}.`}
      action={
        <Button variant="primary" onPress={onAsk}>
          {`Read ${vault}`}
        </Button>
      }
      testid="vault-waits"
    />
  );
}

/** How long a note under the header stays: a copy's lasts as long as the value stays on the
 * clipboard (`vaults.rs`, `CLEAR_AFTER`), and a token move's as long. A refusal stays until the
 * next press. */
const NOTE_FOR_MS = 60_000;

/** The one value the tab is showing, and whose it is. */
type Shown = { key: string; value: string };

/** A command's answer, with a promise that failed outright read as a refusal. */
async function settled<T>(
  asked: Promise<{ status: "ok"; data: T } | { status: "error"; error: string }>,
): Promise<{ status: "ok"; data: T } | { status: "error"; error: string }> {
  return asked.catch((err: unknown) => ({ status: "error", error: String(err) }));
}

/** Which dialog the tab is asking in, and about which secret. */
type Asking =
  | { doing: "add" }
  | { doing: "edit"; secret: string }
  | { doing: "rename"; secret: string }
  | { doing: "no-seed"; secret: string }
  | { doing: "delete"; secret: string };

/**
 * When a secret was written, as the keys index records it (`2026-09-24T11:32:17Z`), to the
 * minute and in UTC — which is what it says, so two machines' tabs agree. Anything else is
 * drawn as it came.
 */
function shownAt(updated: string): string {
  const at = /^(\d{4}-\d\d-\d\d)T(\d\d:\d\d)(:\d\d(\.\d+)?)?Z$/.exec(updated);
  return at ? `${at[1]} ${at[2]} UTC` : updated;
}

/**
 * One secret's row: its name (and its value while it is revealed), its size band and when it was
 * written, the eye, and the row's menu under its ⋯.
 *
 * **The rows are one Tab stop** (charter-app#189): the table is a grid, so the arrows go along
 * the rows and → reaches a row's eye and its ⋯. The menus' rules (`docs/ui-primitives.md`,
 * "Menus"): a short verb that does not say the secret's name again, an ellipsis on a row that
 * asks first, and the row that cannot be undone last, under a line, in the danger colour.
 */
function SecretRow({
  secret,
  value,
  onAsk,
  onReveal,
  onCopy,
  onUnmarkNoSeed,
  offerTo,
  onOffer,
}: {
  secret: VaultSecret;
  /** The value, while it is revealed. */
  value: string | undefined;
  onAsk: (asking: Asking) => void;
  onReveal: () => void;
  onCopy: () => void;
  onUnmarkNoSeed: () => void;
  /** The personas that may come to declare this key (#5240). */
  offerTo: NeedPersona[];
  onOffer: (persona: NeedPersona) => void;
}) {
  const key = secret.key;
  const ask = (doing: Asking["doing"]) => () => onAsk({ doing, secret: key } as Asking);
  return (
    <TableRow
      id={key}
      textValue={key}
      data-secret={key}
      menuLabel={`More for ${key}`}
      menu={() => (
        <Menu aria-label={key} className="more-menu">
          <MenuItem id="edit" textValue={SAID.editValue} onAction={ask("edit")}>
            <MenuWords said={SAID.editValue} />
          </MenuItem>
          <MenuItem id="rename" textValue={SAID.rename} onAction={ask("rename")}>
            <MenuWords said={SAID.rename} />
          </MenuItem>
          <MenuItem id="copy" textValue={SAID.copy} onAction={onCopy}>
            <MenuWords said={SAID.copy} />
          </MenuItem>
          {secret.link !== null ? null : secret.no_seed ? (
            <MenuItem id="unmark-no-seed" textValue={SAID.unmarkNoSeed} onAction={onUnmarkNoSeed}>
              <MenuWords said={SAID.unmarkNoSeed} />
            </MenuItem>
          ) : (
            <MenuItem id="mark-no-seed" textValue={SAID.markNoSeed} onAction={ask("no-seed")}>
              <MenuWords said={SAID.markNoSeed} />
            </MenuItem>
          )}
          {offerTo.length > 0 && <OfferAsNeed personas={offerTo} onOffer={onOffer} />}
          <MenuSeparator />
          <MenuItem
            id="delete"
            variant="danger"
            className="ends-it"
            textValue={SAID.deleteAsks}
            onAction={ask("delete")}
          >
            <MenuWords said={SAID.deleteAsks} />
          </MenuItem>
        </Menu>
      )}
    >
      <TableCell>
        <span className="vault-secret-name">{key}</span>
        {secret.link !== null && <span className="vault-secret-link">{linkedTo(secret.link)}</span>}
        {secret.no_seed && (
          <span className="vault-secret-link">Marked as no 2FA seed. Fills as a plain value.</span>
        )}
        {value !== undefined && <code className="vault-value">{value}</code>}
      </TableCell>
      <TableCell>{secret.size ?? "—"}</TableCell>
      <TableCell>
        {secret.updated === null ? (
          "—"
        ) : (
          <time dateTime={secret.updated}>{shownAt(secret.updated)}</time>
        )}
      </TableCell>
      <TableCell>
        <ToggleButton
          size="sm"
          variant="ghost"
          aria-label={`Reveal ${key}`}
          isSelected={value !== undefined}
          onPress={onReveal}
          className="vault-reveal"
        >
          {value === undefined ? (
            <Eye className="node-icon" aria-hidden="true" />
          ) : (
            <EyeOff className="node-icon" aria-hidden="true" />
          )}
        </ToggleButton>
      </TableCell>
    </TableRow>
  );
}

/**
 * **Offer as a Secret need ▸** (#5240): one row, as the menus' rule 3 has rows of one kind, that
 * opens a row per persona that may come to declare this key, named by the persona alone. What
 * each does is said once, as this row's tooltip and description.
 */
function OfferAsNeed({
  personas,
  onOffer,
}: {
  personas: NeedPersona[];
  onOffer: (persona: NeedPersona) => void;
}) {
  const noted = useId();
  const { rested, rest, wake, hold } = useRested(true);
  return (
    <Submenu
      aria-label={SUBMENU.offerNeed.said}
      className="more-menu"
      row={
        <MenuItem
          id="offer-need"
          textValue={SUBMENU.offerNeed.said}
          aria-label={SUBMENU.offerNeed.said}
          aria-describedby={noted}
          onFocus={rest.onFocus}
          onBlur={rest.onBlur}
        >
          <MenuWords said={SUBMENU.offerNeed.said} />
          <span id={noted} hidden>
            {SUBMENU.offerNeed.tip}
          </span>
          {rested && (
            <MenuTip side="left" onClose={wake} hold={hold}>
              {SUBMENU.offerNeed.tip}
            </MenuTip>
          )}
        </MenuItem>
      }
    >
      {personas.map((persona) => (
        <MenuItem
          key={persona.persona}
          id={`offer-need:${persona.persona}`}
          textValue={persona.persona}
          onAction={() => onOffer(persona)}
        >
          <MenuWords said={persona.persona} />
        </MenuItem>
      ))}
    </Submenu>
  );
}

/**
 * Asking for a value: a new secret's name and value, or a held secret's new value.
 *
 * **The value box is uncontrolled** — see `VaultTab`. What the component keeps is whether the
 * box has anything in it, so the button knows; the value itself is read at the press, the box
 * is emptied, and the value is handed to the core.
 */
function ValueDialog({
  title,
  secret,
  doing,
  onWrite,
  onCancel,
}: {
  title: string;
  /** The secret whose value this replaces; a new secret's name is asked for when absent. */
  secret?: string;
  /** What the button says. */
  doing: string;
  /** Writes it: nothing when written, the core's sentence when refused. */
  onWrite: (key: string, value: string) => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [name, setName] = useState("");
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
    const refused = await onWrite(key, value);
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
      cancel={{ isDisabled: busy, onPress: onCancel }}
      main={{
        children: doing,
        isDisabled: !ready,
        "aria-disabled": writing || undefined,
        "aria-busy": writing,
        onPress: () => void submit(),
      }}
    >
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

/** **The line a row's *Offer as a Secret need* adds** (#5240): read and edited here, the same line
 *  a Secret ask's Remember shows, and written on the person's press with nothing left to apply. */
function RememberDialog({
  secret,
  persona,
  vault,
  onAdd,
  onCancel,
}: {
  secret: string;
  persona: NeedPersona;
  vault: string;
  onAdd: (purpose: string) => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [purpose, setPurpose] = useState("");
  const [trouble, setTrouble] = useState<string>();
  const [writing, setWriting] = useState(false);
  // What the act lacks; while it works it is unavailable, never disabled (#9953).
  const ready = purpose.trim() !== "";

  const submit = async () => {
    if (!ready || writing) return;
    setWriting(true);
    const refused = await onAdd(purpose);
    if (refused === undefined) return;
    setTrouble(refused);
    setWriting(false);
  };

  return (
    <Dialog
      onClose={() => {
        // Not while the core is writing: the answer would land on a dialog nobody is looking at.
        if (!writing) onCancel();
      }}
      title={`Remember ${secret} for ${persona.persona}`}
      cancel={{ isDisabled: writing, onPress: onCancel }}
      main={{
        children: writing ? "Adding…" : "Add the line",
        reserve: ["Add the line", "Adding…"],
        isDisabled: !ready,
        "aria-disabled": writing || undefined,
        "aria-busy": writing,
        onPress: () => void submit(),
      }}
    >
      <SecretNeedLine
        secretKey={secret}
        file={persona.file}
        need
        vault={persona.names_no_vault ? vault : null}
        purpose={purpose}
        onPurpose={setPurpose}
      />
      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </Dialog>
  );
}

/** Asking for a secret's new name. A name is not a value, so this box is an ordinary one. */
function RenameDialog({
  secret,
  onRename,
  onCancel,
}: {
  secret: string;
  onRename: (to: string) => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [name, setName] = useState(secret);
  const [trouble, setTrouble] = useState<string>();
  const [writing, setWriting] = useState(false);
  const busy = writing;
  const to = name.trim();
  // What the act lacks; while it works it is unavailable, never disabled (#9953).
  const ready = to !== "" && to !== secret;

  const submit = async () => {
    if (!ready || writing) return;
    setWriting(true);
    const refused = await onRename(to);
    if (refused === undefined) return;
    setTrouble(refused);
    setWriting(false);
  };

  return (
    <Dialog
      onClose={() => {
        // Not while the core is writing: the answer would land on a dialog nobody is looking at.
        if (!busy) onCancel();
      }}
      title={`Rename ${secret}`}
      // The box, with its name chosen, so what is typed replaces it.
      initialFocus={(dialog) => {
        const box = dialog.querySelector("input");
        box?.select();
        return box;
      }}
      cancel={{ isDisabled: busy, onPress: onCancel }}
      main={{
        // Said while the core writes it (D-630-3, #1719).
        children: writing ? "Renaming…" : "Rename",
        reserve: ["Rename", "Renaming…"],
        isDisabled: !ready,
        "aria-disabled": writing || undefined,
        "aria-busy": writing,
        onPress: () => void submit(),
      }}
    >
      <SettingRow
        label="New name"
        control={(ids) => <Field ids={ids} kind="text" value={name} onChange={setName} />}
      />
      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </Dialog>
  );
}

/** Where a linked entry reads its value from, as its row says it under its name. */
function linkedTo(link: VaultLink): string {
  return `Linked to ${link.key} in ${link.vault}`;
}

/**
 * What deleting a secret does, said before it is done (#5069): a link goes and leaves the entry
 * it reads; an entry other keys link to takes those links with it, and the count is said.
 */
function deleteSaid(held: VaultSecret | undefined): string {
  if (held?.link) {
    return `Only the link goes. ${held.link.key} in ${held.link.vault} keeps its value.`;
  }
  const gone = "Its value is gone from the vault for good. There is no undo.";
  const readers = held?.linked_by ?? 0;
  if (readers === 0) return gone;
  const links = readers === 1 ? "1 linked entry reads it" : `${readers} linked entries read it`;
  const they = readers === 1 ? "That link breaks" : "Those links break";
  return `${gone} ${links}. ${they} until it is linked again.`;
}

/**
 * **The person's word that a key's value is no 2FA seed** (#5237): what it is for and what it
 * lets through, asked before it is said. Marking widens what a chat can fill, so it is a grant:
 * it starts on Cancel, as every grant does. The core reads and seals the value, and no value
 * comes here.
 */
function NoSeedDialog({
  secret,
  onMark,
  onCancel,
}: {
  secret: string;
  onMark: () => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [trouble, setTrouble] = useState<string>();
  const [marking, setMarking] = useState(false);
  return (
    <AlertDialog
      onClose={() => {
        // Not while the core is writing: the answer would land on a dialog nobody is looking at.
        if (!marking) onCancel();
      }}
      title={`Mark ${secret} as no 2FA seed?`}
      description={
        <>
          <p className="came-back ui-text-secondary">
            A 2FA seed is the secret an authenticator app makes its codes from. Anyone who gets it
            can make those codes, so purlis won't put a value that looks like one into a page. Some
            other values look the same, such as a 16-letter app password.
          </p>
          <p className="came-back ui-text-secondary">
            Mark this key only if you know its value isn't a seed. A chat can then fill it as a
            plain value, still only on a site you allow. If the value changes, the mark goes.
          </p>
        </>
      }
      cancel={{ isDisabled: marking }}
      main={{
        children: marking ? "Marking…" : "Mark as no 2FA seed",
        reserve: ["Mark as no 2FA seed", "Marking…"],
        variant: "grants",
        // Unavailable while it works, never disabled: the keyboard stays on it, for a refusal.
        "aria-disabled": marking || undefined,
        "aria-busy": marking,
        onPress: () => {
          if (marking) return;
          setMarking(true);
          void onMark().then((refused) => {
            if (refused === undefined) return;
            setTrouble(refused);
            setMarking(false);
          });
        },
      }}
    >
      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </AlertDialog>
  );
}

/**
 * Asking before a secret is deleted. **Cancel has the focus**, as it has in every dialog here
 * that ends something: an Enter pressed out of habit keeps the secret.
 */
function DeleteDialog({
  vault,
  secret,
  held,
  onDelete,
  onCancel,
}: {
  vault: string;
  secret: string;
  /** The row being deleted, for whether it is a link and how many links read it (#5069). */
  held?: VaultSecret;
  onDelete: () => Promise<string | undefined>;
  onCancel: () => void;
}) {
  const [trouble, setTrouble] = useState<string>();
  const [deleting, setDeleting] = useState(false);
  const busy = deleting;
  return (
    <AlertDialog
      onClose={() => {
        // Not while the core is writing: the answer would land on a dialog nobody is looking at.
        if (!busy) onCancel();
      }}
      title={`Delete ${secret} from ${vault}?`}
      description={<p className="came-back ui-text-secondary">{deleteSaid(held)}</p>}
      cancel={{ isDisabled: busy }}
      main={{
        children: deleting ? "Deleting…" : "Delete",
        reserve: ["Delete", "Deleting…"],
        variant: "danger",
        // Unavailable while it works, never disabled: the keyboard stays on it, for a refusal.
        "aria-disabled": deleting || undefined,
        "aria-busy": deleting,
        onPress: () => {
          if (deleting) return;
          setDeleting(true);
          void onDelete().then((refused) => {
            if (refused === undefined) return;
            setTrouble(refused);
            setDeleting(false);
          });
        },
      }}
    >
      {trouble && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </AlertDialog>
  );
}
