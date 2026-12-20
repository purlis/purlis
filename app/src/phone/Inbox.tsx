// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Inbox** (#9763): what waits for the person first, with its count, then the
 * finished work they have not looked at, then the chats. Every row opens something; **none
 * answers**, so an Allow is only ever on the ask's own card, under its whole words.
 *
 * **The answers this phone keeps for a day are listed last** (#9765): each Deny made without
 * signal, waiting to be sent or with what it came to, so one sent after its ask has gone is still
 * told, for example that the ask was already answered on the computer.
 */
import type { Ref } from "react";
import { Badge, Count } from "../ui/badge/Badge";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowTrail } from "../ui/list/Row";
import { inOrder, type Shown } from "./home";
import {
  NOT_MASKED_SAID,
  ago,
  askerSaid,
  chatSaid,
  keptSaid,
  oneLine,
  projectSaid,
  standingSaid,
} from "./said";

const waitingSaid = (count: number) =>
  count === 1 ? "1 ask waits for you" : `${count} asks wait for you`;

export function PhoneInbox({
  shown,
  heading,
  onAsk,
  onChat,
}: {
  shown: Shown;
  /** Its heading, which takes the keyboard where the row that was left is gone. */
  heading?: Ref<HTMLHeadingElement>;
  onAsk: (ask: string) => void;
  onChat: (chat: string) => void;
}) {
  const { snapshot } = shown;
  const finished = snapshot.finished ?? [];
  const asks = inOrder(snapshot.asks);
  const standing = standingSaid(shown);
  const kept = shown.answers ?? [];
  const named = (id: string) => snapshot.chats.find((chat) => chat.chat === id);
  return (
    <section className="phone-page" aria-labelledby="phone-inbox">
      <header className="phone-head">
        <h1 id="phone-inbox" ref={heading} tabIndex={-1} className="ui-text-title">
          Inbox
        </h1>
        {asks.length > 0 && (
          <Count variant="waiting" said={waitingSaid(asks.length)}>
            {asks.length}
          </Count>
        )}
      </header>
      <div className="phone-scroll">
        <div role="status" className="phone-standing">
          {standing.map((line) => (
            <p key={line} className="ui-text-secondary">
              {line}
            </p>
          ))}
        </div>
        {asks.length === 0 ? (
          <EmptyState variant="panel" headline="Nothing waits for you" />
        ) : (
          <section aria-labelledby="phone-waiting">
            <h2 id="phone-waiting" className="ui-text-heading">
              Waiting for you
            </h2>
            <List
              aria-labelledby="phone-waiting"
              size="touch"
              onAction={(key) => onAsk(String(key))}
            >
              {asks.map((ask) => {
                const asker = askerSaid(ask);
                const says = oneLine(ask.says.replace(/\s*\n\s*/g, " "));
                return (
                  <ListRow
                    key={ask.ask}
                    id={ask.ask}
                    textValue={`${asker}: ${says}${ask.risk === undefined ? "" : ". High risk"}`}
                  >
                    <RowLabel>{asker}</RowLabel>
                    <RowTrail>
                      {ask.risk !== undefined && <Badge variant="waiting">High risk</Badge>}
                      {ask.since !== undefined && <span>{ago(ask.since, snapshot.now)}</span>}
                    </RowTrail>
                    <RowBelow clamp={2}>{says}</RowBelow>
                  </ListRow>
                );
              })}
            </List>
          </section>
        )}
        {finished.length > 0 && (
          <section aria-labelledby="phone-finished">
            <h2 id="phone-finished" className="ui-text-heading">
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
                return (
                  <ListRow key={one.chat} id={one.chat} textValue={`${name}: ${says}`}>
                    <RowLabel>{name}</RowLabel>
                    <RowTrail>{ago(one.at, snapshot.now)}</RowTrail>
                    <RowBelow clamp={2}>{says}</RowBelow>
                  </ListRow>
                );
              })}
            </List>
          </section>
        )}
        {snapshot.chats.length > 0 && (
          <section aria-labelledby="phone-chats">
            <h2 id="phone-chats" className="ui-text-heading">
              Chats
            </h2>
            <List
              aria-labelledby="phone-chats"
              size="touch"
              onAction={(key) => onChat(String(key))}
            >
              {snapshot.chats.map((chat) => {
                const name = chatSaid(chat);
                const project = projectSaid(chat.project, shown);
                const state = chat.state === "running" ? "Running" : "Ended";
                return (
                  <ListRow
                    key={chat.chat}
                    id={chat.chat}
                    textValue={[name, project, state].filter(Boolean).join(", ")}
                  >
                    <RowLabel>{name}</RowLabel>
                    <RowTrail>{state}</RowTrail>
                    {project !== undefined && <RowBelow clamp={1}>{project}</RowBelow>}
                  </ListRow>
                );
              })}
            </List>
          </section>
        )}
        {kept.length > 0 && (
          <section aria-labelledby="phone-kept" className="phone-kept">
            <h2 id="phone-kept" className="ui-text-heading">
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
      </div>
    </section>
  );
}
