// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState, type ReactNode } from "react";
import Markdown from "react-markdown";
import { TriangleAlert } from "lucide-react";
import type { WorkItemChange, WorkItemDetail, WorkItemFields, WorkRow } from "./bindings";
import { Notice } from "./Notice";
import { COMPONENTS } from "./SessionRecordTab";
import { Badge } from "./ui/badge/Badge";
import { Button, ButtonRow } from "./ui/button/Button";
import { EmptyState } from "./ui/empty-state/EmptyState";
import { TextArea, TextField } from "./ui/field/Field";
import { Pending } from "./ui/pending/Pending";
import { Select } from "./ui/select/Select";
import {
  KEPT,
  changeOf,
  chatSaid,
  chatShows,
  chatStatesSaid,
  draftOf,
  editable,
  keySaid,
  type WorkDraft,
} from "./workRows";

/** What the pane has of its item: nothing yet, the forge's answer, or why it could not be read. */
export type ItemSaid = undefined | { read: WorkItemDetail } | { trouble: string };

/** What a save answered: the item as the forge's write answered it, or why it was not saved. */
export type SaveAnswer = { saved: WorkItemFields } | { trouble: string };

/** The forge's name, as its people say it. */
const forgeSaid = (row: WorkRow) => (row.forge === "gitlab" ? "GitLab" : "GitHub");

/**
 * **One work item's detail pane** (W12, #738): opened from its row in the Work view.
 *
 * - **Its description**, rendered as the Markdown it is, as the forge holds it now (W11's read;
 *   the item cache keeps no description). Its labels, milestone, assignees and linked chats, with
 *   each chat's live state (W15), and a way to its page on the forge.
 * - **Edit** opens one form for the description, the labels and the milestone. **Only the
 *   controls the person has rights for are drawn** (`row.may`, from the rights the fill read):
 *   without triage rights there is no label control at all, never a greyed one. Where they may
 *   change nothing, there is no Edit.
 * - **Nothing is sent until Save**, and Save sends only what changed. While it is sent the form
 *   says so and holds still; a refusal is said in the forge's or the core's own words, with the
 *   edit kept, so the person can try again or cancel.
 */
export function WorkItemPane({
  row,
  said,
  onSave,
  onClose,
  onOpen,
  onShowChat,
  onAgain,
}: {
  row: WorkRow;
  said: ItemSaid;
  /** Send the change; the answer says whether the forge took it. */
  onSave: (change: WorkItemChange) => Promise<SaveAnswer>;
  onClose: () => void;
  /** Open the item's page on its forge. */
  onOpen: (url: string) => void;
  /** Bring the chat in `session` to the front. */
  onShowChat: (session: number) => void;
  /** Read the item again, after a refusal. */
  onAgain: () => void;
}) {
  const [saved, setSaved] = useState<WorkItemFields>();
  const [draft, setDraft] = useState<WorkDraft>();
  const [saving, setSaving] = useState(false);
  const [trouble, setTrouble] = useState<string>();
  const key = keySaid(row);
  const head = (
    <div className="work-detail-head">
      <h3 className="work-detail-title">{row.title}</h3>
      <ButtonRow size="sm">
        <Button variant="quiet-link" onPress={() => onOpen(row.url)}>
          {`Open on ${forgeSaid(row)}`}
        </Button>
        <Button variant="quiet" aria-label={`Close ${key}`} onPress={onClose}>
          Close
        </Button>
      </ButtonRow>
    </div>
  );
  const frame = (body: ReactNode) => (
    <section className="work-detail" aria-label={`Item ${key}`} data-testid="work-detail">
      {head}
      {body}
    </section>
  );
  if (said === undefined)
    return frame(<Pending secondary>{`Reading ${key} from ${forgeSaid(row)}…`}</Pending>);
  if ("trouble" in said)
    return frame(
      <EmptyState
        variant="panel"
        mark={TriangleAlert}
        headline="This item couldn't be read"
        body={said.trouble}
        action={<Button onPress={onAgain}>Try again</Button>}
        testid="work-detail-trouble"
      />,
    );
  const item = saved ?? said.read.item;
  const milestones = said.read.milestones;
  // The milestone is offered only where its list was read: a list that failed offers none.
  const may = {
    ...row.may,
    milestone: row.may.milestone && said.read.milestones_trouble === null,
  };
  const change = draft === undefined ? undefined : changeOf(draft, item, milestones, may);
  const save = () => {
    if (change === undefined || saving) return;
    setSaving(true);
    setTrouble(undefined);
    void onSave(change)
      .then((answer) => {
        if ("saved" in answer) {
          setSaved(answer.saved);
          setDraft(undefined);
        } else setTrouble(answer.trouble);
      })
      .catch((err: unknown) => setTrouble(String(err)))
      .finally(() => setSaving(false));
  };
  return frame(
    <>
      <dl className="facts work-detail-facts">
        <dt>Item</dt>
        <dd>{key}</dd>
        {draft === undefined || !may.labels ? (
          <>
            <dt>Labels</dt>
            <dd data-testid="work-detail-labels">
              {item.labels.length === 0 ? (
                <span className="ui-text-secondary">None</span>
              ) : (
                <span className="work-labels">
                  {item.labels.map((label) => (
                    <Badge key={label}>{label}</Badge>
                  ))}
                </span>
              )}
            </dd>
          </>
        ) : null}
        {draft === undefined || !may.milestone ? (
          <>
            <dt>Milestone</dt>
            <dd data-testid="work-detail-milestone">
              {item.milestone ?? <span className="ui-text-secondary">None</span>}
            </dd>
          </>
        ) : null}
        <dt>Assignees</dt>
        <dd>
          {item.assignees.length === 0 ? (
            <span className="ui-text-secondary">None</span>
          ) : (
            item.assignees.join(", ")
          )}
        </dd>
        <dt>Chats</dt>
        <dd>
          {row.chats.length === 0 ? (
            <span className="ui-text-secondary">None linked</span>
          ) : (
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
                  {chatStatesSaid(chat, row.forge).map(({ state, said: words }) => (
                    <Badge
                      key={state}
                      data-chat-state={state}
                      variant={state === "needs-you" || state === "ci-red" ? "waiting" : "neutral"}
                    >
                      {words}
                    </Badge>
                  ))}
                </span>
              ))}
            </span>
          )}
        </dd>
      </dl>
      {said.read.milestones_trouble !== null && row.may.milestone && (
        <p className="ui-text-secondary" data-testid="work-detail-milestones-trouble">
          {`${said.read.milestones_trouble}. The milestone can't be changed here until they can.`}
        </p>
      )}
      {draft === undefined ? (
        <>
          <div className="work-detail-body" data-testid="work-detail-body">
            {item.body.trim() === "" ? (
              <p className="ui-text-secondary">No description.</p>
            ) : (
              <Markdown skipHtml components={COMPONENTS}>
                {item.body}
              </Markdown>
            )}
          </div>
          {editable(may) && (
            <ButtonRow size="sm">
              <Button onPress={() => setDraft(draftOf(item, milestones))}>Edit</Button>
            </ButtonRow>
          )}
        </>
      ) : (
        <div className="work-detail-form" role="group" aria-label={`Edit ${key}`}>
          {may.labels && (
            <TextField
              label="Labels"
              help="Names separated by commas, as the forge spells them."
              value={draft.labels}
              isDisabled={saving}
              onChange={(labels) => setDraft((was) => was && { ...was, labels })}
              data-testid="work-detail-labels-field"
            />
          )}
          {may.milestone && (
            <div className="work-detail-milestone">
              <span id={`work-milestone-${row.key}`}>Milestone</span>
              <Select
                size="sm"
                aria-labelledby={`work-milestone-${row.key}`}
                value={draft.milestone}
                placeholder={item.milestone ?? "No milestone"}
                isDisabled={saving}
                options={[
                  ...(draft.milestone === KEPT && item.milestone !== null
                    ? [{ value: KEPT, label: `${item.milestone} (current)` }]
                    : []),
                  { value: "", label: "No milestone" },
                  ...milestones.map((m) => ({ value: String(m.number), label: m.title })),
                ]}
                onValueChange={(milestone) => setDraft((was) => was && { ...was, milestone })}
                data-testid="work-detail-milestone-field"
              />
            </div>
          )}
          {may.body && (
            <TextArea
              label="Description"
              help="Markdown, as the forge renders it."
              rows={10}
              value={draft.body}
              isDisabled={saving}
              onChange={(body) => setDraft((was) => was && { ...was, body })}
              data-testid="work-detail-body-field"
            />
          )}
          {trouble !== undefined && (
            <Notice
              cause="work-item-save-refused"
              tone="trouble"
              fixes={[{ label: "Save again", onPress: save }]}
              onDismiss={() => setTrouble(undefined)}
            >
              {`Not saved. ${trouble}`}
            </Notice>
          )}
          <ButtonRow size="sm">
            <Button
              variant="primary"
              onPress={save}
              pending={saving}
              pendingSays="Saving…"
              isDisabled={change === undefined}
              tooltip={change === undefined ? "Nothing has changed yet" : undefined}
            >
              {`Save to ${forgeSaid(row)}`}
            </Button>
            <Button
              unavailable={saving}
              onPress={() => {
                setDraft(undefined);
                setTrouble(undefined);
              }}
            >
              Cancel
            </Button>
          </ButtonRow>
        </div>
      )}
    </>,
  );
}
