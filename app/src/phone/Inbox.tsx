// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Inbox tab** (#9763, #10099): what waits for the person first, then the chats
 * that are stuck or failed, then the finished work they have not looked at. Every row opens
 * something; **none answers**, so an Allow is only ever on the ask's own card, under its whole
 * words. How many asks wait is counted on the tab bar's Inbox and over the list.
 *
 * **A stuck or failed chat** (#10103) is one the computer says is so (`stuckOrFailed`), drawn as
 * Chats draws it. It is no ask, so the tab's count leaves it out (ADR 0121), and it is not listed
 * again as finished.
 *
 * **A finished row says the first lines of what its chat said last** (#10104), read once the row is
 * in sight (`lastSaid.ts`), so the list never waits for them.
 *
 * **An ask is marked seen or snoozed from its row** (#10102, the phone design's "Gestures"): a
 * swipe left marks it seen, a swipe right asks how long to snooze it, and the row's menu holds
 * both. The computer keeps the marks (#9757), so what is drawn is only what it sends: a seen ask
 * still waits, with a badge, and a snoozed one is listed apart, not counted, and may be snoozed
 * for another time. Neither is offered while a mark of the ask is on its way (`marks.ts`), nor
 * while the computer is not reached: a mark is made only on a link. One made just before the link
 * went is sent again on the next, for five minutes, and the Inbox says it is late.
 *
 * **Why the phone is reading only, and the step to a new key for approvals**, stand under the title
 * (`Approvals.tsx`): both are about every ask in the list.
 *
 * **The answers this phone keeps for a day are listed last** (#9765): each Deny made without
 * signal, waiting to be sent or with what it came to, so one sent after its ask has gone is still
 * told, for example that the ask was already answered on the computer.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { AlarmClock, Eye } from "lucide-react";
import { backAtSaid, type SnoozeFor } from "../AsksSnooze";
import { Notice } from "../Notice";
import { clockNow } from "../rowClock";
import { Badge, Count } from "../ui/badge/Badge";
import { Card } from "../ui/card/Card";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { Dialog } from "../ui/dialog/Dialog";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import type { RowAction } from "../ui/list/RowSwipe";
import { RowBelow, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { hasKeyStep, KeyStep, ReadsOnly } from "./Approvals";
import { chatRow } from "./Chats";
import { stateOf, stateSaid, stuckOrFailed } from "./grouped";
import {
  chatOf,
  isSeen,
  type ApprovalWays,
  type Ask,
  type ByMark,
  type Chat,
  type Finished,
  type Home,
  type Shown,
} from "./home";
import { useLastSaid, type LastSaid } from "./lastSaid";
import { snoozeUntil, useMarks, type NotMarked } from "./marks";
import { PhonePage } from "./Page";
import {
  MARK_LATE,
  NOT_MASKED_SAID,
  ago,
  askerSaid,
  chatSaid,
  keptSaid,
  markFailed,
  oneLine,
} from "./said";

/** How many asks wait, as a screen reader hears the count. */
export const waitingSaid = (count: number) =>
  count === 1 ? "1 ask waits for you" : `${count} asks wait for you`;

/** **A chat's mark on a row**, where the home sent its Chat state (protocol 1.4): nothing is
 *  drawn in its place where it did not. Its word is heard with the row. */
function markOf(chat: Chat | undefined): { lead?: ReactNode; heard: string } {
  const state = chat === undefined ? undefined : stateOf(chat);
  if (chat === undefined || state === undefined) return { heard: "" };
  const word = stateSaid(chat);
  return {
    lead: (
      <RowLead>
        <ChatMark state={state} word={word} />
      </RowLead>
    ),
    heard: `. ${word}`,
  };
}

const NONE: readonly Finished[] = [];

/** The chat an ask is from: by its id where the home sends it, else by its number. */
const askerOf = (ask: Ask, chats: readonly Chat[]): Chat | undefined =>
  ask.ask_chat === undefined
    ? chatOf(ask, chats)
    : chats.find((chat) => chat.chat === ask.ask_chat);

/** What a stuck or failed chat's row says where the home sent no line of it. */
const SEE_WHY = "Open the chat to see why.";

const SEE_WHAT_IT_DID = "Open the chat to see what it did.";

/** What a finished chat's row says under its name. */
function finishedSaid(one: Finished, last: LastSaid | undefined, reached: boolean): string {
  if (last?.is === "said") return last.text;
  // The snapshot's own first line may be an earlier turn's.
  if (last?.is === "silent") return SEE_WHAT_IT_DID;
  // The snapshot's own first line, where it came with one, stands in for any other answer.
  if (one.says !== undefined) return oneLine(one.says);
  if (last === undefined)
    return reached ? "Reading what it said…" : "What it said shows when your computer is reached.";
  if (last.is === "withheld") return NOT_MASKED_SAID;
  if (last.is === "nothing") return SEE_WHAT_IT_DID;
  return "What it said couldn't be read. Open the chat to read it.";
}

/** Holds a row's words, and says whether they are in sight. */
function InSight({
  chat,
  sight,
  children,
}: {
  chat: string;
  sight: (chat: string, isIn: boolean) => void;
  children: ReactNode;
}) {
  const holds = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const element = holds.current;
    if (element === null) return;
    const watch = new IntersectionObserver((seen) =>
      sight(chat, seen.at(-1)?.isIntersecting ?? false),
    );
    watch.observe(element);
    return () => {
      watch.disconnect();
      sight(chat, false);
    };
  }, [chat, sight]);
  return <span ref={holds}>{children}</span>;
}

/** **How long to snooze an ask**, asked in a sheet: Cancel snoozes nothing. */
function SnoozeSheet({
  ask,
  onSnooze,
  onClose,
}: {
  ask: Ask;
  onSnooze: (until: number) => void;
  onClose: () => void;
}) {
  const answer = (chosen: Exclude<SnoozeFor, "new-ask">) => () => {
    const until = snoozeUntil(chosen, new Date(clockNow()));
    if (until !== null) onSnooze(until);
    onClose();
  };
  return (
    <Dialog
      size="sheet"
      title={`Snooze ${askerSaid(ask)}?`}
      description="It comes back when its chat asks something new, or at the time you choose if that comes first."
      onClose={onClose}
      alternative={{ children: "Until tomorrow", onPress: answer("tomorrow") }}
      main={{ children: "For 1 hour", onPress: answer("hour") }}
    />
  );
}

/** **Why a mark was not made.** Its words are chosen as it is first drawn, by whether the computer
 *  was reached then, and stay whatever the link does next. */
function MarkNotMade({
  outcome,
  reached,
  onDismiss,
}: {
  outcome: NotMarked;
  reached: boolean;
  onDismiss: () => void;
}) {
  const [said] = useState(() => markFailed(outcome, reached));
  return (
    <Notice cause="phone-mark" tone="trouble" onDismiss={onDismiss}>
      {said}
    </Notice>
  );
}

export function PhoneInbox({
  shown,
  asks: { waiting, snoozed },
  conversation,
  act,
  ways,
  heading,
  end,
  standing,
  question,
  onAsk,
  onChat,
}: {
  shown: Shown;
  /** Its asks, told apart by their marks. */
  asks: ByMark;
  /** Reads a chat's conversation, for what a finished one said last. */
  conversation: Home["conversation"];
  /** Sends a mark. */
  act: Home["act"];
  /** What gets this phone approving again. */
  ways?: ApprovalWays;
  /** Its heading, which takes the keyboard where the row that was left is gone. */
  heading?: (element: HTMLHeadingElement | null) => void;
  /** What stands at the bar's end: the computer button. */
  end?: ReactNode;
  /** What stands under the title: the computer's reach, Quiet and away (`Standing`). */
  standing?: ReactNode;
  /** What this phone asks for itself, under that (`UsageDataQuestion`). */
  question?: ReactNode;
  onAsk: (ask: string) => void;
  onChat: (chat: string) => void;
}) {
  const { snapshot } = shown;
  const trouble = useMemo(() => stuckOrFailed(snapshot), [snapshot]);
  const finished = useMemo(
    () =>
      (snapshot.finished ?? NONE).filter((one) => !trouble.some((chat) => chat.chat === one.chat)),
    [snapshot, trouble],
  );
  const { saidBy, sight } = useLastSaid(finished, conversation, shown.reached, shown.forgotten);
  const [snoozing, setSnoozing] = useState<Ask>();
  const marks = useMarks(act, shown);
  /** The marks a row offers: none while one of its ask is on its way, or can't be made. */
  const actionsOf = (ask: Ask, onlySnooze: boolean): RowAction[] | undefined => {
    if (!shown.reached || marks.isMarking(ask)) return undefined;
    const snooze: RowAction = {
      id: "snooze",
      label: "Snooze…",
      icon: <AlarmClock aria-hidden />,
      swipe: "start",
      onAction: () => setSnoozing(ask),
    };
    if (onlySnooze) return [snooze];
    const see: RowAction = {
      id: "seen",
      label: "Mark seen",
      icon: <Eye aria-hidden />,
      swipe: "end",
      onAction: () => marks.mark(ask, { seen: {} }),
    };
    return [see, snooze];
  };
  /** An ask's row. `back` says when a snoozed one comes back. */
  const askRow = (ask: Ask, back?: string) => {
    const asker = askerSaid(ask);
    const says = oneLine(ask.says.replace(/\s*\n\s*/g, " "));
    const chatMark = markOf(askerOf(ask, snapshot.chats));
    const risk = ask.risk === undefined ? "" : ". High risk";
    const seen = back === undefined && isSeen(ask, snapshot);
    const marked = back === undefined ? (seen ? ". Seen" : "") : `. ${back}`;
    return (
      <ListRow
        key={ask.ask}
        id={ask.ask}
        textValue={`${asker}: ${says}${risk}${marked}${chatMark.heard}`}
        menuActions={actionsOf(ask, seen || back !== undefined)}
      >
        {chatMark.lead}
        <RowLabel>{asker}</RowLabel>
        {ask.since !== undefined && <RowTrail>{ago(ask.since, snapshot.now)}</RowTrail>}
        <RowBelow clamp={2}>
          {seen && (
            <span className="phone-below-badge">
              <Badge>Seen</Badge>
            </span>
          )}
          {ask.risk !== undefined && (
            <span className="phone-below-badge">
              <Badge variant="waiting">High risk</Badge>
            </span>
          )}
          {back === undefined ? says : `${back}. ${says}`}
        </RowBelow>
      </ListRow>
    );
  };
  const kept = shown.answers ?? [];
  const named = (id: string) => snapshot.chats.find((chat) => chat.chat === id);
  return (
    <PhonePage title="Inbox" large heading={heading} end={end}>
      {standing}
      {question}
      {hasKeyStep(shown.approval) && (
        <Card as="section" aria-label="This phone's approvals">
          <KeyStep approval={shown.approval} ways={ways} />
        </Card>
      )}
      <ReadsOnly approval={shown.approval} ways={ways} />
      {marks.isLate && (
        <Notice cause="phone-mark-late" onDismiss={marks.dismissLate}>
          {MARK_LATE}
        </Notice>
      )}
      {marks.failed !== undefined && (
        <MarkNotMade
          key={marks.failed.n}
          outcome={marks.failed.outcome}
          reached={shown.reached}
          onDismiss={marks.dismissFailed}
        />
      )}
      {snoozing !== undefined && (
        <SnoozeSheet
          ask={snoozing}
          onSnooze={(until) => marks.mark(snoozing, { snoozed: { until } })}
          onClose={() => setSnoozing(undefined)}
        />
      )}
      {waiting.length === 0 && trouble.length === 0 && finished.length === 0 && (
        <EmptyState
          variant="panel"
          headline={snoozed.length > 0 ? "Nothing else waits for you" : "Nothing waits for you"}
          body={
            snoozed.length > 0
              ? "What you snoozed is listed below. It comes back at its time, or when its chat asks something new."
              : "When a chat asks you something or finishes, it shows here."
          }
        />
      )}
      {waiting.length > 0 && (
        <section aria-labelledby="phone-waiting">
          <h2 className="phone-section ui-text-label">
            <span id="phone-waiting">Waiting for you</span>
            <Count variant="waiting" said={waitingSaid(waiting.length)}>
              {waiting.length}
            </Count>
          </h2>
          <List aria-labelledby="phone-waiting" size="touch" onAction={(key) => onAsk(String(key))}>
            {waiting.map((ask) => askRow(ask))}
          </List>
        </section>
      )}
      {trouble.length > 0 && (
        <section aria-labelledby="phone-trouble">
          <h2 id="phone-trouble" className="phone-section ui-text-label">
            Stuck or failed
          </h2>
          <List
            aria-labelledby="phone-trouble"
            size="touch"
            onAction={(key) => onChat(String(key))}
          >
            {trouble.map((chat) => chatRow(chat, shown, { noLine: SEE_WHY }))}
          </List>
        </section>
      )}
      {finished.length > 0 && (
        <section aria-labelledby="phone-finished">
          <h2 id="phone-finished" className="phone-section ui-text-label">
            Finished
          </h2>
          <List
            aria-labelledby="phone-finished"
            size="touch"
            onAction={(key) => onChat(String(key))}
          >
            {finished.map((one) => {
              const chat = named(one.chat);
              const name = chat === undefined ? "A chat" : chatSaid(chat);
              const says = finishedSaid(one, saidBy(one), shown.reached);
              const mark = markOf(chat);
              return (
                <ListRow key={one.chat} id={one.chat} textValue={`${name}: ${says}${mark.heard}`}>
                  {mark.lead}
                  <RowLabel>{name}</RowLabel>
                  <RowTrail>{ago(one.at, snapshot.now)}</RowTrail>
                  <RowBelow clamp={2}>
                    <InSight chat={one.chat} sight={sight}>
                      {says}
                    </InSight>
                  </RowBelow>
                </ListRow>
              );
            })}
          </List>
        </section>
      )}
      {snoozed.length > 0 && (
        <section aria-labelledby="phone-snoozed">
          <h2 id="phone-snoozed" className="phone-section ui-text-label">
            Snoozed
          </h2>
          <List aria-labelledby="phone-snoozed" size="touch" onAction={(key) => onAsk(String(key))}>
            {snoozed.map(({ ask, until }) =>
              askRow(
                ask,
                until === undefined
                  ? "Snoozed until its chat asks again"
                  : `Snoozed until ${backAtSaid(until, new Date(clockNow()))}`,
              ),
            )}
          </List>
        </section>
      )}
      {kept.length > 0 && (
        <section aria-labelledby="phone-kept" className="phone-kept">
          <h2 id="phone-kept" className="phone-section ui-text-label">
            Answers sent later
          </h2>
          {kept.map((one) => (
            <div key={one.action} role="group" aria-label={`${one.label}: ${one.says}`}>
              <p className="ui-text-strong">{`${one.label}: ${one.says}`}</p>
              <p role="status" className="ui-text-secondary">
                {keptSaid(one, shown.reached)}
              </p>
            </div>
          ))}
        </section>
      )}
    </PhonePage>
  );
}
