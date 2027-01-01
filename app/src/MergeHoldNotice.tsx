// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useState } from "react";
import type { PlaneId, Shown } from "./bindings";
import { answerTaken, asksMoved } from "./asks";
import { Notice, type NoticeAction } from "./Notice";
import { MergeFacts } from "./MergeFacts";
import { useViewChanges, VIEW_CHANGES } from "./MergeChanges";
import {
  CHECKING,
  confirmationOf,
  fallbackConfirm,
  mergingSaid,
  performingOf,
  rereadMerge,
} from "./mergeHold";
import { WorkingFor } from "./WorkingFor";
import { NOTICE_MOVED_JUST_NOW, SETTLE_MS } from "./noticeSettle";
import { pressBegan } from "./pressBegan";

/** The time now: when a question asked once more is drawn. */
const drawnAt = () => performance.now();

/**
 * **A held merge on its chat's pane** (T1-39; R-114, Q239): the merge its chat's hook held,
 * where the person looks at the chat, as well as on its row in Asks, from the asks registry, so
 * an answer in either place clears both.
 *
 * - **Merge** is the app's own forge call, at the head the ask was raised at, and asks once more
 *   first, in the risk's own sentence (`Shown.risk.confirm`), or purlis's own where the hold
 *   arrived without its risk (Q268): Merge again acts, Cancel takes the
 *   question back. **A press that did nothing leaves the question standing** while the core still
 *   asks the same one (#10785), so a read that came late costs one press again, not two. A confirmation holds only for the ask and the question it was asked of, so a
 *   hold raised again at a moved head (Q242), or whose facts refreshed (Q248), asks from the
 *   start. **Merge reads the request again before it asks once more** (Q248, T1-40), so the
 *   question is asked of what the forge says now; and **the Merge it asks with waits to settle**,
 *   so a double click that opened the question doesn't answer it too.
 * - **Don't merge** merges nothing.
 * - **While a press is at the forge** (#9156), pressed here or on its row, the hold says so and
 *   Merge and Don't merge are off.
 * - **View changes** shows the request's changes and marks its head viewed (T1-41, R-302), so it
 *   says so beside the facts.
 *
 * It shows what the merge row does (`MergeFacts`, T1-40): the checks as of the forge's read, the
 * ruleset state with the gap beside it, and the title last, as text the chat may have written.
 * A hold is never a rule (R-143): nothing here is remembered, whatever the ask carries. Every
 * word but the ask's own sentences and the forge's facts is purlis's.
 */
export function MergeHoldNotice({
  plane,
  session,
  asks,
  onWay,
}: {
  plane: PlaneId;
  session: number;
  /** This chat's asks its pane draws, of which its holds are taken. */
  asks: readonly Shown[];
  /** An answer was pressed: its words, and the ask it answered. */
  onWay?: (words: string, ask: Shown) => void;
}) {
  const holds = asks.filter((one) => one.session === session && one.answer.via === "merge-hold");
  return (
    <>
      {holds.map((hold) => (
        <OneHold key={hold.ask} plane={plane} hold={hold} onWay={onWay} />
      ))}
    </>
  );
}

function OneHold({
  plane,
  hold,
  onWay,
}: {
  plane: PlaneId;
  hold: Shown;
  onWay?: (words: string, ask: Shown) => void;
}) {
  const [refused, setRefused] = useState<string>();
  const [busy, setBusy] = useState(false);
  /** The option whose press is out: its button alone says it works (#10789). */
  const [pressed, setPressed] = useState<string>();
  const changes = useViewChanges(plane, hold);
  /** The question Merge asked once more, for the ask it was asked of. */
  const [asked, setAsked] = useState<string>();
  // A merge always asks once more (Q268): in the risk's own sentence, or in purlis's own where
  // the hold arrived without its risk, so it never merges on the first press.
  const confirm = hold.risk?.confirm ?? fallbackConfirm(hold);
  // As the row's (`InboxAsks`): the answer's facts are part of the question, so a refresh of
  // them (Q248) takes an open confirmation back.
  const question = confirmationOf(hold);
  const merge = hold.options.find((one) => one.id === "merge");
  const confirming = asked === question && merge !== undefined;
  const running = performingOf(hold);
  /** Merge and Don't merge send nothing: a press of this notice's, or of the ask's, is out. */
  const away = busy || running !== undefined;
  /** The question asked once more, and when it was drawn, taken in the render that draws it: its
   *  Merge acts once it has stood from then. One asked anew stands anew, though it was asked and
   *  taken back before. */
  const sure = confirming ? question : undefined;
  const [drawn, setDrawn] = useState(() => ({ sure, at: drawnAt() }));
  if (drawn.sure !== sure) setDrawn({ sure, at: drawnAt() });

  /** Merge's first press: the request read again, and the question asked of what it says. */
  const askAgain = () => {
    if (busy) return;
    setBusy(true);
    setPressed("merge");
    setRefused(undefined);
    void rereadMerge(plane, hold)
      .catch((err: unknown) => ({ refused: String(err), question: undefined }))
      .then((read) => {
        if (read.refused !== undefined) setRefused(read.refused);
        else if (read.question !== undefined) {
          setAsked(read.question);
        }
      })
      .finally(() => setBusy(false));
  };

  const send = (option: string, label: string) => {
    if (busy) return;
    setBusy(true);
    setPressed(option);
    setRefused(undefined);
    onWay?.(label, hold);
    void answerTaken(plane, hold, option)
      .catch((err: unknown) => ({ refused: `purlis could not send it: ${String(err)}` }))
      .then((answer) => {
        setRefused(answer.refused);
        if (answer.refused === undefined) setAsked(undefined);
      })
      .finally(() => {
        setBusy(false);
        asksMoved(plane);
      });
  };
  const dont = hold.options.find((one) => one.id === "dont-merge");
  if (dont === undefined) return null;

  /** Whether `id`'s button is the one at work, or off while something else is. */
  const work = (id: string) => {
    const pending = busy && pressed === id;
    return { pending, unavailable: away && !pending };
  };
  // No Merge is offered while its base waits for a required check (#10785): its facts say which.
  const mergeWay: NoticeAction | undefined = merge && {
    label: merge.label,
    allows: true,
    ...work(merge.id),
    pendingSays: confirming ? mergingSaid(hold) : CHECKING,
    // Merge asks once more before it acts (Q239, Q268), and the Merge it asks with acts only
    // once the question has settled.
    onPress: () => {
      if (!confirming) askAgain();
      else if (pressBegan() - drawn.at < SETTLE_MS) setRefused(NOTICE_MOVED_JUST_NOW);
      else send(merge.id, merge.label);
    },
  };
  const dontWay: NoticeAction = {
    label: dont.label,
    ...work(dont.id),
    onPress: () => send(dont.id, dont.label),
  };
  const fixes: readonly [NoticeAction, ...NoticeAction[]] =
    mergeWay === undefined
      ? [dontWay]
      : confirming
        ? [mergeWay, { label: "Cancel", unavailable: busy, onPress: () => setAsked(undefined) }]
        : [mergeWay, dontWay];
  // Shown while nothing is asked once more: the question stands alone.
  const viewWay: NoticeAction | undefined = confirming
    ? undefined
    : { label: VIEW_CHANGES, pending: changes.busy, onPress: changes.view };
  const trouble = refused ?? changes.refused;
  return (
    <>
      <Notice
        cause={`merge-hold:${hold.ask}`}
        at="pane"
        tone={trouble === undefined ? "news" : "trouble"}
        label="Merge held"
        since={hold.since}
        waits
        fixes={fixes}
        link={viewWay}
      >
        {confirming ? confirm : hold.risk == null ? hold.says : `${hold.says} ${hold.risk.why}.`}
        {running !== undefined && ` ${running}`}
        {busy && (
          <>
            {" "}
            <WorkingFor reads={pressed === "merge" && running === undefined} />
          </>
        )}
        {trouble !== undefined && ` ${trouble}`}
        {hold.answer.via === "merge-hold" && (
          <MergeFacts facts={hold.answer.facts} queues={hold.answer.queues} />
        )}
      </Notice>
      {changes.dialog}
    </>
  );
}
