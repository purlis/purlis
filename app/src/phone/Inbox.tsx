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
 * **The answers this phone keeps for a day are listed last** (#9765): each Deny made without
 * signal, waiting to be sent or with what it came to, so one sent after its ask has gone is still
 * told, for example that the ask was already answered on the computer.
 */
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import { Badge, Count } from "../ui/badge/Badge";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { chatRow } from "./Chats";
import { stateOf, stateSaid, stuckOrFailed } from "./grouped";
import { chatOf, inOrder, type Ask, type Chat, type Finished, type Home, type Shown } from "./home";
import { useLastSaid, type LastSaid } from "./lastSaid";
import { PhonePage } from "./Page";
import { NOT_MASKED_SAID, ago, askerSaid, chatSaid, keptSaid, oneLine } from "./said";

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

export function PhoneInbox({
  shown,
  conversation,
  heading,
  end,
  standing,
  onAsk,
  onChat,
}: {
  shown: Shown;
  /** Reads a chat's conversation, for what a finished one said last. */
  conversation: Home["conversation"];
  /** Its heading, which takes the keyboard where the row that was left is gone. */
  heading?: (element: HTMLHeadingElement | null) => void;
  /** What stands at the bar's end: the computer button. */
  end?: ReactNode;
  /** What stands under the title: the computer's reach, Quiet and away (`Standing`). */
  standing?: ReactNode;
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
  const { saidBy, sight } = useLastSaid(finished, conversation, shown.reached);
  const asks = inOrder(snapshot.asks);
  const kept = shown.answers ?? [];
  const named = (id: string) => snapshot.chats.find((chat) => chat.chat === id);
  return (
    <PhonePage title="Inbox" large heading={heading} end={end}>
      {standing}
      {asks.length === 0 && trouble.length === 0 && finished.length === 0 && (
        <EmptyState
          variant="panel"
          headline="Nothing waits for you"
          body="When a chat asks you something or finishes, it shows here."
        />
      )}
      {asks.length > 0 && (
        <section aria-labelledby="phone-waiting">
          <h2 className="phone-section ui-text-label">
            <span id="phone-waiting">Waiting for you</span>
            <Count variant="waiting" said={waitingSaid(asks.length)}>
              {asks.length}
            </Count>
          </h2>
          <List aria-labelledby="phone-waiting" size="touch" onAction={(key) => onAsk(String(key))}>
            {asks.map((ask) => {
              const asker = askerSaid(ask);
              const says = oneLine(ask.says.replace(/\s*\n\s*/g, " "));
              const mark = markOf(askerOf(ask, snapshot.chats));
              const risk = ask.risk === undefined ? "" : ". High risk";
              return (
                <ListRow
                  key={ask.ask}
                  id={ask.ask}
                  textValue={`${asker}: ${says}${risk}${mark.heard}`}
                >
                  {mark.lead}
                  <RowLabel>{asker}</RowLabel>
                  {ask.since !== undefined && <RowTrail>{ago(ask.since, snapshot.now)}</RowTrail>}
                  <RowBelow clamp={2}>
                    {ask.risk !== undefined && (
                      <span className="phone-below-badge">
                        <Badge variant="waiting">High risk</Badge>
                      </span>
                    )}
                    {says}
                  </RowBelow>
                </ListRow>
              );
            })}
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
