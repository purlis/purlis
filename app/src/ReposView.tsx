// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { memo, useEffect, useRef, useState, type ComponentType } from "react";
import { CircleCheck, FolderGit2, GitBranch, Pause } from "lucide-react";
import {
  REPOS_MODEL_CHANGED,
  commands,
  type FolderRow,
  type FolderState,
  type PlaneId,
  type ReposModel,
  type ReposModelChanged,
} from "./bindings";
import { counted } from "./dispatches";
import { listen, untilStopped } from "./here";
import {
  ASKING,
  answered,
  failed,
  heard,
  retried,
  type Following,
  type Step,
} from "./reposViewFollow";
import { askSettingsLink } from "./settings/links";
import { Button } from "./ui/button/Button";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { List, ListRow, ListRowSection } from "./ui/list/List";
import { RowLabel, RowLead } from "./ui/list/Row";

/**
 * **The Repos view, unmounted** (V3, #8135; design UI.2, UI.8, §7.2, §13 V3): one flat list of
 * the workspace's branch folders, each its status mark and its name, read from `repos_model` and
 * kept by `repos-model-changed` (`reposViewFollow.ts`).
 *
 * No region, icon or route names it until phase 4's X1 mounts it: it is reached only by its
 * stories and its tests. Repo lines, groups, folds, the trail, tooltips, filters and choosing are
 * phase 2's (U1, U2, U4).
 *
 * - **While the branches are read** (`Reading { done, of }`), the list says "Reading 40 of 133
 *   branches…" and is `aria-busy` (R-341, R-408). It says that, not an empty line, even with no
 *   rows: a workspace before its first listing answers `Reading { done: 0, of: 0 }` (D28.12).
 * - **Not read yet** rows are drawn last, under "N not read yet", with no mark (R-347, C94).
 * - **Empty**: no repos, "No repos in this workspace" and **Add a repo…**, which opens the
 *   workspace's Repos settings, the window's way to add one; repos and no branch folders, "No
 *   branch folders. Chats cut one as they start." (R-341, R-436).
 */
export function ReposView({ plane, workspace }: { plane: PlaneId; workspace: string }) {
  // Another project is another model, followed from its own first ask.
  return <ReposOf key={plane} plane={plane} workspace={workspace} />;
}

/** **The view of one project's model**: drawn again once per event that moves it (W1). */
function ReposOf({ plane, workspace }: { plane: PlaneId; workspace: string }) {
  const model = useReposModel(plane);
  const ws = model?.workspaces.find((one) => one.workspace === workspace);
  const reading = ws?.read.kind === "reading" ? ws.read : undefined;
  const busy = model === undefined || reading !== undefined;
  const folders = ws?.repos.flatMap((repo) => repo.folders) ?? [];

  // A workspace the model does not name has no repos the core reads.
  if (!busy && (ws === undefined || ws.repos.length === 0)) {
    return (
      <EmptyState
        variant="panel"
        mark={FolderGit2}
        headline="No repos in this workspace"
        body="Add a repo and its branch folders are listed here."
        action={
          <Button
            size="sm"
            onPress={() => askSettingsLink(plane, { group: "workspace.repos", workspace })}
          >
            Add a repo…
          </Button>
        }
      />
    );
  }
  if (!busy && folders.length === 0) {
    return (
      <EmptyState
        variant="panel"
        mark={GitBranch}
        headline="No branch folders. Chats cut one as they start."
        testid="repos-empty"
      />
    );
  }

  const read = folders.filter((row) => row.state.kind !== "not_read");
  const notRead = folders.filter((row) => row.state.kind === "not_read");
  return (
    <div data-testid="repos-view">
      {reading !== undefined && (
        <p className="ui-text-secondary" data-testid="repos-reading">
          {reading.of === 0
            ? // Before the first listing nothing is counted (D28.12), so the line counts nothing.
              "Reading branches…"
            : `Reading ${reading.done} of ${counted(reading.of, "branch", "branches")}…`}
        </p>
      )}
      <List aria-label="Branch folders" size="sm" busy={busy}>
        {read.map((row) => (
          <ReposRow key={row.id} row={row} />
        ))}
        {notRead.length > 0 && (
          <ListRowSection id="not-read" title={`${notRead.length} not read yet`}>
            {notRead.map((row) => (
              <ReposRow key={row.id} row={row} />
            ))}
          </ListRowSection>
        )}
      </List>
    </div>
  );
}

/** **A state's mark and the word it is named by** (UI.2, UI.3), for phase 1's three states;
 *  none for a folder not read yet. "Not finished" is true of every phase-1 Unfinished row until
 *  M1's `RowWords` names marks (D21.2). */
const MARKS: Partial<
  Record<
    FolderState["kind"],
    { Icon: ComponentType<{ role: "img"; "aria-label": string }>; said: string }
  >
> = {
  finished: { Icon: CircleCheck, said: "Finished" },
  unfinished: { Icon: Pause, said: "Not finished" },
};

/** **A row's name**: `RowWords.name` once M1 fills it; until then its title, else its branch,
 *  else its folder's own name. */
export function nameOf(row: FolderRow): string {
  return (
    row.words.name ||
    row.title ||
    row.branch ||
    (row.path
      ?.split(/[\\/]/)
      .filter((part) => part !== "")
      .at(-1) ??
      row.id)
  );
}

/** **One folder**: its mark, then its name. Drawn again only when its row moves. The row is
 *  named by its name and described by its mark's word, which a reader hears after it. */
const ReposRow = memo(function ReposRow({ row }: { row: FolderRow }) {
  const name = nameOf(row);
  const mark = MARKS[row.state.kind];
  return (
    <ListRow id={row.id} textValue={name}>
      {mark !== undefined && (
        <RowLead said={mark.said}>
          {/* The lead's own icon, which `list.css` sizes to the text. */}
          <mark.Icon role="img" aria-label={mark.said} />
        </RowLead>
      )}
      <RowLabel>{name}</RowLabel>
    </ListRow>
  );
});

/**
 * **The model of `plane`, followed** (for one `plane` only: `ReposView` keys it): asked once the view listens for its event, so no event
 * falls between the answer and the listener, then kept by each event in order
 * (`reposViewFollow.ts`). `undefined` until the first answer; an ask that fails leaves the view
 * as it was, and is asked again after a wait that doubles each time, or at the next event,
 * whichever comes first. As it goes, it tells the app the view is closed, once its ask settled.
 */
function useReposModel(plane: PlaneId): ReposModel | undefined {
  const [following, setFollowing] = useState<Following>(ASKING);
  const held = useRef<Following>(ASKING);
  useEffect(() => {
    let gone = false;
    /** The last ask sent, settled or not: the close waits for it. */
    let last: Promise<unknown> = Promise.resolve();
    let retry: ReturnType<typeof setTimeout> | undefined;
    let failures = 0;
    const step = ({ following: next, ask: again }: Step) => {
      held.current = next;
      setFollowing(next);
      if (again) ask();
    };
    const fails = () => {
      if (gone) return;
      held.current = failed(held.current);
      setFollowing(held.current);
      const wait = Math.min(FIRST_RETRY_MS * 2 ** failures, LAST_RETRY_MS);
      failures += 1;
      retry = setTimeout(() => {
        retry = undefined;
        if (!gone) step(retried(held.current));
      }, wait);
    };
    const ask = () => {
      clearTimeout(retry);
      retry = undefined;
      last = commands.reposModel(plane).then((answer) => {
        if (gone) return;
        if (answer.status !== "ok") return fails();
        failures = 0;
        step(answered(held.current, answer.data));
      }, fails);
    };
    const listening = listen<ReposModelChanged>(REPOS_MODEL_CHANGED, ({ payload }) => {
      if (gone || payload.plane !== plane) return;
      step(heard(held.current, payload));
    });
    const stop = untilStopped(listening);
    listening.then(
      () => !gone && ask(),
      () => !gone && ask(),
    );
    return () => {
      gone = true;
      clearTimeout(retry);
      stop();
      // The app sends this window the view's event no longer (`Viewers`, R-305). Sent once the
      // last ask has settled: `repos_model` answers off the window's thread and this on it, so
      // sent at once it could land first and leave the window holding the plane. A window gone
      // first has let go already, so a close that cannot be sent is no loss.
      void last.finally(() => commands.reposViewClosed(plane).catch(() => {}));
    };
  }, [plane]);
  return following.model;
}

/** **How long the view waits to ask again after a failed ask** (the project still opening, when
 *  no event will come), doubling each time up to {@link LAST_RETRY_MS}. */
export const FIRST_RETRY_MS = 1_000;

/** The longest wait between two asks that failed. */
export const LAST_RETRY_MS = 30_000;
