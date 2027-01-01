// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat's conversation, drawn on a phone** (#9917, #10104; the phone design's "A chat"): what
 * you, the chat and purlis said, the commands it ran, its asks and its tasks, newest at the
 * bottom, and the message each turn ended on.
 *
 * - **It opens at its newest and follows what comes**, as a messaging app does, until you scroll
 *   up; older messages read above, and a conversation the computer sends again whole, leave what you
 *   are reading where it was.
 * - **Every word is the home's, masked before it was sent.** An entry the home could not mask says
 *   so in its place, and one of a kind this phone does not know is left out.
 * - **It draws, and does nothing else**: an ask is answered on its own screen, and a task opens as
 *   the chat it is.
 */
import { useEffect, useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";
import { ChevronRight, CornerLeftUp, SquareTerminal } from "lucide-react";
import { ChatText } from "../ChatText";
import { Button } from "../ui/button/Button";
import { Card, CardTitle } from "../ui/card/Card";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { stateOf, stateSaid } from "./grouped";
import type { Ask, Chat, Entry, EntryKind, Shown } from "./home";
import { BeingRead, MAY_HOLD_A_SECRET, NotAnswered, NotShownYet, OnTheComputer } from "./Reading";
import { ago, chatSaid, oneLine, whole } from "./said";
import type { NotRead, Stream, Talk } from "./talk";

/** The word an ask ends on that stopped waiting with no answer. */
const NO_LONGER_WAITS = "no longer waiting";

/** How a task ended, in the window's words: a word this phone does not know is "Ended". */
const TASK_ENDED: Readonly<Record<string, string>> = {
  done: "Done",
  blocked: "Blocked",
  failed: "Failed",
  cancelled: "Cancelled",
  reported: "Reported",
  closed: "Closed",
};

const olderSaid: Record<NotRead, string> = {
  failed: "Earlier messages couldn't be read: your computer didn't answer. Try again.",
  withheld: "Earlier messages can't be shown on a phone. Open the chat on your computer.",
  ended:
    "Earlier messages can't be read now that this chat has ended. Open it on your computer to read them.",
};

const newerSaid: Record<NotRead | "over", string> = {
  over: "This chat has ended.",
  failed: "Newer messages couldn't be read: your computer didn't answer.",
  withheld: "Newer messages can't be shown on a phone. Open the chat on your computer.",
  ended:
    "This chat has ended, so its newest messages may be missing here. Open it on your computer to read them.",
};

/** How long ago an entry was, as its line says it. */
function when(at: number, now: number): string {
  const said = ago(at, now);
  return said === undefined || said === "now" ? "just now" : `${said} ago`;
}

/** What draws an entry: how it stands in the column, and what it holds. */
interface Drawn {
  by: "you" | "chat" | "purlis" | "ran" | "part";
  holds: ReactNode;
}

interface Around {
  chat: Chat;
  shown: Shown;
  onChat: (chat: string) => void;
  onAsk: (ask: Ask) => void;
}

/** Your own words, in a bubble at the end. */
const yours = (text: string, said: string): Drawn => ({
  by: "you",
  holds: (
    <>
      <div className="phone-bubble ui-text-body">{whole(text)}</div>
      <p className="ui-text-meta">{said}</p>
    </>
  ),
});

/** Someone else's words, under who said them. */
const theirs = (by: "chat" | "purlis", who: string, at: string, text: string): Drawn => ({
  by,
  holds: (
    <>
      <p className="ui-text-meta">
        <span className="ui-text-strong">{who}</span>
        {` · ${at}`}
      </p>
      <ChatText text={whole(text)} whole />
    </>
  ),
});

/** What happened, and one line about it: an ask's answer, a task's end, an entry not shown. */
const note = (title: string, about: string): Drawn => ({
  by: "part",
  holds: (
    <>
      <p className="ui-text-body ui-text-strong">{title}</p>
      <p className="ui-text-secondary">{about}</p>
    </>
  ),
});

function askDrawn(
  { ask: id, title, outcome }: Extract<EntryKind, { ask: object }>["ask"],
  { chat, shown, onAsk }: Around,
): Drawn {
  const waits = shown.snapshot.asks.find((one) => one.ask === id && one.project === chat.project);
  const said =
    outcome === undefined
      ? "Waits for you"
      : outcome === NO_LONGER_WAITS
        ? "No longer waiting"
        : `Answered: ${oneLine(outcome)}`;
  if (outcome !== undefined) return note(said, oneLine(title));
  return {
    by: "part",
    holds: (
      <Card variant="ask" className="phone-card">
        <CardTitle>{said}</CardTitle>
        <p className="ui-text-body">{oneLine(title)}</p>
        {waits === undefined ? (
          <p className="ui-text-secondary">Answer it on your computer.</p>
        ) : (
          <Button size="touch" variant="primary" onPress={() => onAsk(waits)}>
            Answer
          </Button>
        )}
      </Card>
    ),
  };
}

function taskDrawn(
  { chat: number, name, ended }: Extract<EntryKind, { task: object }>["task"],
  { chat, shown, onChat }: Around,
): Drawn {
  const task = shown.snapshot.chats.find(
    (one) => one.project === chat.project && one.number === number,
  );
  const called = name === "" ? (task === undefined ? "A task" : chatSaid(task)) : oneLine(name);
  const word =
    ended !== undefined
      ? (TASK_ENDED[ended.outcome] ?? "Ended")
      : task === undefined
        ? undefined
        : stateSaid(task);
  const says = ended?.says === undefined ? "Task it started" : oneLine(ended.says);
  if (task === undefined) return note(word === undefined ? called : `${called} · ${word}`, says);
  const state = stateOf(task);
  return {
    by: "part",
    holds: (
      <List aria-label="Task it started" size="touch" onAction={() => onChat(task.chat)}>
        <ListRow
          id={task.chat}
          textValue={`Task: ${called}${word === undefined ? "" : `, ${word}`}. ${says}`}
        >
          {state !== undefined && (
            <RowLead>
              <ChatMark state={state} />
            </RowLead>
          )}
          <RowLabel>{called}</RowLabel>
          <RowTrail>{word}</RowTrail>
          <RowBelow clamp={2}>{says}</RowBelow>
        </ListRow>
      </List>
    ),
  };
}

/** What draws an entry, or nothing for one of a kind this phone does not know. */
function drawn({ at, kind }: Entry, around: Around): Drawn | undefined {
  const { chat, shown } = around;
  const said = when(at, shown.snapshot.now);
  if ("asked" in kind) return yours(kind.asked.text, `You · ${said}`);
  if ("sent" in kind) {
    const { text, by, state } = kind.sent;
    const waits = state === "waiting" ? " · waits for the chat" : "";
    if (by === "phone") return yours(text, waits === "" ? `You · ${said}` : `Sent ${said}${waits}`);
    // Who a later home names is not known here, and the message is still drawn (ADR 0139 §1).
    return theirs("purlis", by === "purlis" ? "purlis" : "Sent", `${said}${waits}`, text);
  }
  if ("answered" in kind)
    return theirs(
      "chat",
      chat.persona === undefined ? "Chat" : oneLine(chat.persona),
      said,
      kind.answered.text,
    );
  if ("ran" in kind) {
    const { line, exit, failed } = kind.ran;
    return {
      by: "ran",
      holds: (
        <>
          <SquareTerminal aria-hidden size={14} />
          <code className="ui-text-secondary ui-text-code">{oneLine(line)}</code>
          {failed && (
            <span className="ui-text-meta">
              {exit === undefined ? "Failed" : `Failed, exit ${exit}`}
            </span>
          )}
        </>
      ),
    };
  }
  if ("ask" in kind) return askDrawn(kind.ask, around);
  if ("task" in kind) return taskDrawn(kind.task, around);
  if ("withheld" in kind)
    return note(
      "Not shown on a phone",
      `${MAY_HOLD_A_SECRET} Open the chat on your computer to read it.`,
    );
  return undefined;
}

const rowsOf = (list: HTMLElement | null) => [
  ...(list?.querySelectorAll<HTMLElement>("[data-entry]") ?? []),
];
/** How far below the top of `panel` the row stands. */
const topIn = (panel: HTMLElement, row: HTMLElement) =>
  row.getBoundingClientRect().top - panel.getBoundingClientRect().top;

/** How near its end, in px, a conversation is still at its newest. */
const AT_THE_END = 40;

/** Where a conversation stands: its oldest entry, how far it is scrolled, and where the last entry
 *  drawn ends in the window, which what comes above or under it is measured against. While it
 *  `isSought`, an entry that stood `below` the top of the view is waited for. */
interface Place {
  first: number;
  top: number;
  last?: { entry: string; end: number };
  atEnd: boolean;
  below: number;
  isSought: boolean;
}

function lastDrawn(list: HTMLElement | null): Place["last"] {
  const last = list?.querySelector<HTMLElement>(".phone-messages > li:last-child");
  const entry = last?.dataset.entry;
  if (last == null || entry === undefined) return undefined;
  return { entry, end: last.getBoundingClientRect().bottom };
}

/**
 * **Where the conversation stands as it grows.** At its newest, it stays there, whatever is said,
 * however tall the composer grows. Scrolled up, it stays where it is: what older messages add
 * above, or a newest page in place of what was kept takes away there, is made up for by hand,
 * since WebKit does not. Sent again whole, it comes back to the entry that was at the top of the
 * view, which `topRef` names as the new start comes and `backTo` names until it is drawn.
 */
function useItsPlace(
  entries: readonly Entry[] | undefined,
  backTo: number | undefined,
  topRef: RefObject<Stream["top"] | undefined>,
) {
  const list = useRef<HTMLDivElement>(null);
  const place = useRef<Place>({ first: 0, top: 0, atEnd: true, below: 0, isSought: false });
  const first = entries?.[0]?.id ?? 0;
  const newest = entries?.at(-1);
  // A message you sent takes you to it, wherever you were reading.
  const sent =
    newest !== undefined && "sent" in newest.kind && newest.kind.sent.by === "phone"
      ? newest.id
      : 0;
  useLayoutEffect(() => {
    if (sent !== 0) place.current.atEnd = true;
  }, [sent]);
  useLayoutEffect(() => {
    const panel = list.current?.closest<HTMLElement>('[role="tabpanel"]');
    if (panel == null) return;
    const was = place.current;
    const isHeld = first !== 0 && backTo !== undefined && first <= backTo;
    // Until the entry is held, no scroll moves the place: the shorter list makes its own.
    was.isSought = backTo !== undefined && !isHeld;
    if (was.isSought) return;
    const back = isHeld
      ? rowsOf(list.current).find((row) => Number(row.dataset.entry) >= backTo)
      : undefined;
    if (was.atEnd) panel.scrollTop = panel.scrollHeight;
    else if (back !== undefined) panel.scrollTop += topIn(panel, back) - was.below;
    else if (first !== was.first && was.last !== undefined) {
      const { entry, end } = was.last;
      const now = list.current?.querySelector(`[data-entry="${entry}"]`)?.getBoundingClientRect();
      if (now !== undefined) panel.scrollTop += now.bottom - end;
    }
    was.first = first;
    was.last = lastDrawn(list.current);
  }, [entries, first, backTo]);
  useEffect(() => {
    topRef.current = () => {
      const panel = list.current?.closest<HTMLElement>('[role="tabpanel"]');
      if (panel == null || place.current.atEnd) return undefined;
      const row = rowsOf(list.current).find(
        (one) => topIn(panel, one) + one.getBoundingClientRect().height > 0,
      );
      if (row === undefined) return undefined;
      place.current.below = topIn(panel, row);
      return Number(row.dataset.entry);
    };
    return () => {
      topRef.current = undefined;
    };
  }, [topRef]);
  const isDrawn = entries !== undefined;
  useEffect(() => {
    const panel = list.current?.closest<HTMLElement>('[role="tabpanel"]');
    if (!isDrawn || panel == null) return;
    const scrolled = () => {
      const was = place.current;
      if (was.isSought) return;
      const { scrollHeight, scrollTop, clientHeight } = panel;
      const isUp = scrollTop < was.top;
      was.top = scrollTop;
      // Only going up leaves the end: what is drawn late (a task's row) moves the end away, and
      // the scroll to where it was is heard after it.
      was.atEnd = scrollHeight - scrollTop - clientHeight <= AT_THE_END || (was.atEnd && !isUp);
      // At the end nothing is measured against it.
      if (!was.atEnd) was.last = lastDrawn(list.current);
    };
    const sized = new ResizeObserver(() => {
      if (place.current.atEnd) panel.scrollTop = panel.scrollHeight;
    });
    panel.addEventListener("scroll", scrolled, { passive: true });
    // The panel, as the composer grows, and what it holds, as its rows are drawn.
    sized.observe(panel);
    if (list.current !== null) sized.observe(list.current);
    return () => {
      panel.removeEventListener("scroll", scrolled);
      sized.disconnect();
    };
  }, [isDrawn]);
  return list;
}

/** What the chat is, said once at its start, and the chat that started it. */
function About({ chat, shown, onChat }: Around) {
  const { chats } = shown.snapshot;
  const tasks = chats.filter((one) => one.parent === chat.chat).length;
  const said = [
    chat.kind === "task" ? "Task" : "Chat",
    chat.persona === undefined ? undefined : oneLine(chat.persona),
    chat.harness === undefined ? undefined : oneLine(chat.harness),
    tasks === 0 ? undefined : tasks === 1 ? "started 1 task" : `started ${tasks} tasks`,
  ].filter((part) => part !== undefined);
  const starter = chats.find((one) => one.chat === chat.parent);
  return (
    <>
      <p className="phone-about ui-text-meta">{said.join(" · ")}</p>
      {starter !== undefined && (
        <List aria-label="Started by" size="touch" onAction={() => onChat(starter.chat)}>
          <ListRow id={starter.chat} textValue={`Started by ${chatSaid(starter)}`}>
            <RowLead>
              <CornerLeftUp aria-hidden size={18} />
            </RowLead>
            <RowLabel>{`Started by ${chatSaid(starter)}`}</RowLabel>
            <RowTrail>
              <ChevronRight aria-hidden size={18} />
            </RowTrail>
          </ListRow>
        </List>
      )}
    </>
  );
}

export function Conversation({
  talk,
  topRef,
  onOlder,
  onAgain,
  ...around
}: Around & {
  talk: Talk;
  /** Told which entry the person has scrolled back to, by what it holds while this is drawn. */
  topRef: RefObject<Stream["top"] | undefined>;
  onOlder: () => void;
  onAgain: () => void;
}) {
  const has = talk.is === "shown" ? talk : undefined;
  const list = useItsPlace(has?.entries, has?.place, topRef);
  const { shown } = around;
  if (talk.is === "reading") return <BeingRead what="conversation" />;
  if (talk.is === "failed") return <NotAnswered what="conversation" onAgain={onAgain} />;
  if (talk.is === "ended")
    return (
      <EmptyState
        role="status"
        variant="panel"
        headline="This chat has ended"
        body="A phone can read a chat only while it runs. Open it on your computer to read it."
      />
    );
  if (talk.is === "withheld" && talk.waits)
    return <NotShownYet what="conversation" onAgain={onAgain} />;
  if (talk.is === "withheld") return <OnTheComputer what="conversation" tooLarge={talk.tooLarge} />;
  const { entries, earlier, fromStart, older, newer, isBehind } = talk;
  const olderNotRead = older === "reading" ? undefined : older;
  return (
    <div ref={list} className="phone-talk">
      {earlier !== undefined ? (
        <Button
          size="touch"
          pending={older === "reading"}
          pendingSays="Reading earlier messages…"
          unavailable={older === "ended"}
          onPress={onOlder}
        >
          Show earlier messages
        </Button>
      ) : fromStart ? (
        <About {...around} />
      ) : (
        <p className="phone-about ui-text-meta">
          Your computer keeps no earlier messages for a phone. Open the chat there to read them.
        </p>
      )}
      <p role="status" className="phone-line ui-text-secondary">
        {olderNotRead !== undefined && olderSaid[olderNotRead]}
      </p>
      {entries.length === 0 ? (
        <EmptyState
          variant="panel"
          headline="Nothing to show yet"
          body="What this chat says and does shows here."
        />
      ) : (
        <ol className="phone-messages" aria-label="Messages">
          {entries.map((entry) => {
            const one = drawn(entry, around);
            return (
              one !== undefined && (
                <li key={entry.id} data-entry={entry.id} data-by={one.by}>
                  {one.holds}
                </li>
              )
            );
          })}
        </ol>
      )}
      <p role="status" className="phone-line ui-text-secondary">
        {!shown.reached
          ? "Your computer can't be reached. This is the chat as it last was."
          : isBehind
            ? "Reading newer messages…"
            : newer !== undefined && newerSaid[newer]}
      </p>
    </div>
  );
}
