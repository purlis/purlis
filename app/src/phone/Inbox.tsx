// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Inbox tab** (#9763, #10099): what waits for the person first, then the finished
 * work they have not looked at. Every row opens something; **none answers**, so an Allow is only
 * ever on the ask's own card, under its whole words. How many asks wait is counted on the tab
 * bar's Inbox and over the list.
 *
 * **The answers this phone keeps for a day are listed last** (#9765): each Deny made without
 * signal, waiting to be sent or with what it came to, so one sent after its ask has gone is still
 * told, for example that the ask was already answered on the computer.
 */
import type { ReactNode } from "react";
import { Badge, Count } from "../ui/badge/Badge";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { stateOf, stateSaid } from "./grouped";
import { chatOf, inOrder, type Ask, type Chat, type Shown } from "./home";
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

/** The chat an ask is from: by its id where the home sends it, else by its number. */
const askerOf = (ask: Ask, chats: readonly Chat[]): Chat | undefined =>
  ask.ask_chat === undefined
    ? chatOf(ask, chats)
    : chats.find((chat) => chat.chat === ask.ask_chat);

export function PhoneInbox({
  shown,
  heading,
  end,
  standing,
  onAsk,
  onChat,
}: {
  shown: Shown;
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
  const finished = snapshot.finished ?? [];
  const asks = inOrder(snapshot.asks);
  const kept = shown.answers ?? [];
  const named = (id: string) => snapshot.chats.find((chat) => chat.chat === id);
  return (
    <PhonePage title="Inbox" large heading={heading} end={end}>
      {standing}
      {asks.length === 0 && finished.length === 0 && (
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
              const says = one.says === undefined ? NOT_MASKED_SAID : oneLine(one.says);
              const mark = markOf(chat);
              return (
                <ListRow key={one.chat} id={one.chat} textValue={`${name}: ${says}${mark.heard}`}>
                  {mark.lead}
                  <RowLabel>{name}</RowLabel>
                  <RowTrail>{ago(one.at, snapshot.now)}</RowTrail>
                  <RowBelow clamp={2}>{says}</RowBelow>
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
