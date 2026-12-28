// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import { commands, type GitlabRow, type GitlabShown, type PlaneId } from "./bindings";
import { answer, whyOf } from "./commandAnswer";
import { Notice } from "./Notice";
import { type SettingsLink } from "./settings/links";
import { showSettingsLink } from "./settings/show";
import { KeyRound } from "lucide-react";
import { Badge } from "./ui/badge/Badge";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Button, ButtonRow } from "./ui/button/Button";
import { AlertDialog } from "./ui/dialog/Dialog";

/** Settings › You › Accounts, where one sign-in per forge host is made (ADR 0128). */
const ACCOUNTS: SettingsLink = { group: "you.accounts" };

/**
 * **GitLab access** (#1349): where a GitLab token set up before One login (ADR 0128) for a chat's
 * `glab` is seen and removed. Nothing new is set up here any more (#8244): chats use the person's
 * own GitLab sign-in, and the setup is gone from the core (G8 of #7133), so the tab has no token
 * box. A row for each GitLab host the project's clones are on, read fresh as the tab opens and
 * after each removal.
 */

function Row({
  row,
  removing,
  busy,
  onRemove,
}: {
  row: GitlabRow;
  /** Whether this one is being removed, and whether any is. */
  removing: boolean;
  busy: boolean;
  onRemove: () => void;
}) {
  const setUp = row.personas.length > 0;
  return (
    <section className="agent-identity-row" aria-label={row.host}>
      <header className="agent-identity-row-head">
        <h2 className="agent-identity-title ui-text-title">{row.host}</h2>
        {setUp && <Badge variant="ok">Set up</Badge>}
      </header>
      <p className="agent-identity-say">
        {setUp
          ? `A token set up before is kept for ${row.personas.join(", ")}.`
          : "This host has no token set up."}
      </p>
      {row.by_hand.length > 0 && (
        <p className="agent-identity-term">
          {row.by_hand.join(", ")} declare their own glab tool here, which purlis leaves alone.
        </p>
      )}
      {setUp && (
        <ButtonRow>
          <Button variant="danger" pending={removing} unavailable={busy} onPress={onRemove}>
            Remove
          </Button>
        </ButtonRow>
      )}
    </section>
  );
}

type Read =
  | { state: "reading" }
  | { state: "trouble"; trouble: string }
  | { state: "read"; shown: GitlabShown };

export function RemoveGitlabAccess({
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
      title={`Remove GitLab access for ${host}?`}
      description={
        <p className="came-back ui-text-secondary">
          The token and the glab lines purlis wrote go at once, and chats stop using glab here.
          Revoke the token on GitLab too.
        </p>
      }
      main={{ children: "Remove", variant: "danger", onPress: onRemove }}
    />
  );
}

export function GitLabAccessTab({ plane }: { plane: PlaneId }) {
  const [read, setRead] = useState<Read>({ state: "reading" });
  const [removing, setRemoving] = useState<GitlabRow | null>(null);
  /** The host whose access is being removed. */
  const [atWork, setAtWork] = useState<string>();
  const [gone, setGone] = useState<string | null>(null);
  const [trouble, setTrouble] = useState<string | null>(null);
  const again = useCallback(() => {
    void answer(commands.gitlabAccessList(plane)).then(
      (shown) => setRead({ state: "read", shown }),
      (why: unknown) => setRead({ state: "trouble", trouble: whyOf(why) }),
    );
  }, [plane]);
  useEffect(again, [again]);

  const remove = (row: GitlabRow) => {
    setRemoving(null);
    setTrouble(null);
    setAtWork(row.host);
    void answer(commands.gitlabAccessRemove(plane, row.host))
      .then(
        () => setGone(row.host),
        (why: unknown) => setTrouble(whyOf(why)),
      )
      .finally(() => {
        setAtWork(undefined);
        again();
      });
  };

  const shown = read.state === "read" ? read.shown : null;
  return (
    <div className="agent-identity" data-testid="gitlab-access">
      <Notice
        cause="gitlab-access-one-login"
        title="Your sign-in replaces this"
        fixes={[
          {
            label: "Open accounts",
            onPress: () => showSettingsLink(ACCOUNTS, plane),
          },
        ]}
      >
        A chat on this machine works as you, through the GitLab sign-in you make once for each host
        in Settings › You › Accounts. A chat on a pool uses your sign-in too. purlis sets up no new
        token here. You can still remove one set up before.
      </Notice>
      {gone && (
        <Notice cause="gitlab-access-removed" title="Removed" onDismiss={() => setGone(null)}>
          The token and the glab lines for {gone} are gone. The token itself stays valid on GitLab
          until you revoke it there.
        </Notice>
      )}
      {trouble && (
        <Notice
          cause="gitlab-access-action"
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
          cause="gitlab-access-not-read"
          tone="trouble"
          fixes={[{ label: "Read again", onPress: again }]}
        >
          {read.trouble}
        </Notice>
      )}
      {shown && shown.rows.length === 0 && (
        <EmptyState
          mark={KeyRound}
          headline="No GitLab remote in this project"
          body="Clone a project from GitLab, or declare a self-hosted one with a forge block in the project's settings, then come back."
          testid="gitlab-access-no-remote"
        />
      )}
      {shown?.rows.map((row) => (
        <Row
          key={row.host}
          row={row}
          removing={atWork === row.host}
          busy={atWork !== undefined}
          onRemove={() => setRemoving(row)}
        />
      ))}
      {removing && (
        <RemoveGitlabAccess
          host={removing.host}
          onClose={() => setRemoving(null)}
          onRemove={() => remove(removing)}
        />
      )}
    </div>
  );
}
