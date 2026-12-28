// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useState } from "react";
import {
  commands,
  type LockForge,
  type LockGap,
  type LockRow,
  type LockShownState,
  type PlaneId,
} from "../bindings";
import { whyOf } from "../commandAnswer";
import { Notice } from "../Notice";
import { Badge, type BadgeVariant } from "../ui/badge/Badge";
import { Button } from "../ui/button/Button";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { EmptyState } from "../ui/empty-state/EmptyState";
import type { RowIds } from "./components";
import type { LiveSetting } from "./groups";

/**
 * **The lock row per repo** (G12a, #7208): for each repo a chat of this project works in, how its
 * forge protects it from a chat acting with the person's sign-in, on GitHub and on GitLab. The
 * core reads it (`lock_shown`, from the lock cache, and from the forge when that is stale); the
 * window only draws it. A repo no chat works in has no row.
 *
 * **The accept press** (G12b): each open gap has Accept this gap for this repo, and each gap the
 * person accepted has Withdraw. The core reads the lock again and refuses a gap that changed
 * since it was drawn; a repo whose id the forge did not give has neither (`can_accept`).
 *
 * **Every acceptance kept** (#9507): each repo lists every gap the person accepted for it, those
 * the lock no longer reads included (a ruleset changed, a deploy key went), and offers Withdraw
 * all, which takes every one away.
 */
export const LOCK_GROUP = "project.lock";

/** The row's setting: the repos and their locks. */
export const LOCK_ROWS_SETTING = "project.lock.repos";

/** Each state's badge, in a word or two. */
export const STATE_SAID: Record<LockShownState, string> = {
  locked: "Locked",
  locked_except: "Locked, gaps accepted",
  not_locked: "Not fully locked",
  cannot_read: "Cannot read",
  not_read: "Not read",
};

const STATE_VARIANT: Record<LockShownState, BadgeVariant> = {
  locked: "ok",
  locked_except: "neutral",
  not_locked: "waiting",
  cannot_read: "neutral",
  not_read: "neutral",
};

/**
 * What each state means, in a sentence; cannot read and not read say why instead. The forge is
 * said not to stop a chat only where the person's own sign-in can bypass it: a chat acts with
 * that sign-in.
 */
export const STATE_SAYS = {
  locked: "The forge stops a chat from changing the default branch or a tag here.",
  locked_except: "The forge stops a chat here, except through the gaps below, each accepted.",
  locked_except_bypass:
    "The forge does not stop your sign-in here; purlis's route and your press do.",
  not_locked: "Not fully locked. Each open gap below is a way past the forge's protection.",
  not_locked_bypass:
    "The forge does not stop a chat here: your sign-in can bypass it. Each open gap below is another way past it.",
} as const;

/** The sentence under `row`'s name. */
export function stateSays(row: LockRow): string {
  switch (row.state) {
    case "cannot_read":
    case "not_read":
      return row.why ?? "";
    case "locked":
      return STATE_SAYS.locked;
    case "locked_except":
      return row.person_can_bypass ? STATE_SAYS.locked_except_bypass : STATE_SAYS.locked_except;
    case "not_locked":
      return row.person_can_bypass ? STATE_SAYS.not_locked_bypass : STATE_SAYS.not_locked;
  }
}

/** What the group says when no repo is confirmed for a clone of the project. */
export const NO_REPO_YET = "No repo is confirmed for a clone of this project yet.";

export const FORGE_SAID: Record<LockForge, string> = { github: "GitHub", gitlab: "GitLab" };

/** The Repo locks row of Settings › Project, for the project `plane`. */
export function lockRowsSetting(plane: PlaneId): LiveSetting {
  return {
    id: LOCK_ROWS_SETTING,
    label: "Repos",
    help: "Each repo a chat of this project works in, and whether its forge stops a chat that acts with your sign-in. Read from the forge at most once an hour.",
    writes: "nothing",
    useControl: function useLockRows() {
      const { read, press, withdrawAll } = useLockShown(plane);
      return {
        control: (ids) => (
          <LockRows ids={ids} read={read} onPress={press} onWithdrawAll={withdrawAll} />
        ),
      };
    },
  };
}

export type LockRead =
  | { status: "reading" }
  | { status: "ok"; rows: readonly LockRow[] }
  | { status: "error"; error: string };

/** What the person pressed on a gap: accept it, or withdraw its acceptance. */
export type LockPress = "accept" | "withdraw";

/** A press on `gap` of `row`: the core's refusal, in its words, or nothing once it is done. */
export type OnLockPress = (
  row: LockRow,
  gap: LockGap,
  press: LockPress,
) => Promise<string | undefined>;

/** The words of the accept press, on each open gap. */
export const ACCEPT_GAP = "Accept this gap for this repo";

/** The words of the withdrawal, on each gap the person accepted. */
export const WITHDRAW_GAP = "Withdraw";

/** The words of the press that withdraws every acceptance kept for a repo (#9507). */
export const WITHDRAW_ALL = "Withdraw all";

/** The fold that lists every acceptance kept for a repo, by how many. */
export function keptSaid(count: number): string {
  return count === 1 ? "Your acceptance (1)" : `Your acceptances (${count})`;
}

/** What is said of a kept acceptance the lock no longer reads. */
export const NO_LONGER_READ = "The lock no longer reads this gap, so it holds nothing open.";

/** Withdraw all on `row`: the core's refusal, in its words, or nothing once it is done. */
export type OnWithdrawAll = (row: LockRow) => Promise<string | undefined>;

/** **The press on a gap, through the core**: the rows it answers, or its refusal. */
export async function pressedOnTheCore(
  plane: PlaneId,
  row: LockRow,
  gap: LockGap,
  press: LockPress,
): Promise<{ rows: LockRow[] } | { error: string }> {
  const named = { forge: row.forge, host: row.host, repo: row.repo, key: gap.key };
  try {
    const said =
      press === "accept"
        ? await commands.lockGapAccept(plane, named)
        : await commands.lockGapWithdraw(plane, named);
    return said.status === "ok" ? { rows: said.data } : { error: said.error };
  } catch (err: unknown) {
    return { error: String(err) };
  }
}

/** **Withdraw all, through the core**: the rows it answers, or its refusal. */
export async function withdrawnAllOnTheCore(
  plane: PlaneId,
  row: LockRow,
): Promise<{ rows: LockRow[] } | { error: string }> {
  const named = { forge: row.forge, host: row.host, repo: row.repo };
  try {
    const said = await commands.lockAcceptancesWithdrawAll(plane, named);
    return said.status === "ok" ? { rows: said.data } : { error: said.error };
  } catch (err: unknown) {
    return { error: String(err) };
  }
}

/** The rows, read from the core when the row is drawn, and the presses that read them anew. */
function useLockShown(plane: PlaneId): {
  read: LockRead;
  press: OnLockPress;
  withdrawAll: OnWithdrawAll;
} {
  const [read, setRead] = useState<LockRead>({ status: "reading" });
  const withdrawAll = useCallback<OnWithdrawAll>(
    async (row) => {
      const said = await withdrawnAllOnTheCore(plane, row);
      if ("error" in said) return said.error;
      setRead({ status: "ok", rows: said.rows });
      return undefined;
    },
    [plane],
  );
  const press = useCallback<OnLockPress>(
    async (row, gap, which) => {
      const said = await pressedOnTheCore(plane, row, gap, which);
      if ("error" in said) return said.error;
      setRead({ status: "ok", rows: said.rows });
      return undefined;
    },
    [plane],
  );
  useEffect(() => {
    let live = true;
    void commands.lockShown(plane).then(
      (said) => {
        if (!live) return;
        setRead(
          said.status === "ok"
            ? { status: "ok", rows: Array.isArray(said.data) ? said.data : [] }
            : { status: "error", error: said.error },
        );
      },
      (err: unknown) => {
        if (live) setRead({ status: "error", error: String(err) });
      },
    );
    return () => {
      live = false;
    };
  }, [plane]);
  return { read, press, withdrawAll };
}

/** **The rows as read**: one fold per repo, open where it needs the person's eye. `onPress`
 *  draws the accept press and the withdrawal, `onWithdrawAll` Withdraw all; without them the
 *  rows only say. */
export function LockRows({
  ids,
  read,
  onPress,
  onWithdrawAll,
}: {
  ids: RowIds;
  read: LockRead;
  onPress?: OnLockPress;
  onWithdrawAll?: OnWithdrawAll;
}) {
  return (
    <div id={ids.id} role="group" aria-labelledby={ids.labelledBy}>
      {read.status === "reading" ? (
        <EmptyState variant="panel" headline="Reading the repos' locks…" />
      ) : read.status === "error" ? (
        <EmptyState
          variant="panel"
          headline="purlis could not read the repos' locks."
          body={read.error}
        />
      ) : read.rows.length === 0 ? (
        <EmptyState
          variant="panel"
          headline={NO_REPO_YET}
          body="A repo is listed here once it is confirmed for a clone of this project."
        />
      ) : (
        read.rows.map((row) => (
          <LockRepo
            key={`${row.forge}:${row.host}/${row.repo}`}
            row={row}
            onPress={onPress}
            onWithdrawAll={onWithdrawAll}
          />
        ))
      )}
    </div>
  );
}

function LockRepo({
  row,
  onPress,
  onWithdrawAll,
}: {
  row: LockRow;
  onPress?: OnLockPress;
  onWithdrawAll?: OnWithdrawAll;
}) {
  const open = row.gaps.filter((gap) => !gap.accepted);
  const accepted = row.gaps.filter((gap) => gap.accepted);
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const [pressing, setPressing] = useState(false);
  const pressable = onPress !== undefined && row.can_accept;
  /** What a press was refused for, a call that failed included. */
  const answered = (sent: Promise<string | undefined>) => {
    setPressing(true);
    return sent
      .catch(whyOf)
      .then(setRefused)
      .finally(() => setPressing(false));
  };
  const press = (gap: LockGap, which: LockPress) => {
    if (onPress === undefined) return;
    return answered(onPress(row, gap, which));
  };
  const withdrawAll = () => {
    if (onWithdrawAll === undefined) return;
    return answered(onWithdrawAll(row));
  };
  const kept = row.kept;
  return (
    <Disclosure
      label={row.repo}
      level={4}
      size="sm"
      defaultExpanded={row.state !== "locked" && row.state !== "locked_except"}
      trail={<Badge variant={STATE_VARIANT[row.state]}>{STATE_SAID[row.state]}</Badge>}
      data-testid={`lock-${row.repo}`}
    >
      <p>{stateSays(row)}</p>
      {refused !== undefined && (
        <Notice
          cause={`lock-press-refused:${row.forge}:${row.host}/${row.repo}`}
          at="pane"
          tone="trouble"
          onDismiss={() => setRefused(undefined)}
        >
          {refused}
        </Notice>
      )}
      {open.length > 0 && (
        <ul aria-label="Open gaps">
          {open.map((gap) => (
            <li key={gap.key}>
              {gap.says}
              {pressable && (
                <>
                  {" "}
                  <Button
                    size="sm"
                    unavailable={pressing}
                    onPress={() => press(gap, "accept")}
                    data-gap={gap.key}
                  >
                    {ACCEPT_GAP}
                  </Button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {accepted.length > 0 && (
        <ul aria-label="Accepted gaps">
          {accepted.map((gap) => (
            <li key={gap.key}>
              {gap.says}
              {pressable && !gap.by_default && (
                <>
                  {" "}
                  <Button
                    size="sm"
                    variant="ghost"
                    unavailable={pressing}
                    onPress={() => press(gap, "withdraw")}
                    data-gap={gap.key}
                  >
                    {WITHDRAW_GAP}
                  </Button>
                </>
              )}
            </li>
          ))}
        </ul>
      )}
      {kept.length > 0 && (
        <Disclosure
          label={keptSaid(kept.length)}
          level={5}
          size="sm"
          defaultExpanded={kept.some((one) => !one.current)}
        >
          <ul aria-label="Your acceptances">
            {kept.map((one, at) => (
              <li key={`${at}:${one.says}`}>
                {one.says}{" "}
                <span className="ui-text-secondary">
                  Accepted {when(one.at)}.{!one.current && <> {NO_LONGER_READ}</>}
                </span>
              </li>
            ))}
          </ul>
          {onWithdrawAll !== undefined && (
            <Button size="sm" variant="ghost" unavailable={pressing} onPress={withdrawAll}>
              {WITHDRAW_ALL}
            </Button>
          )}
        </Disclosure>
      )}
      <p className="ui-setting-help ui-text-secondary">
        {row.who_acts !== null && <>Chats act here as you, {row.who_acts}, through purlis. </>}
        {FORGE_SAID[row.forge]} · {row.host}
        {row.read_at !== null && <> · read {when(row.read_at)}</>}.
      </p>
      {row.state !== "cannot_read" && row.residuals.length > 0 && (
        <Disclosure label="What the lock does not close" level={5} size="sm">
          <ul aria-label="What the lock does not close">
            {row.residuals.map((one) => (
              <li key={one}>{one}</li>
            ))}
          </ul>
        </Disclosure>
      )}
    </Disclosure>
  );
}

/** When the forge was read, in this machine's own words for a date and a time. */
function when(at: string): string {
  const date = new Date(at);
  return Number.isNaN(date.getTime())
    ? at
    : date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}
