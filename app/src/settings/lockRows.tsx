// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import {
  commands,
  type LockForge,
  type LockRow,
  type LockShownState,
  type PlaneId,
} from "../bindings";
import { Badge, type BadgeVariant } from "../ui/badge/Badge";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { EmptyState } from "../ui/empty-state/EmptyState";
import type { RowIds } from "./components";
import type { LiveSetting } from "./groups";

/**
 * **The lock row per repo** (G12a, #7208): for each repo a chat of this project works in, how its
 * forge protects it from a chat acting with the person's sign-in, on GitHub and on GitLab. The
 * core reads it (`lock_shown`, from the lock cache, and from the forge when that is stale); the
 * window only draws it. A repo no chat works in has no row. Nothing here is pressed yet: the
 * accept press is G12b's.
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
      const read = useLockShown(plane);
      return { control: (ids) => <LockRows ids={ids} read={read} /> };
    },
  };
}

export type LockRead =
  | { status: "reading" }
  | { status: "ok"; rows: readonly LockRow[] }
  | { status: "error"; error: string };

/** The rows, read from the core when the row is drawn. */
function useLockShown(plane: PlaneId): LockRead {
  const [read, setRead] = useState<LockRead>({ status: "reading" });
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
  return read;
}

/** **The rows as read**: one fold per repo, open where it needs the person's eye. */
export function LockRows({ ids, read }: { ids: RowIds; read: LockRead }) {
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
        read.rows.map((row) => <LockRepo key={`${row.forge}:${row.host}/${row.repo}`} row={row} />)
      )}
    </div>
  );
}

function LockRepo({ row }: { row: LockRow }) {
  const open = row.gaps.filter((gap) => !gap.accepted);
  const accepted = row.gaps.filter((gap) => gap.accepted);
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
      {open.length > 0 && (
        <ul aria-label="Open gaps">
          {open.map((gap) => (
            <li key={gap.says}>{gap.says}</li>
          ))}
        </ul>
      )}
      {accepted.length > 0 && (
        <ul aria-label="Accepted gaps">
          {accepted.map((gap) => (
            <li key={gap.says}>{gap.says}</li>
          ))}
        </ul>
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
