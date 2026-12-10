// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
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
  emptySaid,
  keySaid,
  milestoneSaid,
  rowsShown,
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
 * **A workspace's Work view** (W6, #737): the forge items of its repos, from the Work model
 * (`work_model`, W5), with the chats linked to each. A read view: a row opens the item's page on
 * its forge, and a linked chat open in this app is brought to the front. Nothing here writes.
 *
 * **Asked when it opens, again when the project changes on disk** (a work link is a file of the
 * plane), **when the window gains the focus, and once a minute while it is shown**: the item cache
 * fills on its own, and nothing announces it. While it is drawn, the window tells the forge
 * poller `work` (`mergeFocus.ts`), so the fill runs every minute.
 */
export function WorkView({
  plane,
  workspace,
  changed,
  onShowChat,
}: {
  plane: PlaneId;
  workspace: string;
  /** Bumped when the project changes on disk: the view asks again. */
  changed: number;
  /** Bring the chat in `session` to the front. */
  onShowChat: (session: number) => void;
}) {
  const [said, setSaid] = useState<WorkSaid>();
  const [shown, setShown] = useState<WorkShown>("open");
  const [again, setAgain] = useState(0);
  const focused = useWindowFocused();
  useWhileShown(WORK_READ_AGAIN_MS, () => setAgain((was) => was + 1));
  useEffect(() => {
    let gone = false;
    void commands
      .workModel(plane, workspace)
      .then((answer) => {
        if (gone) return;
        setSaid(answer.status === "error" ? { trouble: answer.error } : { read: answer.data });
      })
      .catch((err: unknown) => {
        if (!gone) setSaid({ trouble: String(err) });
      });
    return () => {
      gone = true;
    };
  }, [plane, workspace, changed, focused, again]);
  return (
    <WorkList
      workspace={workspace}
      said={said}
      shown={shown}
      onShown={setShown}
      onOpen={(url) => void openUrl(url).catch(() => undefined)}
      onShowChat={onShowChat}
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
        <p className="none">{shown === "open" ? "No open items." : "No closed items."}</p>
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
                    {row.chats.map((chat) =>
                      chatShows(chat) ? (
                        <Button
                          key={chat.id}
                          size="sm"
                          variant="quiet-link"
                          aria-label={`Show the chat ${chatSaid(chat)}`}
                          onPress={() => onShowChat(chat.session)}
                        >
                          {chatSaid(chat)}
                        </Button>
                      ) : (
                        <span key={chat.id} className="ui-text-secondary">
                          {chatSaid(chat)}
                        </span>
                      ),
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
