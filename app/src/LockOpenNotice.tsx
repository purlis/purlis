// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import { LockOpen } from "lucide-react";
import type { LockRow, PlaneId, RepoUnlocked } from "./bindings";
import { unlockedOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice } from "./Notice";
import { pressedOnTheCore } from "./settings/lockRows";
import { askSettingsLink, type SettingsLink } from "./settings/links";
import { Tooltip } from "./ui/tooltip/Tooltip";

/** Settings › Project › Repo locks, where each gap has its own accept press. */
const REPO_LOCKS: SettingsLink = { group: "project.lock" };

/** The Notice's way to the repo's row. */
export const OPEN_REPO_LOCKS = "Open repo locks";

/** The accept press on the Notice: every open gap it names, each accepted for this repo. */
export function acceptSaid(unlocked: RepoUnlocked): string {
  return unlocked.open.length === 1
    ? "Accept this gap for this repo"
    : `Accept these ${unlocked.open.length} gaps for this repo`;
}

/** **What the warning says**: which repo, each open gap in the core's words, and that the chat
 *  goes on. */
export function lockOpenSaid(unlocked: RepoUnlocked): string {
  const gaps = unlocked.open.map((gap) => gap.says).join(" ");
  return `The forge does not fully lock ${unlocked.repo}, and this chat acts on it with your sign-in. ${gaps} The chat goes on. purlis says this once a day for each repo.`;
}

/** What names the warning's cause: the chat and the repo. */
export function lockOpenCause(session: number, unlocked: RepoUnlocked): string {
  return `forge-lock-open:${session}:${unlocked.forge}:${unlocked.host}/${unlocked.repo}`;
}

/** The row of `unlocked`, as the accept press names it to the core. */
function rowOf(unlocked: RepoUnlocked): LockRow {
  return {
    forge: unlocked.forge,
    host: unlocked.host,
    repo: unlocked.repo,
    who_acts: null,
    state: "not_locked",
    person_can_bypass: false,
    gaps: unlocked.open,
    residuals: [],
    why: null,
    read_at: null,
    can_accept: unlocked.can_accept,
  };
}

/**
 * **The lock warning, on the chat's pane** (G12b, #7208): the forge route was given to this chat's
 * run for a repo whose lock has a gap the person has not accepted, and this is the day's first
 * chat to be given it. It says each open gap and goes on; it is never an ask. Its ways out:
 * **Accept this gap for this repo** (every gap it names, through the window's accept press, where
 * the repo's id was read), **Open repo locks** (Settings › Project, a press per gap), and
 * **Dismiss**. Once the repo reads locked, the core takes it down on every pane.
 */
export function LockOpenNotice({ plane, session }: { plane: PlaneId; session: number }) {
  const unlocked = useChatsSelect(useChatsHere(), (states) => unlockedOf(states, session));
  return <LockOpenWarnings plane={plane} session={session} unlocked={unlocked} />;
}

/** {@link LockOpenNotice}, for the repos in hand: what its stories draw. */
export function LockOpenWarnings({
  plane,
  session,
  unlocked,
}: {
  plane: PlaneId;
  session: number;
  unlocked: readonly RepoUnlocked[];
}) {
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(new Set());
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const warned = unlocked.filter((one) => one.warn && one.open.length > 0);
  const accept = async (one: RepoUnlocked) => {
    const row = rowOf(one);
    for (const gap of one.open) {
      const said = await pressedOnTheCore(plane, row, gap, "accept");
      if ("error" in said) {
        setRefused(said.error);
        return;
      }
    }
    setRefused(undefined);
  };
  return (
    <>
      {refused !== undefined && (
        <Notice
          cause={`forge-lock-accept-refused:${session}`}
          at="pane"
          tone="trouble"
          label="Repo lock"
          link={{ label: OPEN_REPO_LOCKS, onPress: () => askSettingsLink(plane, REPO_LOCKS) }}
          onDismiss={() => setRefused(undefined)}
        >
          {refused}
        </Notice>
      )}
      {warned.map((one) => {
        const cause = lockOpenCause(session, one);
        if (dismissed.has(cause)) return null;
        const link = {
          label: OPEN_REPO_LOCKS,
          onPress: () => askSettingsLink(plane, REPO_LOCKS),
        };
        const onDismiss = () => setDismissed(new Set(dismissed).add(cause));
        return one.can_accept ? (
          <Notice
            key={cause}
            cause={cause}
            at="pane"
            label="Repo lock"
            tone="attention"
            fixes={[{ label: acceptSaid(one), onPress: () => void accept(one) }]}
            link={link}
            onDismiss={onDismiss}
          >
            {lockOpenSaid(one)}
          </Notice>
        ) : (
          <Notice
            key={cause}
            cause={cause}
            at="pane"
            label="Repo lock"
            tone="attention"
            link={link}
            onDismiss={onDismiss}
          >
            {lockOpenSaid(one)}
          </Notice>
        );
      })}
    </>
  );
}

/** What the pane head says of a chat whose repos are open. */
export function lockOpenMarkSaid(unlocked: readonly RepoUnlocked[]): string {
  const repos = unlocked.map((one) => one.repo).join(", ");
  return unlocked.length === 1
    ? `${repos} is not fully locked against this chat.`
    : `${repos} are not fully locked against this chat.`;
}

/**
 * **The pane head says when a chat's repo is unlocked** (G12b, #7208): a mark and a word for as
 * long as the chat is open, whichever chat was the day's warning; the repos on its title and to a
 * screen reader. Nothing where every repo of its route is locked.
 */
export function LockOpenMark({ session }: { session: number }) {
  const unlocked = useChatsSelect(useChatsHere(), (states) => unlockedOf(states, session));
  if (unlocked.length === 0) return null;
  const said = lockOpenMarkSaid(unlocked);
  return (
    <Tooltip tip={said}>
      <span className="pane-lock-open ui-text-meta" role="img" aria-label={said}>
        <LockOpen className="tab-mark" aria-hidden="true" />
        <span aria-hidden="true">Unlocked</span>
      </span>
    </Tooltip>
  );
}
