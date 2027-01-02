// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useRef, type ReactNode } from "react";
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
  changedElsewhere,
  dropFields,
  fieldsOf,
  seen,
  sendWorkDraft,
  setWorkDraft,
  typed,
  unsentOf,
  updateWorkDraft,
  useSaved,
  useWorkDrafts,
  workDraft,
} from "./workDrafts";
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

/** The fields a notice names, as one phrase. */
const FIELD_SAID: Record<keyof WorkDraft, string> = {
  body: "description",
  labels: "labels",
  milestone: "milestone",
};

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
 * - **The edit outlives the pane** (`workDrafts`), and so does what a save answered: another
 *   tab, or a read that fails, loses nothing. While the item can't be read the form is drawn
 *   from what it last held, with Save off. A field changed on the forge since the edit started
 *   is said before Save replaces it, and one a save can't send any more stays as an edit.
 */
export function WorkItemPane({
  holdAs,
  takeFocus = false,
  onTookFocus,
  row,
  said,
  onSave,
  onClose,
  onOpen,
  onShowChat,
  onAgain,
}: {
  /** The name its edit is kept under (`workDraftId`). */
  holdAs: string;
  /** Put the focus in the pane as it is first drawn: the press that asked for it is gone. */
  takeFocus?: boolean;
  /** The focus was taken: it is not asked for again. */
  onTookFocus?: () => void;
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
  const saved = useSaved(holdAs);
  const held = useWorkDrafts().get(holdAs);
  const section = useRef<HTMLElement>(null);
  const wanted = useRef(takeFocus);
  const took = useRef(onTookFocus);
  useEffect(() => {
    if (!wanted.current) return;
    const at =
      section.current?.querySelector<HTMLElement>("input, textarea") ??
      section.current?.querySelector<HTMLElement>("button");
    at?.focus();
    took.current?.();
  }, []);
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
    <section
      ref={section}
      className="work-detail"
      aria-label={`Item ${key}`}
      data-testid="work-detail"
    >
      {head}
      {body}
    </section>
  );
  const read = said !== undefined && "read" in said ? said.read : undefined;
  const unread = read === undefined;
  if (held === undefined && said === undefined)
    return frame(<Pending secondary>{`Reading ${key} from ${forgeSaid(row)}…`}</Pending>);
  if (held === undefined && said !== undefined && "trouble" in said)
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
  // Without a fresh read there is an edit held (the two returns above), drawn from what it had.
  const known = (read ?? held?.read) as WorkItemDetail;
  const item = saved ?? known.item;
  const milestones = known.milestones;
  // The milestone is offered only where its list was read: a list that failed offers none.
  const may = {
    ...row.may,
    milestone: row.may.milestone && known.milestones_trouble === null,
  };
  const draft = held && fieldsOf(held, item, milestones);
  const saving = held?.saving !== undefined;
  const trouble = held?.trouble;
  const change = draft === undefined ? undefined : changeOf(draft, item, milestones, may);
  // A field is drawn where it may be changed, and where words were typed into it: rights taken
  // away since leave them to be copied.
  const drawn = (field: "body" | "labels") =>
    may[field] || (held !== undefined && held.draft[field] !== held.from[field]);
  const unsent = held === undefined || unread ? [] : unsentOf(held, item, milestones, may);
  // A field that can't be sent replaces nothing: only the line above speaks of it.
  const elsewhere =
    held === undefined || unread
      ? []
      : changedElsewhere(held, item).filter((field) => !unsent.includes(field));
  const named = (fields: readonly (keyof WorkDraft)[]) =>
    fields.map((field) => FIELD_SAID[field]).join(", ");
  const type = (field: keyof WorkDraft, value: string) => {
    const now = workDraft(holdAs);
    if (now !== undefined)
      setWorkDraft(holdAs, {
        ...typed(now, item, milestones, field, value),
        row,
        read: { ...known, item },
      });
  };
  const edit = () => {
    const from = draftOf(item, milestones);
    const started = { draft: from, from, milestone: item.milestone };
    setWorkDraft(holdAs, { ...started, row, read: { ...known, item } });
  };
  const drop = () => setWorkDraft(holdAs, undefined);
  const save = () => {
    if (change === undefined || saving || unread) return;
    const answer = sendWorkDraft(holdAs, unsent);
    void onSave(change)
      .then((said) => {
        if ("saved" in said) answer?.saved(said.saved, milestones);
        else answer?.refused(said.trouble);
      })
      .catch((err: unknown) => answer?.refused(String(err)));
  };
  return frame(
    <>
      <dl className="facts work-detail-facts">
        <dt>Item</dt>
        <dd>{key}</dd>
        {draft === undefined || !drawn("labels") ? (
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
      {known.milestones_trouble !== null && row.may.milestone && (
        <p className="ui-text-secondary" data-testid="work-detail-milestones-trouble">
          {`${known.milestones_trouble}. The milestone can't be changed here until they can.`}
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
          {editable(may) && !unread && (
            <ButtonRow size="sm">
              <Button onPress={edit}>Edit</Button>
            </ButtonRow>
          )}
        </>
      ) : (
        <div className="work-detail-form" role="group" aria-label={`Edit ${key}`}>
          {said === undefined && (
            <Pending secondary>{`Reading ${key} from ${forgeSaid(row)}…`}</Pending>
          )}
          {said !== undefined && "trouble" in said && (
            <Notice
              cause={`work-item-unread:${row.key}`}
              tone="trouble"
              fixes={[{ label: "Try again", onPress: onAgain }]}
            >
              {`This item couldn't be read, so Save is off. Your edit is kept. ${said.trouble}`}
            </Notice>
          )}
          {unsent.length > 0 && !saving && (
            <Notice
              cause={`work-item-unsent:${row.key}`}
              tone="trouble"
              fixes={[
                {
                  label: "Drop that change",
                  onPress: () => dropFields(holdAs, unsent, item, milestones),
                },
              ]}
            >
              {`Save can't send your change to the ${named(unsent)} now. It is kept.`}
            </Notice>
          )}
          {elsewhere.length > 0 && !saving && (
            <Notice
              cause={`work-item-changed:${row.key}`}
              tone="trouble"
              fixes={[{ label: "Drop my edit", onPress: drop }]}
              onDismiss={() => held && setWorkDraft(holdAs, seen(held, item, milestones))}
            >
              {`Changed on ${forgeSaid(row)} since you started editing: ${named(elsewhere)}. Saving replaces ${elsewhere.length === 1 ? "it" : "them"} with yours.`}
            </Notice>
          )}
          {drawn("labels") && (
            <TextField
              label="Labels"
              help="Names separated by commas, as the forge spells them."
              value={draft.labels}
              isDisabled={saving}
              isReadOnly={!may.labels}
              onChange={(labels) => type("labels", labels)}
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
                onValueChange={(milestone) => type("milestone", milestone)}
                data-testid="work-detail-milestone-field"
              />
            </div>
          )}
          {drawn("body") && (
            <TextArea
              label="Description"
              help="Markdown, as the forge renders it."
              rows={10}
              value={draft.body}
              isDisabled={saving}
              isReadOnly={!may.body}
              onChange={(body) => type("body", body)}
              data-testid="work-detail-body-field"
            />
          )}
          {trouble !== undefined && (
            <Notice
              cause="work-item-save-refused"
              tone="trouble"
              fixes={[{ label: "Save again", onPress: save }]}
              onDismiss={() => updateWorkDraft(holdAs, { trouble: undefined })}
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
              isDisabled={change === undefined || unread}
              tooltip={
                change === undefined && unsent.length === 0 ? "Nothing has changed yet" : undefined
              }
            >
              {`Save to ${forgeSaid(row)}`}
            </Button>
            <Button unavailable={saving} onPress={drop}>
              Cancel
            </Button>
          </ButtonRow>
        </div>
      )}
    </>,
  );
}
