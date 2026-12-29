// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { BadgeCheck } from "lucide-react";
import {
  commands,
  type IdentitiesShown,
  type IdentityPending,
  type IdentityRemoved,
  type IdentityRow,
  type PlaneId,
} from "./bindings";
import { answer, whyOf } from "./commandAnswer";
import { Notice } from "./Notice";
import { type SettingsLink } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Button, ButtonRow } from "./ui/button/Button";
import { Fact, Facts } from "./ui/card/Facts";
import { AlertDialog } from "./ui/dialog/Dialog";

/**
 * **Agent identity** (#4485): the view tab with a row per App, where an identity set up before One
 * login (ADR 0128) is inspected and removed. Nothing new is set up here any more (#8244): chats use
 * the person's own sign-in, and the core refuses every setup. So there is no flow, no persona to
 * tick and no Set up button; an App made and never finished is offered for removal alone. What it
 * shows is read fresh as it opens and after each removal: the project file's lines and the vault's
 * key names. GitHub is asked nothing until a removal, which asks it for the App's page (#8313).
 */

/** A page of GitHub's, opened in the person's browser, or `onFail` told it didn't open. */
function openPage(page: string, onFail: (why: string) => void) {
  void openUrl(page).catch(() => onFail("The browser didn't open. Try again."));
}

/** Settings › You › Accounts, where one sign-in per forge host is made (ADR 0128). */
const ACCOUNTS: SettingsLink = { group: "you.accounts" };

/**
 * **A line of the project's, as purlis can tell it without GitHub** (#8244): the App's client id and
 * who uses it. Nothing is proved, so nothing says what the App acts as.
 */
function Row({
  row,
  removing,
  busy,
  onRemove,
}: {
  row: IdentityRow;
  /** Whether this one is being removed, and whether any is. */
  removing: boolean;
  busy: boolean;
  onRemove: () => void;
}) {
  return (
    <section className="agent-identity-row" aria-label={row.host}>
      <header className="agent-identity-row-head">
        <h2 className="agent-identity-title ui-text-title">{row.host}</h2>
      </header>
      <Facts aria-label={`The identity on ${row.host}`}>
        <Fact label="App client ID">{row.app}</Fact>
        <Fact label="Who uses it">{row.personas.join(", ")}</Fact>
      </Facts>
      {row.by_hand ? (
        <p className="agent-identity-term">
          This line was written by hand, so purlis doesn't check or remove it. To remove it, take it
          out of your project's settings.
        </p>
      ) : (
        <ButtonRow size="md">
          <Button variant="secondary" pending={removing} unavailable={busy} onPress={onRemove}>
            Remove
          </Button>
        </ButtonRow>
      )}
    </section>
  );
}

/** An App purlis made and never finished: its key is kept, and removing it is all that is left. */
function Unfinished({
  pending,
  removing,
  busy,
  onRemove,
}: {
  pending: IdentityPending;
  removing: boolean;
  busy: boolean;
  onRemove: () => void;
}) {
  return (
    <section className="agent-identity-row" aria-label={`App ${pending.app}`}>
      <header className="agent-identity-row-head">
        <h2 className="agent-identity-title ui-text-title">App {pending.app}</h2>
      </header>
      <p className="agent-identity-term">
        purlis made this App and kept its key, and its setup never finished. Nothing uses it.
      </p>
      <ButtonRow size="md">
        <Button variant="secondary" pending={removing} unavailable={busy} onPress={onRemove}>
          Remove
        </Button>
      </ButtonRow>
    </section>
  );
}

/** What removing did, and what remains on GitHub's side (Q13). */
function Removed({
  gone,
  onDismiss,
  onOpenFailed,
}: {
  gone: IdentityRemoved;
  onDismiss: () => void;
  onOpenFailed: (why: string) => void;
}) {
  const sentence =
    "The tool lines and the key are gone, and chats no longer act as this identity. The App itself stays on GitHub, with its installations, until you delete it there.";
  const page = gone.settings_page;
  return page ? (
    <Notice
      cause="agent-identity-removed"
      title="Removed from this project"
      onDismiss={onDismiss}
      fixes={[{ label: "Delete it on GitHub", onPress: () => openPage(page, onOpenFailed) }]}
    >
      {sentence}
    </Notice>
  ) : (
    <Notice cause="agent-identity-removed" title="Removed from this project" onDismiss={onDismiss}>
      {sentence}
    </Notice>
  );
}

/** Asks before an identity goes (Q13). */
export function RemoveIdentity({
  host,
  onClose,
  onRemove,
}: {
  host: string;
  onClose: () => void;
  onRemove: () => void;
}) {
  return (
    <AlertDialog
      onClose={onClose}
      title={`Remove the identity on ${host}?`}
      description={
        <p className="came-back ui-text-secondary">
          Its tool lines, its key and its live tokens go at once, and chats stop acting as it. The
          App itself stays on GitHub until you delete it there.
        </p>
      }
      main={{ children: "Remove", variant: "danger", onPress: onRemove }}
    />
  );
}

type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; shown: IdentitiesShown };

export function AgentIdentityTab({ plane }: { plane: PlaneId }) {
  const [read, setRead] = useState<Read>({ state: "reading" });
  const [removing, setRemoving] = useState<{ host: string; app: string } | null>(null);
  /** The App being removed. */
  const [atWork, setAtWork] = useState<string>();
  const [gone, setGone] = useState<IdentityRemoved | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const again = useCallback(() => {
    void answer(commands.agentIdentities(plane)).then(
      (shown) => setRead({ state: "read", shown }),
      (why: unknown) => setRead({ state: "trouble", trouble: whyOf(why) }),
    );
  }, [plane]);
  useEffect(again, [again]);

  const remove = (app: string) => {
    setRemoving(null);
    setTrouble(null);
    setAtWork(app);
    void answer(commands.agentIdentityRemove(plane, app))
      .then(setGone, (why: unknown) => setTrouble(whyOf(why)))
      .finally(() => {
        setAtWork(undefined);
        again();
      });
  };

  const shown = read.state === "read" ? read.shown : null;
  const nothing = shown !== null && shown.rows.length === 0 && shown.pending.length === 0;
  return (
    <div className="agent-identity" data-testid="agent-identity">
      <Notice
        cause="agent-identity-one-login"
        title="Your sign-in replaces this"
        fixes={[
          {
            label: "Open accounts",
            onPress: () => showSettingsLink(ACCOUNTS, plane),
          },
        ]}
      >
        A chat on this machine works as you, through the sign-in you make once for each forge host
        in Settings › You › Accounts. A chat on a pool uses that sign-in too, through its runner.
        purlis sets up no new identity here. You can still remove one set up before.
      </Notice>
      {gone && <Removed gone={gone} onDismiss={() => setGone(null)} onOpenFailed={setTrouble} />}
      {trouble && (
        <Notice
          cause="agent-identity-action"
          tone="trouble"
          title="That didn't finish"
          onDismiss={() => setTrouble(null)}
        >
          {trouble}
        </Notice>
      )}
      {read.state === "reading" && <p role="status">Reading what's set up…</p>}
      {read.state === "trouble" && (
        <Notice
          cause="agent-identity-not-read"
          tone="trouble"
          fixes={[{ label: "Read again", onPress: again }]}
        >
          {read.trouble}
        </Notice>
      )}
      {nothing && (
        <EmptyState
          mark={BadgeCheck}
          headline="Nothing is set up here"
          body="Your own sign-in, made in Settings › You › Accounts, replaces an agent identity."
          testid="agent-identity-nothing"
        />
      )}
      {shown?.rows.map((row, at) => (
        <Row
          key={`${row.app}-${at}`}
          row={row}
          removing={atWork === row.app}
          busy={atWork !== undefined}
          onRemove={() => setRemoving({ host: row.host, app: row.app })}
        />
      ))}
      {shown?.pending.map((pending) => (
        <Unfinished
          key={pending.app}
          pending={pending}
          removing={atWork === pending.app}
          busy={atWork !== undefined}
          onRemove={() => setRemoving({ host: "github.com", app: pending.app })}
        />
      ))}
      {removing && (
        <RemoveIdentity
          host={removing.host}
          onClose={() => setRemoving(null)}
          onRemove={() => remove(removing.app)}
        />
      )}
    </div>
  );
}
