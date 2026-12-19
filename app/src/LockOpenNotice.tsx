// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Lock, LockOpen } from "lucide-react";
import {
  commands,
  type LockRow,
  type PlaneId,
  type RepoLockUnread,
  type RepoUnlocked,
} from "./bindings";
import { lockUnreadOf, unlockedOf, useChatsHere, useChatsSelect } from "./chatState";
import { Notice } from "./Notice";
import { inTheWindow } from "./personaHostsAllow";
import { pressedOnTheCore } from "./settings/lockRows";
import { type SettingsLink } from "./settings/links";
import { showSettings } from "./settings/show";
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
    kept: [],
  };
}

/**
 * **Whether the window keeps that a warning was seen**: on a linked device the command is the
 * window's alone, so the day is not used up there and the window still warns.
 */
const keepsSeen = (): boolean => inTheWindow(commands, "lockWarningShown");

/** How long a warning stays in sight, without a break, before it counts as seen. */
export const SEEN_AFTER_MS = 3_000;

/**
 * **Seen once it stayed in sight** (#9506): `onSeen` is called once its element has been in sight,
 * in a window that is drawn, for {@link SEEN_AFTER_MS} without a break, and again each time it
 * comes back for as long. Leaving sight starts the count over, so a pane passed by on the way to
 * another uses up nothing. A webview with no observer sees nothing this way, so the warning is not
 * used up there.
 */
function SeenInSight({ onSeen }: { onSeen: () => void }) {
  const at = useRef<HTMLSpanElement>(null);
  const seen = useRef(onSeen);
  useLayoutEffect(() => {
    seen.current = onSeen;
  }, [onSeen]);
  useEffect(() => {
    const element = at.current;
    if (element === null || typeof IntersectionObserver === "undefined") return undefined;
    let inSight = false;
    let counting: ReturnType<typeof setTimeout> | undefined;
    const look = () => {
      if (!inSight || document.visibilityState === "hidden") {
        clearTimeout(counting);
        counting = undefined;
      } else {
        counting ??= setTimeout(() => seen.current(), SEEN_AFTER_MS);
      }
    };
    const observer = new IntersectionObserver((entries) => {
      const last = entries.at(-1);
      if (last !== undefined) inSight = last.isIntersecting;
      look();
    });
    observer.observe(element);
    document.addEventListener("visibilitychange", look);
    return () => {
      clearTimeout(counting);
      observer.disconnect();
      document.removeEventListener("visibilitychange", look);
    };
  }, []);
  return <span ref={at} aria-hidden="true" />;
}

/**
 * **The lock warning, on the chat's pane** (G12b, #7208): the forge route was given to this chat's
 * run for a repo whose lock has a gap the person has not accepted, and the day's warning of it was
 * not yet seen. It says each open gap and goes on; it is never an ask. Its ways out: **Accept this
 * gap for this repo** (every gap it names, through the window's accept press, where the repo's id
 * was read, and never on a linked device), **Open repo locks** (Settings › Project, a press per
 * gap), and **Dismiss**. Once the repo reads locked, the core takes it down on every pane.
 *
 * **The day is used up only once the person saw it** (ruling of 2026-12-11, #9506): once it has
 * stayed in sight in a pane for {@link SEEN_AFTER_MS}, or is dismissed, the window tells the core (`lock_warning_shown`), and
 * the rest of the day's chats on the repo say it on their pane head alone. A pane never drawn
 * (its chat closed first, or a chat started it and no one looked) leaves it for the next chat.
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
  const mayAccept = inTheWindow(commands, "lockGapAccept");
  // Each warning is told seen once from this pane.
  const told = useRef<Set<string>>(new Set());
  const seen = useCallback(
    (one: RepoUnlocked) => {
      const cause = lockOpenCause(session, one);
      if (told.current.has(cause) || !keepsSeen()) return;
      told.current.add(cause);
      const named = { forge: one.forge, host: one.host, repo: one.repo };
      try {
        void commands.lockWarningShown(plane, named).catch(() => undefined);
      } catch {
        // Not kept: the next chat on the repo is warned again, never less.
      }
    },
    [plane, session],
  );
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
  /** Settings › Project › Repo locks, from this chat's own warning (#9997). */
  const openRepoLocks = () =>
    showSettings({ level: "project", plane, link: REPO_LOCKS, origin: { plane, chat: session } });
  return (
    <>
      {refused !== undefined && (
        <Notice
          cause={`forge-lock-accept-refused:${session}`}
          at="pane"
          tone="trouble"
          label="Repo lock"
          link={{ label: OPEN_REPO_LOCKS, onPress: () => openRepoLocks() }}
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
          onPress: () => openRepoLocks(),
        };
        const onDismiss = () => {
          seen(one);
          setDismissed(new Set(dismissed).add(cause));
        };
        const said = (
          <>
            {lockOpenSaid(one)}
            <SeenInSight onSeen={() => seen(one)} />
          </>
        );
        return one.can_accept && mayAccept ? (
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
            {said}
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
            {said}
          </Notice>
        );
      })}
    </>
  );
}

/** The pane head's word for a chat whose repo has a gap open: some of its lock may stand. */
export const LOCK_OPEN_MARK = "Not fully locked";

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
        <span aria-hidden="true">{LOCK_OPEN_MARK}</span>
      </span>
    </Tooltip>
  );
}

/** The pane head's word for a chat whose repo's lock was not read (#9507). */
export const LOCK_NOT_READ_MARK = "Lock not read";

/** What the pane head says of a chat whose repos' locks were not read, and why. */
export function lockUnreadMarkSaid(unread: readonly RepoLockUnread[]): string {
  return unread
    .map((one) => `purlis could not read the lock of ${one.repo}. ${one.why}`.trim())
    .join(" ");
}

/**
 * **The pane head says when a repo's lock was not read** (#9507): a person who is not an admin of
 * a repo reads 'cannot read' on it, and no warning fires, so the pane head says so for as long as
 * the chat is open, with why on its title and to a screen reader, and silence never reads as
 * locked. Nothing where every repo of its route was read.
 */
export function LockUnreadMark({ session }: { session: number }) {
  const unread = useChatsSelect(useChatsHere(), (states) => lockUnreadOf(states, session));
  if (unread.length === 0) return null;
  const said = lockUnreadMarkSaid(unread);
  return (
    <Tooltip tip={said}>
      <span className="pane-lock-open ui-text-meta" role="img" aria-label={said}>
        <Lock className="tab-mark" aria-hidden="true" />
        <span aria-hidden="true">{LOCK_NOT_READ_MARK}</span>
      </span>
    </Tooltip>
  );
}
