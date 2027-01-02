// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ListTodo, TriangleAlert } from "lucide-react";
import { commands, type PlaneId, type WorkGroup, type WorkModel, type WorkRow } from "./bindings";
import { WorkItemPane, type ItemSaid } from "./WorkItemPane";
import { Badge } from "./ui/badge/Badge";
import { Button } from "./ui/button/Button";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Meter } from "./ui/meter/Meter";
import { Pending } from "./ui/pending/Pending";
import { Segment, SegmentedControl } from "./ui/choice/Radio";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "./ui/table/Table";
import { useWhileShown } from "./whileShown";
import { Notice } from "./Notice";
import { forgetSaved, savedOf, touched, useWorkDrafts, workDraft, workDraftId } from "./workDrafts";
import { useWindowFocused } from "./windowFocused";
import { workOpened } from "./workStart";
import {
  cappedSaid,
  chatSaid,
  chatShows,
  chatStatesSaid,
  emptySaid,
  groupCappedSaid,
  groupCountSaid,
  groupNoneSaid,
  groupReposSaid,
  groupRows,
  rowsByKey,
  groupSaid,
  groupsOf,
  keySaid,
  milestoneSaid,
  progressSaid,
  rowsShown,
  startable,
  unreadSaid,
  updatedSaid,
  visibilitySaid,
  type WorkGroupBy,
  type WorkShown,
} from "./workRows";

/**
 * **How often the model is asked again while the view is shown**: the forge poller's pace for an
 * open Work view (`forge::poll`, W3b), so an item the fill took meanwhile is drawn within about a
 * minute. Each ask starts git three times per clone of the workspace (W5), so never faster.
 */
export const WORK_READ_AGAIN_MS = 60_000;

/** What the view has of its model: nothing yet, the model, or the core's refusal. */
export type WorkSaid = undefined | { read: WorkModel } | { trouble: string };

/**
 * **Open or closed, as the person last chose it for each workspace** (W6), for as long as the
 * window is: a tab switched away from and back keeps its choice. Not saved: a new window opens on
 * the open items.
 */
const SHOWN = new Map<string, WorkShown>();

const shownKey = (plane: PlaneId, workspace: string) => `${plane}\u0000${workspace}`;

/** Which items the Work view of `workspace` showed last in this window, the open ones at first. */
export function shownIn(plane: PlaneId, workspace: string): WorkShown {
  return SHOWN.get(shownKey(plane, workspace)) ?? "open";
}

/**
 * **What the person last grouped each workspace's items by** (W7), kept as the open/closed choice
 * is: for as long as the window is, so a tab switched away from and back keeps it.
 */
const GROUPED = new Map<string, WorkGroupBy>();

/** What the Work view of `workspace` grouped its items by last in this window: the list at first. */
export function groupedIn(plane: PlaneId, workspace: string): WorkGroupBy {
  return GROUPED.get(shownKey(plane, workspace)) ?? "none";
}

/** The item whose pane each workspace had open last, drawn again where its edit is held. */
const OPENED = new Map<string, string>();

function openedIn(plane: PlaneId, workspace: string): string | undefined {
  const item = OPENED.get(shownKey(plane, workspace));
  if (item === undefined) return undefined;
  return workDraft(workDraftId(plane, workspace, item)) && item;
}

/** Forgets every workspace's choices: for tests, which share the module. */
export function forgetWorkShown(): void {
  SHOWN.clear();
  GROUPED.clear();
  OPENED.clear();
}

/**
 * **A workspace's Work view** (W6, #737): the forge items of its repos, from the Work model
 * (`work_model`, W5), with the chats linked to each. A read view: a row opens the item's page on
 * its forge, and a linked chat open in this app is brought to the front. Nothing here writes.
 *
 * **Asked when it opens, again when the project changes on disk** (a work link is a file of the
 * plane), **when the window gains the focus, and once a minute while it is shown**: the item cache
 * fills on its own, and nothing announces it. While it is drawn, the window tells the forge
 * poller `work` (`mergeFocus.ts`), so the fill runs every minute.
 *
 * **Start a chat on this** (W15, #739), on an open issue's row, opens the new-chat picker for that
 * item: the chat starts on a branch named after the issue, linked to it (`start_chat_on_item`).
 * Each linked chat's card shows its live state, as the model says it: running, needs you, its
 * request open and its CI failing, each in its forge's words (`chatStatesSaid`): a pull request
 * and CI on GitHub, a merge request and its pipeline on GitLab (W17a, #740).
 *
 * **A row opens its item's detail pane** (W12, #738; `WorkItemPane`): the item read from its forge
 * (`work_item`), with its description, and the person's change to it saved there on their press
 * of Save (`save_work_item`), each control drawn only where the person has rights for it.
 */
export function WorkView({
  plane,
  workspace,
  changed,
  onShowChat,
  onStartChat,
}: {
  plane: PlaneId;
  workspace: string;
  /** Bumped when the project changes on disk: the view asks again. */
  changed: number;
  /** Bring the chat in `session` to the front. */
  onShowChat: (session: number) => void;
  /** Open the picker for a chat on the item `key`: none where this window cannot start one. */
  onStartChat?: (key: string) => void;
}) {
  const [said, setSaid] = useState<WorkSaid>();
  const [shown, setShown] = useState<WorkShown>(() => shownIn(plane, workspace));
  const [groupBy, setGroupBy] = useState<WorkGroupBy>(() => groupedIn(plane, workspace));
  const [again, setAgain] = useState(0);
  const [opened, setOpened] = useState(() => openedIn(plane, workspace));
  const drafts = useWorkDrafts();
  // The pane to draw with the focus in it: the one a notice's press asked for.
  const [focusOn, setFocusOn] = useState<string>();
  const open = (key: string | undefined, takeFocus = false) => {
    setFocusOn(takeFocus ? key : undefined);
    if (key !== undefined) OPENED.set(shownKey(plane, workspace), key);
    else OPENED.delete(shownKey(plane, workspace));
    setOpened(key);
  };
  // The pane's answer, with the ask it answers: one for another ask reads as not yet answered.
  const [item, setItem] = useState<{ asked: string; said: ItemSaid }>();
  const [itemAgain, setItemAgain] = useState(0);
  const focused = useWindowFocused();
  useWhileShown(WORK_READ_AGAIN_MS, () => setAgain((was) => was + 1));
  // The outcome bar's timer (W8): from this tab drawn, its project back in front or the window
  // focused again, to a chat started on an item. `focused` moves on the last two, so a window
  // left for hours with the view in front is not an hours-long sample (#9523).
  useEffect(() => workOpened(plane, workspace), [plane, workspace, focused]);
  // **One ask at a time**: returning to the window says so three ways at once (shown again, the
  // focus, the watcher's sweep), and each ask starts git three times per clone. A reason to ask
  // that comes while one is in flight is answered by it; the minute's ask catches anything later.
  const asking = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  useEffect(() => {
    if (asking.current) return;
    asking.current = true;
    void commands
      .workModel(plane, workspace)
      .then((answer) => {
        if (!mounted.current) return;
        setSaid(answer.status === "error" ? { trouble: answer.error } : { read: answer.data });
      })
      .catch((err: unknown) => {
        if (mounted.current) setSaid({ trouble: String(err) });
      })
      .finally(() => {
        asking.current = false;
      });
  }, [plane, workspace, changed, focused, again]);
  const rows = said !== undefined && "read" in said ? said.read.rows : [];
  // An item with an edit held keeps its pane while the list can't say it is there.
  const held = opened === undefined ? undefined : drafts.get(workDraftId(plane, workspace, opened));
  const row = rows.find((one) => one.key === opened) ?? held?.row;
  // Edits whose item has no row to press, each with a way back to it.
  const prefix = workDraftId(plane, workspace, "");
  const unlisted =
    said === undefined
      ? []
      : [...drafts].filter(
          ([id, edit]) =>
            id.startsWith(prefix) &&
            edit.row.key !== opened &&
            touched(edit) &&
            !rows.some((one) => one.key === edit.row.key),
        );
  // What the person may change of it, as a word: rights the fill read since change what the read
  // asks (the milestones are read only where the item can be moved between them).
  const rights = row === undefined ? "" : `${row.may.body}${row.may.labels}${row.may.milestone}`;
  // The opened item, read from its forge when it is opened, when the rights it is drawn by change
  // and when Try again asks: never on the minute's ask, which reads only what is kept.
  const asked = `${opened ?? ""}\u0000${rights}\u0000${itemAgain}`;
  useEffect(() => {
    if (opened === undefined) return;
    let current = true;
    // A save that answered before this ask is in what it reads.
    const id = workDraftId(plane, workspace, opened);
    const before = savedOf(id);
    const answered = (said: ItemSaid) => {
      if (!current) return;
      setItem({ asked, said });
      if (before !== undefined && said !== undefined && "read" in said) forgetSaved(id, before);
    };
    void commands
      .workItem(plane, workspace, opened)
      .then((answer) =>
        answered(answer.status === "error" ? { trouble: answer.error } : { read: answer.data }),
      )
      .catch((err: unknown) => answered({ trouble: String(err) }));
    return () => {
      current = false;
    };
  }, [plane, workspace, opened, asked]);
  return (
    <WorkList
      workspace={workspace}
      said={said}
      shown={shown}
      onShown={(to) => {
        SHOWN.set(shownKey(plane, workspace), to);
        setShown(to);
      }}
      groupBy={groupBy}
      onGroupBy={(to) => {
        GROUPED.set(shownKey(plane, workspace), to);
        setGroupBy(to);
      }}
      onOpen={(key) => open(key)}
      onShowChat={onShowChat}
      onStartChat={onStartChat}
      onAgain={() => setAgain((was) => was + 1)}
      notices={unlisted.map(([id, edit]) => (
        <Notice
          key={id}
          cause={`work-item-edit-unlisted:${edit.row.key}`}
          fixes={[{ label: "Show the edit", onPress: () => open(edit.row.key, true) }]}
        >
          {`Your edit of ${keySaid(edit.row)} is not saved, and the item is not in the list.`}
        </Notice>
      ))}
      detail={
        row === undefined ? undefined : (
          <WorkItemPane
            key={row.key}
            holdAs={workDraftId(plane, workspace, row.key)}
            takeFocus={focusOn === row.key}
            onTookFocus={() => setFocusOn(undefined)}
            row={row}
            said={item?.asked === asked ? item.said : undefined}
            onSave={async (change) => {
              const answer = await commands.saveWorkItem(plane, workspace, row.key, change);
              return answer.status === "error" ? { trouble: answer.error } : { saved: answer.data };
            }}
            onClose={() => open(undefined)}
            onOpen={(url) => void openUrl(url).catch(() => undefined)}
            onShowChat={onShowChat}
            onAgain={() => setItemAgain((was) => was + 1)}
          />
        )
      }
    />
  );
}

/**
 * **The Work view as drawn from what it has** (`WorkView`): its states, for the view and its
 * stories alike.
 *
 * - **Not asked yet**: "Reading…", never an empty list.
 * - **Refused**: the core's sentence, with Try again.
 * - **Nothing at all**: a repo the forge has not answered for yet says so, so an unread tracker is
 *   never drawn as an empty one.
 * - **The list**: open or closed, with each state's count; "200 of N" where the model's cap left
 *   some out.
 */
export function WorkList({
  workspace,
  said,
  shown,
  onShown,
  groupBy = "none",
  onGroupBy = () => undefined,
  onOpen,
  onShowChat,
  onStartChat,
  onAgain,
  detail,
  notices,
}: {
  workspace: string;
  said: WorkSaid;
  shown: WorkShown;
  onShown: (shown: WorkShown) => void;
  /** What the items are grouped by (W7): the list, the board or the milestones. */
  groupBy?: WorkGroupBy;
  onGroupBy?: (by: WorkGroupBy) => void;
  /** Open the detail pane of the item `key` (W12). */
  onOpen: (key: string) => void;
  /** Bring the chat in `session` to the front. */
  onShowChat: (session: number) => void;
  /** The opened item's detail pane, drawn beside the list (W12). */
  detail?: ReactNode;
  /** Standing lines of the view, above whatever it draws. */
  notices?: ReactNode;
  /** Open the picker for a chat on the item `key` (W15): an open issue's row offers it. */
  onStartChat?: (key: string) => void;
  /** Ask for the model again, after a refusal. */
  onAgain: () => void;
}) {
  const model = said !== undefined && "read" in said ? said.read : undefined;
  const listed = model !== undefined && model.open_total + model.closed_total > 0 && model;
  // What is said where there is no list to draw.
  let instead: ReactNode;
  if (said === undefined) instead = <Pending secondary>Reading this workspace's work…</Pending>;
  else if ("trouble" in said)
    instead = (
      <EmptyState
        mark={TriangleAlert}
        headline="This workspace's work couldn't be read"
        body={said.trouble}
        action={<Button onPress={onAgain}>Try again</Button>}
        testid="work-trouble"
      />
    );
  else if (!listed) {
    const empty = emptySaid(said.read);
    instead = (
      <EmptyState mark={ListTodo} headline={empty.headline} body={empty.body} testid="work-empty" />
    );
  }
  const unread = listed ? unreadSaid(listed.unread) : undefined;
  const actions = { onOpen, onShowChat, onStartChat };
  // **The detail has one place in the tree**, list or none: a read that fails or comes back never
  // draws its pane anew under the person's caret.
  return (
    <>
      {notices}
      {listed && (
        <div className="vault-tools work-tools">
          <SegmentedControl
            size="sm"
            aria-label="Group by"
            value={groupBy}
            onChange={(to) => onGroupBy(to === "state" || to === "milestone" ? to : "none")}
          >
            <Segment value="none">List</Segment>
            <Segment value="state">Board</Segment>
            <Segment value="milestone">Milestones</Segment>
          </SegmentedControl>
          {groupBy === "none" && <ShownChoice model={listed} shown={shown} onShown={onShown} />}
        </div>
      )}
      {unread !== undefined && (
        <p className="none" data-testid="work-unread">
          {unread}
        </p>
      )}
      {instead}
      {(listed || detail !== undefined) && (
        <div className="work-split">
          {!listed ? null : groupBy === "none" ? (
            <WorkTable
              label={`Work in ${workspace}`}
              rows={rowsShown(listed, shown)}
              none={shown === "open" ? "No open items" : "No closed items"}
              {...actions}
            />
          ) : (
            <WorkGroups workspace={workspace} model={listed} groupBy={groupBy} {...actions} />
          )}
          {detail}
        </div>
      )}
    </>
  );
}

/** **Open or closed**, for the list: each with its count, and how many of how many it shows. */
function ShownChoice({
  model,
  shown,
  onShown,
}: {
  model: WorkModel;
  shown: WorkShown;
  onShown: (shown: WorkShown) => void;
}) {
  const capped = cappedSaid(model, shown);
  return (
    <>
      <SegmentedControl
        size="sm"
        aria-label="Show the items that are"
        value={shown}
        onChange={(to) => onShown(to === "closed" ? "closed" : "open")}
      >
        <Segment value="open" count={model.open_total}>
          Open
        </Segment>
        <Segment value="closed" count={model.closed_total}>
          Closed
        </Segment>
      </SegmentedControl>
      {capped !== undefined && (
        <span className="ui-text-secondary" data-testid="work-capped">
          {`Showing ${capped}, the latest changed first`}
        </span>
      )}
    </>
  );
}

/**
 * **The groups on `groupBy`**: a board's columns or the milestones, each drawing its rows from one
 * map of the model's rows, built once per model rather than once per group (#9510).
 */
function WorkGroups({
  workspace,
  model,
  groupBy,
  ...actions
}: RowActions & { workspace: string; model: WorkModel; groupBy: WorkGroupBy }) {
  const byKey = useMemo(() => rowsByKey(model), [model]);
  return (
    <div
      className={groupBy === "state" ? "work-groups work-board" : "work-groups"}
      data-testid={`work-by-${groupBy}`}
    >
      {groupsOf(model, groupBy).map((group) => (
        <WorkGroupSection
          key={group.key}
          workspace={workspace}
          group={group}
          rows={groupRows(byKey, group)}
          progress={groupBy === "milestone"}
          {...actions}
        />
      ))}
    </div>
  );
}

/** What a row's controls do: the same in the list and in every group. */
interface RowActions {
  onOpen: (key: string) => void;
  onShowChat: (session: number) => void;
  onStartChat?: (key: string) => void;
}

/**
 * **One group** (W7): a board's column or a milestone, named with its count (and a milestone's due
 * day), a milestone with its progress, closed of all its items, the repos a shared title spans,
 * and its rows. A named group under its heading, never a landmark: a landmark per milestone is
 * noise to a screen reader where there are many (#9510).
 */
function WorkGroupSection({
  workspace,
  group,
  rows,
  progress,
  ...actions
}: RowActions & {
  workspace: string;
  group: WorkGroup;
  rows: WorkRow[];
  /** Draw its progress: a milestone's. */
  progress: boolean;
}) {
  const named = groupSaid(group);
  const capped = groupCappedSaid(group);
  const spans = groupReposSaid(group);
  const heading = useId();
  return (
    <div
      role="group"
      className="work-group"
      aria-labelledby={heading}
      data-testid={`work-group-${group.key}`}
    >
      <div className="work-group-head">
        <h3 className="work-group-title" id={heading}>
          {named}
        </h3>
        <Badge aria-hidden="true">{group.total}</Badge>
        <span className="sr-only">{groupCountSaid(group)}</span>
        {capped !== undefined && (
          <span className="ui-text-secondary">{`Showing ${capped}, the latest changed first`}</span>
        )}
      </div>
      {spans !== undefined && <p className="ui-text-secondary work-group-repos">{spans}</p>}
      {progress && (
        <Meter
          className="work-group-progress"
          label={`Progress of ${group.title}`}
          value={group.closed}
          minValue={0}
          maxValue={Math.max(group.total, 1)}
          valueLabel={progressSaid(group)}
        />
      )}
      <WorkTable
        label={`${named} in ${workspace}`}
        rows={rows}
        none={groupNoneSaid(group)}
        {...actions}
      />
    </div>
  );
}

/** **The rows as a table**: the list's, and each group's. */
function WorkTable({
  label,
  rows,
  none,
  onOpen,
  onShowChat,
  onStartChat,
}: RowActions & {
  label: string;
  rows: WorkRow[];
  /** What is said where there is no row. */
  none: string;
}) {
  if (rows.length === 0)
    return <EmptyState variant="panel" headline={none} testid="work-none-shown" />;
  return (
    <Table aria-label={label} className="work-list">
      <TableHeader>
        <TableColumn isRowHeader>Title</TableColumn>
        <TableColumn>Item</TableColumn>
        <TableColumn>State</TableColumn>
        <TableColumn>Labels</TableColumn>
        <TableColumn>Milestone</TableColumn>
        <TableColumn>Assignees</TableColumn>
        <TableColumn>Chats</TableColumn>
        <TableColumn>Updated</TableColumn>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow
            key={row.key}
            id={row.key}
            textValue={row.title}
            data-testid={`work-${keySaid(row)}`}
            onAction={() => onOpen(row.key)}
          >
            <TableCell>{row.title}</TableCell>
            <TableCell textValue={keySaid(row)}>
              <span className="work-item">
                {keySaid(row)}
                <Badge data-visibility={row.visibility ?? "unknown"}>
                  {visibilitySaid(row.visibility)}
                </Badge>
              </span>
            </TableCell>
            <TableCell>{row.kind === "epic" ? `${row.state} epic` : row.state}</TableCell>
            <TableCell>{row.labels.join(", ")}</TableCell>
            <TableCell>{milestoneSaid(row)}</TableCell>
            <TableCell>{row.assignees.join(", ")}</TableCell>
            <TableCell textValue={row.chats.map(chatSaid).join(", ")}>
              <span className="work-chats">
                {row.chats.map((chat) => (
                  <span key={chat.id} className="work-chat">
                    {chatShows(chat) ? (
                      <Button
                        size="sm"
                        variant="quiet-link"
                        aria-label={`Show the chat ${chatSaid(chat)}`}
                        onPress={() => onShowChat(chat.session)}
                      >
                        {chatSaid(chat)}
                      </Button>
                    ) : (
                      <span className="ui-text-secondary">{chatSaid(chat)}</span>
                    )}
                    {chatStatesSaid(chat, row.forge).map(({ state, said }) => (
                      <Badge
                        key={state}
                        data-chat-state={state}
                        variant={
                          state === "needs-you" || state === "ci-red" ? "waiting" : "neutral"
                        }
                      >
                        {said}
                      </Badge>
                    ))}
                  </span>
                ))}
                {onStartChat !== undefined && startable(row) && (
                  <Button
                    size="sm"
                    variant="quiet-link"
                    aria-label={`Start a chat on this: ${keySaid(row)}`}
                    onPress={() => onStartChat(row.key)}
                  >
                    Start a chat on this
                  </Button>
                )}
              </span>
            </TableCell>
            <TableCell>{updatedSaid(row.updated_at)}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
