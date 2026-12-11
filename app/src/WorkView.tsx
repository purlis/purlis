// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ListTodo, TriangleAlert } from "lucide-react";
import { commands, type PlaneId, type WorkModel } from "./bindings";
import { Badge } from "./ui/badge/Badge";
import { Button } from "./ui/button/Button";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { Pending } from "./ui/pending/Pending";
import { Segment, SegmentedControl } from "./ui/choice/Radio";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "./ui/table/Table";
import { useWhileShown } from "./whileShown";
import { useWindowFocused } from "./windowFocused";
import {
  cappedSaid,
  chatSaid,
  chatShows,
  chatStatesSaid,
  emptySaid,
  keySaid,
  milestoneSaid,
  rowsShown,
  startable,
  unreadSaid,
  updatedSaid,
  visibilitySaid,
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

/** Forgets every workspace's choice: for tests, which share the module. */
export function forgetWorkShown(): void {
  SHOWN.clear();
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
 * request open and its CI failing.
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
  const [again, setAgain] = useState(0);
  const focused = useWindowFocused();
  useWhileShown(WORK_READ_AGAIN_MS, () => setAgain((was) => was + 1));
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
  return (
    <WorkList
      workspace={workspace}
      said={said}
      shown={shown}
      onShown={(to) => {
        SHOWN.set(shownKey(plane, workspace), to);
        setShown(to);
      }}
      onOpen={(url) => void openUrl(url).catch(() => undefined)}
      onShowChat={onShowChat}
      onStartChat={onStartChat}
      onAgain={() => setAgain((was) => was + 1)}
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
  onOpen,
  onShowChat,
  onStartChat,
  onAgain,
}: {
  workspace: string;
  said: WorkSaid;
  shown: WorkShown;
  onShown: (shown: WorkShown) => void;
  /** Open an item's page on its forge. */
  onOpen: (url: string) => void;
  /** Bring the chat in `session` to the front. */
  onShowChat: (session: number) => void;
  /** Open the picker for a chat on the item `key` (W15): an open issue's row offers it. */
  onStartChat?: (key: string) => void;
  /** Ask for the model again, after a refusal. */
  onAgain: () => void;
}) {
  if (said === undefined) return <Pending secondary>Reading this workspace's work…</Pending>;
  if ("trouble" in said)
    return (
      <EmptyState
        mark={TriangleAlert}
        headline="This workspace's work couldn't be read"
        body={said.trouble}
        action={<Button onPress={onAgain}>Try again</Button>}
        testid="work-trouble"
      />
    );
  const model = said.read;
  if (model.open_total + model.closed_total === 0) {
    const empty = emptySaid(model);
    return (
      <EmptyState mark={ListTodo} headline={empty.headline} body={empty.body} testid="work-empty" />
    );
  }
  const rows = rowsShown(model, shown);
  const capped = cappedSaid(model, shown);
  const unread = unreadSaid(model.unread);
  return (
    <>
      <div className="vault-tools work-tools">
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
      </div>
      {unread !== undefined && (
        <p className="none" data-testid="work-unread">
          {unread}
        </p>
      )}
      {rows.length === 0 ? (
        <EmptyState
          variant="panel"
          headline={shown === "open" ? "No open items" : "No closed items"}
          testid="work-none-shown"
        />
      ) : (
        <Table aria-label={`Work in ${workspace}`} className="work-list">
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
                onAction={() => onOpen(row.url)}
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
      )}
    </>
  );
}
