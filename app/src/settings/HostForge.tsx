// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { HostForgeGiven, HostForgeLeftOut, HostForgeRow } from "../bindings";
import { Notice } from "../Notice";
import { giveHostForgeToken, readHostForge, revokeHostForgeToken, useKept } from "../pools";
import { useRefusalFocus } from "../refusalFocus";
import { Button } from "../ui/button/Button";
import { AlertDialog, Dialog } from "../ui/dialog/Dialog";
import { TextField } from "../ui/field/Field";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowDescription, RowLabel, RowTrail } from "../ui/list/Row";
import { SettingRow } from "./components";
import { PoolGroup } from "./PoolCard";

/** What a machine holds for the project, as it was last asked. */
type Held = "asking" | { trouble: string } | HostForgeRow[];

/** `acme/app, acme/web and acme/docs`. */
function listed(names: readonly string[]): string {
  if (names.length < 2) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1] ?? ""}`;
}

/** What a forge's line says: where the project's pushes to it go out from. */
export function standingSaid(row: HostForgeRow): string {
  if (row.held === null)
    return "No token here. Pushes and pull requests go through this computer, while it is linked.";
  return `Chats reach ${listed(row.held)} from the machine itself.`;
}

/** The project's repos the token there does not serve. */
export function notServedSaid(row: HostForgeRow): string | undefined {
  const { held } = row;
  if (held === null) return undefined;
  const missing = row.repos.filter((repo) => !held.includes(repo));
  if (missing.length === 0) return undefined;
  const them = missing.length === 1 ? "it" : "them";
  return `Not ${listed(missing)}: the token does not cover ${them}, so chats there cannot reach ${them}.`;
}

/**
 * **The forge tokens a machine without Docker holds for the open project** (#10267), under its
 * pool's Settings: each forge the project's repos are on, with whether the machine reaches it by
 * itself, Give a token… or Replace token…, and Revoke…, asked first.
 *
 * The machine is asked each time this opens: nothing of it is kept on this computer. A token
 * handed over is never on the page ({@link GiveToken}).
 */
export function HostForge({ pool, plane }: { pool: string; plane: string | undefined }) {
  const [held, setHeld] = useState<Held>("asking");
  const [giving, setGiving] = useState<HostForgeRow | undefined>();
  const [revoking, setRevoking] = useState<HostForgeRow | undefined>();
  const [leftOut, setLeftOut] = useKept<HostForgeLeftOut[]>(
    pool,
    `forge.leftOut.${plane ?? ""}`,
    [],
  );
  // Why a revoke failed, and where to delete the token instead: kept while the person looks at
  // another tab, since the machine may still hold it.
  const [notRevoked, setNotRevoked] = useKept<{ why: string; row: HostForgeRow } | undefined>(
    pool,
    `forge.notRevoked.${plane ?? ""}`,
    undefined,
  );
  const [busy, setBusy] = useState<string | undefined>();
  // Only the last ask's answer is drawn.
  const turn = useRef(0);

  // The state is set in the read's callback, which `react-hooks/set-state-in-effect` asks of an
  // effect (`Extensions.tsx` says the same). The first ask is drawn as asking already: the group is
  // keyed by its project.
  const ask = useCallback(() => {
    if (plane === undefined) return;
    turn.current += 1;
    const mine = turn.current;
    void readHostForge(pool, plane).then((said) => {
      if (mine === turn.current) setHeld(said);
    });
  }, [pool, plane]);
  useEffect(() => ask(), [ask]);
  const askAgain = () => {
    setHeld("asking");
    ask();
  };

  const revoke = async (row: HostForgeRow) => {
    if (plane === undefined) return;
    setRevoking(undefined);
    setNotRevoked(undefined);
    setLeftOut([]);
    setBusy(row.host);
    const said = await revokeHostForgeToken(pool, plane, row.host);
    setBusy(undefined);
    if (Array.isArray(said)) {
      turn.current += 1;
      setHeld(said);
    } else setNotRevoked({ why: said.trouble, row });
  };

  const given = (said: HostForgeGiven) => {
    turn.current += 1;
    setGiving(undefined);
    setNotRevoked(undefined);
    setHeld(said.rows);
    setLeftOut(said.left_out);
  };

  return (
    <PoolGroup title="Forge tokens">
      <p className="ui-setting-help ui-text-secondary">
        With a token of its own, this machine pushes and opens pull requests for the open project
        even while this computer is off. Merges and changes to CI files still ask you here.
      </p>
      {plane === undefined ? (
        <p className="ui-setting-help ui-text-secondary">
          Open a project to give this machine a token for its repos.
        </p>
      ) : held === "asking" ? (
        <p className="ui-setting-help ui-text-secondary">
          Asking the machine which tokens it holds…
        </p>
      ) : !Array.isArray(held) ? (
        <>
          <p className="ui-setting-help ui-text-secondary" role="alert">
            {held.trouble}
          </p>
          <Button size="sm" onPress={askAgain}>
            Check tokens again
          </Button>
        </>
      ) : held.length === 0 ? (
        <p className="ui-setting-help ui-text-secondary">
          No repo of this project is confirmed on a forge yet, so there is nothing to give a token
          for.
        </p>
      ) : (
        <List aria-label={`Forge tokens on pool ${pool}`} disallowTypeAhead>
          {held.map((row) => {
            const missing = notServedSaid(row);
            const giveSays = row.held === null ? "Give a token" : "Replace token";
            return (
              <ListRow
                key={`${row.kind} ${row.host}`}
                id={`${row.kind} ${row.host}`}
                textValue={row.host}
              >
                <RowLabel>{row.host}</RowLabel>
                <RowDescription>
                  {busy === row.host ? "Revoking the token…" : standingSaid(row)}
                </RowDescription>
                <RowTrail>
                  {row.repos.length > 0 && (
                    <Button
                      size="sm"
                      aria-label={`${giveSays}: ${row.host}`}
                      unavailable={busy !== undefined}
                      onPress={() => setGiving(row)}
                    >
                      {`${giveSays}…`}
                    </Button>
                  )}
                  {row.held !== null && (
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={`Revoke token: ${row.host}`}
                      pending={busy === row.host}
                      unavailable={busy !== undefined}
                      onPress={() => setRevoking(row)}
                    >
                      Revoke…
                    </Button>
                  )}
                </RowTrail>
                {missing !== undefined && <RowBelow>{missing}</RowBelow>}
              </ListRow>
            );
          })}
        </List>
      )}
      {leftOut.length > 0 && (
        <ul className="ui-setting-help ui-text-secondary" aria-label="Repos the token leaves out">
          {leftOut.map((one) => (
            <li key={one.path}>
              {one.path}: <bdi>{one.why}</bdi>
            </li>
          ))}
        </ul>
      )}
      {notRevoked !== undefined && (
        <Notice
          cause={`host-forge-not-revoked:${pool}:${notRevoked.row.host}`}
          tone="trouble"
          fixes={[
            {
              label: `Open your tokens on ${notRevoked.row.host}`,
              onPress: () => void openUrl(notRevoked.row.tokens_at),
            },
          ]}
          onDismiss={() => setNotRevoked(undefined)}
        >
          The machine may still hold its token for {notRevoked.row.host}:{" "}
          <bdi>{notRevoked.why}</bdi> Delete the token on {notRevoked.row.host} to stop it now.
        </Notice>
      )}
      {giving !== undefined && plane !== undefined && (
        <GiveToken
          pool={pool}
          plane={plane}
          row={giving}
          onGiven={given}
          onCancel={() => setGiving(undefined)}
        />
      )}
      {revoking !== undefined && (
        <AlertDialog
          onClose={() => setRevoking(undefined)}
          title={`Revoke the token for ${revoking.host}?`}
          description={
            <p className="came-back ui-text-secondary">
              {pool} forgets it, and pushes from chats running there stop at once. The token itself
              stays valid until you delete it on {revoking.host}.
            </p>
          }
          main={{
            children: "Revoke token",
            variant: "danger",
            onPress: () => void revoke(revoking),
          }}
        />
      )}
    </PoolGroup>
  );
}

/** What to make on the forge: a token good for the project's repos and nothing else. */
function HowToMake({ row }: { row: HostForgeRow }) {
  return row.kind === "github" ? (
    <p>
      Make a fine-grained token on {row.host} for only {listed(row.repos)}, with{" "}
      <code>Contents</code> and <code>Pull requests</code> set to read and write.
    </p>
  ) : (
    <p>
      Make a project access token in {row.repos[0]}&apos;s settings on {row.host}, with the scopes{" "}
      <code>api</code> and <code>write_repository</code>. It serves that repo alone.
    </p>
  );
}

/**
 * **Give a machine a token** (#10267). As a pasted sign-in's (`ForgeTokenSignIn`), the box is
 * uncontrolled, read from the element at the press and emptied there: nothing in React state, no
 * attribute and no answer carries the token. Every refusal is the core's sentence.
 */
function GiveToken({
  pool,
  plane,
  row,
  onGiven,
  onCancel,
}: {
  pool: string;
  plane: string;
  row: HostForgeRow;
  onGiven: (said: HostForgeGiven) => void;
  onCancel: () => void;
}) {
  const [checking, setChecking] = useState(false);
  const [trouble, setTrouble] = useState<string | undefined>();
  const keyboard = useRefusalFocus(checking);
  const box = useRef<HTMLInputElement>(null);

  const give = async () => {
    if (checking) return;
    const token = box.current?.value ?? "";
    if (box.current) box.current.value = "";
    setTrouble(undefined);
    setChecking(true);
    const said = await giveHostForgeToken(pool, plane, row, token);
    setChecking(false);
    if ("rows" in said) onGiven(said);
    else {
      setTrouble(said.trouble);
      keyboard.give(box.current);
    }
  };

  return (
    <Dialog
      onClose={() => {
        // Not while it is on its way: the answer would land where nobody is looking.
        if (!checking) onCancel();
      }}
      title={`Give ${pool} a token for ${row.host}`}
      subtitle="for the open project's repos"
      cancel={{ unavailable: checking, onPress: onCancel }}
      main={{
        children: checking ? "Checking…" : "Give token",
        reserve: ["Give token", "Checking…"],
        "aria-disabled": checking || undefined,
        "aria-busy": checking,
        onPress: () => void give(),
      }}
    >
      <div className="ui-setting-help ui-text-secondary">
        <HowToMake row={row} />
        <Button onPress={() => void openUrl(row.create_at)} className="ui-setting-reset">
          Make a token on {row.host}
        </Button>
      </div>
      <SettingRow
        label="Token"
        help="purlis checks it with the forge, sends it to the machine and keeps no copy here. It never reaches a chat."
        control={(ids) => (
          <TextField
            inputRef={box}
            id={ids.id}
            className="ui-setting-box"
            type="password"
            placeholder="Paste the token"
            isDisabled={checking}
            aria-labelledby={ids.labelledBy}
            aria-describedby={ids.describedBy}
          />
        )}
      />
      {trouble !== undefined && (
        <p className="trouble" role="alert">
          {trouble}
        </p>
      )}
    </Dialog>
  );
}
