// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The demo inbox at phone width** (#9761): enough of a phone's first screen to say whether the
 * window's families work inside a web view on a phone. The real layout is #9763's, the demo #9773's.
 */
import { useState } from "react";
import { Badge, Count } from "../../app/src/ui/badge/Badge";
import { Button } from "../../app/src/ui/button/Button";
import { Card, CardTitle } from "../../app/src/ui/card/Card";
import { List, ListRow } from "../../app/src/ui/list/List";
import { RowDescription, RowLabel, RowTrail } from "../../app/src/ui/list/Row";
import type { Probe } from "./bridge";
import type { Ask, Snapshot } from "./sample";

const ago = (seconds: number): string =>
  seconds < 3_600 ? `${Math.round(seconds / 60)} min` : `${Math.round(seconds / 3_600)} h`;

function AskCard({
  ask,
  now,
  answer,
}: {
  ask: Ask;
  now: number;
  answer: (choice: string) => void;
}) {
  return (
    <Card as="li" variant="ask" className="phone-ask">
      <CardTitle as="h3">{`${ask.project} · ${(ask.chain ?? []).join(" › ")}`}</CardTitle>
      <p className="phone-says">{ask.says}</p>
      <p className="phone-facts">
        {[
          `Chat ${ask.chat}`,
          ...(ask.since === undefined ? [] : [`waiting ${ago(now - ask.since)}`]),
          ...(ask.risk === undefined ? [] : [ask.risk]),
        ].join(" · ")}
      </p>
      {ask.answer_on_your_computer === true ? (
        <p className="phone-facts">Answer on your computer</p>
      ) : (
        <div className="phone-answers">
          {(ask.choices ?? []).map((choice) => (
            <Button
              key={choice.id}
              className="phone-target"
              variant={choice.allows ? "grants" : "secondary"}
              onPress={() => answer(choice.label)}
            >
              {choice.label}
            </Button>
          ))}
        </div>
      )}
    </Card>
  );
}

/** What the native half said, so a person running the trial reads it on the phone. */
function Native({ found, trouble }: { found?: Probe; trouble?: string }) {
  if (trouble !== undefined) return <p role="alert">The native half did not answer: {trouble}</p>;
  if (found === undefined) return <p>Asking the native half…</p>;
  return (
    <ul className="phone-native" data-testid="native">
      <li>Client protocol {found.protocol}, read by Rust</li>
      <li>
        {found.snapshot.read
          ? `Rust read the sample: ${found.snapshot.asks} asks, ${found.snapshot.chats} chats`
          : "Rust did not read the sample"}
      </li>
      <li>
        {found.key.verified && found.key.refusedChanged
          ? `Rust verified a signature by a key in the ${found.key.kept}`
          : `No verified signature: ${found.key.trouble ?? found.key.kept}`}
      </li>
    </ul>
  );
}

/**
 * A line with a value in it is written as one string: WebKit on iOS gives each text node an
 * element of its own, so `Chat {number}` is told as "Chat" and "60", apart.
 */
export function Inbox({
  snapshot,
  found,
  trouble,
}: {
  snapshot: Snapshot;
  found?: Probe;
  trouble?: string;
}) {
  const [answered, setAnswered] = useState<Record<string, string>>({});
  const [opened, setOpened] = useState<string>();
  const waiting = snapshot.asks.filter((ask) => !(ask.ask in answered));
  const last = Object.values(answered).at(-1);
  return (
    <main className="phone">
      <header className="phone-head">
        <h1>Inbox</h1>
        <Count variant="waiting">{waiting.length}</Count>
        <span className="phone-grow" />
        <Badge variant="accent">Sample data</Badge>
      </header>
      <div className="phone-scroll" data-testid="scroll">
        <p className="phone-facts" role="status">
          {last === undefined
            ? "This is a demo. Nothing here is sent anywhere."
            : `You pressed ${last}. This is a demo, so nothing was sent.`}
        </p>
        <h2>Waiting on you</h2>
        <ul className="phone-asks">
          {waiting.map((ask) => (
            <AskCard
              key={ask.ask}
              ask={ask}
              now={snapshot.now}
              answer={(choice) => setAnswered((was) => ({ ...was, [ask.ask]: choice }))}
            />
          ))}
        </ul>
        <h2>On this phone</h2>
        <Native found={found} trouble={trouble} />
        <h2>Chats</h2>
        {opened !== undefined && <p className="phone-facts">{`Opened chat ${opened}`}</p>}
        <List
          aria-label="Chats"
          items={snapshot.chats.map((chat) => ({ ...chat, id: chat.chat }))}
          onAction={(key) => setOpened(String(key).slice(-2))}
        >
          {(chat) => (
            <ListRow id={chat.id} textValue={`Chat ${chat.number}`} className="phone-target">
              <RowLabel>{`Chat ${chat.number}`}</RowLabel>
              <RowDescription>{chat.project}</RowDescription>
              <RowTrail>{chat.state === "running" ? "Running" : "Ended"}</RowTrail>
            </ListRow>
          )}
        </List>
        <p className="phone-facts">That is every chat.</p>
      </div>
    </main>
  );
}
