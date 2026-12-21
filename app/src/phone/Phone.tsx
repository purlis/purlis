// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone layout** (#9763, ADR 0134): the Inbox, and what is opened from it. At phone width
 * one screen shows at a time, with Back; where there is room for both, they stand side by side
 * (`phone.css`, by the layout's own width, so one interface serves both).
 *
 * It is drawn from what the home sends (`home.ts`) and reaches nothing else, so it runs on
 * sample data and on the link alike. Opening a screen puts the keyboard on its heading; going
 * back puts it on the row that opened it.
 */
import { useEffect, useRef, useState } from "react";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { AskPage } from "./AskPage";
import { ChangesPage, FilePage } from "./ChangesPage";
import { ChatPage } from "./ChatPage";
import {
  chatOf,
  keptFor,
  type Ask,
  type ChangedFile,
  type Home,
  type Shown,
  type Unlock,
} from "./home";
import { PhoneInbox } from "./Inbox";
import { PhonePage, type Back } from "./Page";
import { askerSaid, chatSaid, oneLine, projectSaid } from "./said";
import { ScreenPage } from "./ScreenPage";

/** One screen opened. */
type Place =
  | { at: "ask"; ask: Ask }
  | { at: "chat"; chat: string }
  | { at: "changes"; chat: string }
  | { at: "file"; file: ChangedFile }
  | { at: "screen"; chat: string };

/** An ask's card, which stays as it last stood once the home lets the ask go, so what came of
 *  an answer is still read. */
function AskAt({
  opened,
  shown,
  onChat,
  ...page
}: {
  opened: Ask;
  shown: Shown;
  back: Back;
  act: Home["act"];
  unlock: Unlock;
  settleMs?: number;
  onChat: (chat: string) => void;
}) {
  const { snapshot, reached } = shown;
  const live = snapshot.asks.find(
    (ask) => ask.ask === opened.ask && ask.project === opened.project,
  );
  const [last, setLast] = useState(opened);
  if (live !== undefined && live !== last) setLast(live);
  const ask = live ?? last;
  const chat = chatOf(ask, snapshot.chats);
  return (
    <AskPage
      {...page}
      ask={ask}
      now={snapshot.now}
      project={projectSaid(ask.project, shown)}
      reached={reached}
      gone={live === undefined}
      kept={keptFor(ask, shown.answers)}
      onChat={chat === undefined ? undefined : () => onChat(chat.chat)}
    />
  );
}

export function Phone({
  shown,
  home,
  unlock,
  settleMs,
}: {
  shown: Shown;
  home: Home;
  unlock: Unlock;
  /** How long an Allow waits after it is drawn: the window's own wait unless a test says. */
  settleMs?: number;
}) {
  const [places, setPlaces] = useState<readonly Place[]>([]);
  const heading = useRef<HTMLHeadingElement>(null);
  const inbox = useRef<HTMLDivElement>(null);
  const left = useRef<Element | null>(null);
  const place = places.at(-1);
  const isOpen = place !== undefined;

  // Back at the Inbox, the keyboard is where it was when the screen opened.
  const wasOpen = useRef(false);
  useEffect(() => {
    if (wasOpen.current && !isOpen) {
      const row = left.current;
      if (row instanceof HTMLElement && row.isConnected) row.focus();
      else heading.current?.focus();
    }
    wasOpen.current = isOpen;
  }, [isOpen]);

  const fromInbox = (to: Place) => {
    const on = document.activeElement;
    left.current = inbox.current?.contains(on) === true ? on : null;
    setPlaces([to]);
  };
  const open = (to: Place) => setPlaces((was) => [...was, to]);
  const { snapshot } = shown;
  const named = (id: string) => {
    const chat = snapshot.chats.find((one) => one.chat === id);
    return chat === undefined ? "A chat" : chatSaid(chat);
  };
  const titleOf = (one: Place): string => {
    if (one.at === "ask") return askerSaid(one.ask);
    if (one.at === "changes") return "What changed";
    if (one.at === "screen") return "Screen";
    return one.at === "file" ? oneLine(one.file.path) : named(one.chat);
  };
  const under = places.at(-2);
  const back: Back = {
    to: under === undefined ? "Inbox" : titleOf(under),
    go: () => setPlaces((was) => was.slice(0, -1)),
    toInbox: under === undefined,
  };

  const drawn = () => {
    if (place === undefined)
      return (
        <EmptyState headline="Nothing is open" body="Open an ask or a chat to read it here." />
      );
    switch (place.at) {
      case "ask":
        return (
          <AskAt
            key={place.ask.ask}
            opened={place.ask}
            shown={shown}
            back={back}
            act={home.act}
            unlock={unlock}
            settleMs={settleMs}
            onChat={(chat) => open({ at: "chat", chat })}
          />
        );
      case "chat": {
        const chat = snapshot.chats.find((one) => one.chat === place.chat);
        if (chat === undefined)
          return (
            <PhonePage key={place.chat} title="A chat" back={back}>
              <EmptyState
                role="status"
                variant="panel"
                headline="This chat is no longer on your computer"
              />
            </PhonePage>
          );
        return (
          <ChatPage
            key={place.chat}
            chat={chat}
            name={chatSaid(chat)}
            project={projectSaid(chat.project, shown)}
            now={snapshot.now}
            back={back}
            report={home.report}
            act={home.act}
            unlock={unlock}
            reached={shown.reached}
            onChanges={() => open({ at: "changes", chat: place.chat })}
            onScreen={() => open({ at: "screen", chat: place.chat })}
          />
        );
      }
      case "changes":
        return (
          <ChangesPage
            key={place.chat}
            chat={place.chat}
            back={back}
            changes={home.changes}
            onFile={(file) => open({ at: "file", file })}
          />
        );
      case "file":
        return <FilePage key={place.file.path} file={place.file} back={back} />;
      case "screen":
        return (
          <ScreenPage
            key={place.chat}
            chat={place.chat}
            name={named(place.chat)}
            back={back}
            screen={home.screen}
          />
        );
    }
  };
  return (
    <main className="phone" data-open={isOpen || undefined}>
      <div className="phone-panes">
        <div className="phone-inbox" ref={inbox}>
          <PhoneInbox
            shown={shown}
            heading={heading}
            onAsk={(id) => {
              const ask = snapshot.asks.find((one) => one.ask === id);
              if (ask !== undefined) fromInbox({ at: "ask", ask });
            }}
            onChat={(chat) => fromInbox({ at: "chat", chat })}
          />
        </div>
        <div className="phone-detail">{drawn()}</div>
      </div>
    </main>
  );
}
