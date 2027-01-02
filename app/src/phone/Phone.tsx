// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone layout** (#9763, ADR 0134; its navigation #10099): two tabs, Inbox and Chats, and
 * what is opened from them, as the phone design's "Navigation" draws them.
 *
 * - **Each tab keeps its own stack of screens**, so going to the other tab and back returns you
 *   where you were. Pressing the tab you are on goes back to its first screen, or to the top of
 *   its list when you are there already.
 * - **The tab bar shows only on a tab's first screen.** A pushed screen (a chat, an ask, a file,
 *   Settings) takes the whole height, so what you do there stands at the bottom, in reach of a
 *   thumb. Back and the edge swipe return to the tab.
 * - **Settings is no tab**: the computer button at the top end of both tabs' first screens.
 * - **New chat** is a button beside it on Chats, only where the computer says a project takes a
 *   start from a phone (#9914). The chat it starts takes its screen's place, so Back goes to Chats.
 * - **A screen opened from another is pushed on the tab you are on**: an ask opened from a chat
 *   goes back to that chat, on the part of it (Conversation, Changes, Screen) you were on.
 * - **Going to a chat of the open chat's tree takes its place** (#9915), so Back still goes where it
 *   went before. The words written to each and not sent are kept.
 * - **Where there is room for both** (`phone.css`, by the layout's own width, so one interface
 *   serves both) the tab's list and what it opened stand side by side, the tab bar under the
 *   list.
 *
 * It is drawn from what the home sends (`home.ts`) and reaches nothing else, so it runs on
 * sample data and on the link alike. Opening a screen puts the keyboard on its heading; going
 * back puts it on the row that opened it. A row that leaves the Inbox with the keyboard on it and
 * takes its list along, as the last ask that waited does once it is snoozed, leaves the keyboard on
 * the Inbox's title.
 */
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Inbox as InboxIcon, Laptop, MessagesSquare, Plus } from "lucide-react";
import { IconButton } from "../ui/button/Button";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { TabBar } from "../ui/tab-bar/TabBar";
import { AskPage } from "./AskPage";
import { FilePage } from "./ChangesPage";
import { ChatPage, type ChatTab } from "./ChatPage";
import { PhoneChats } from "./Chats";
import { Drafts } from "./drafts";
import {
  byMark,
  chatOf,
  keptFor,
  type ApprovalWays,
  type Ask,
  type ChangedFile,
  type Home,
  type Shown,
  type Unlock,
} from "./home";
import { PhoneInbox, waitingSaid } from "./Inbox";
import { useSnoozeClock } from "./marks";
import { useReads, useTalkMemory } from "./memory";
import { NewChat, startable } from "./NewChat";
import { PhonePage, type Back } from "./Page";
import { askerSaid, chatSaid, oneLine, projectSaid } from "./said";
import { Standing } from "./Standing";
import type { PhoneUsageData } from "./usageData";
import { UsageDataPage } from "./UsageDataPage";
import { UsageDataQuestion } from "./UsageDataQuestion";

/** The phone's two places. */
export type PhoneTab = "inbox" | "chats";

/** The tabs' names, as their bars and Back say them. */
const TAB_SAID: Record<PhoneTab, string> = { inbox: "Inbox", chats: "Chats" };

/** A chat, on its conversation. */
const toChat = (chat: string): Place => ({ at: "chat", chat, tab: "talk" });

/** One screen opened. */
type Place =
  | { at: "ask"; ask: Ask }
  | { at: "chat"; chat: string; tab: ChatTab }
  | { at: "file"; file: ChangedFile }
  | { at: "settings" }
  | { at: "usage" }
  | { at: "new" };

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
  ways?: ApprovalWays;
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
      approval={shown.approval}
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
  settings,
  usage,
  start = "inbox",
}: {
  shown: Shown;
  home: Home;
  unlock: Unlock;
  /** How long an Allow waits after it is drawn: the window's own wait unless a test says. */
  settleMs?: number;
  /** What Settings holds, opened from the computer button; no button where it is left out. It is
   *  handed what opens this phone's Usage data. */
  settings?: (toUsageData: () => void) => ReactNode;
  /** This phone's own Usage data, asked about in the Inbox and kept in Settings. */
  usage?: PhoneUsageData;
  /** The tab it opens on. */
  start?: PhoneTab;
}) {
  const [tab, setTab] = useState<PhoneTab>(start);
  const memory = useTalkMemory(shown);
  const reads = useReads(home, memory);
  const [drafts] = useState(() => new Drafts());
  const [stacks, setStacks] = useState<Record<PhoneTab, readonly Place[]>>({
    inbox: [],
    chats: [],
  });
  const headings = useRef<Partial<Record<PhoneTab, HTMLHeadingElement | null>>>({});
  const lists = useRef<Partial<Record<PhoneTab, HTMLDivElement | null>>>({});
  const left = useRef<Partial<Record<PhoneTab, Element | null>>>({});
  const stack = stacks[tab];
  const place = stack.at(-1);
  const isOpen = place !== undefined;

  // Back at a tab's first screen, the keyboard is where it was when the screen opened. Going to
  // the other tab leaves it on the tab bar.
  const was = useRef({ tab, isOpen });
  useEffect(() => {
    if (was.current.tab === tab && was.current.isOpen && !isOpen) {
      const row = left.current[tab];
      if (row instanceof HTMLElement && row.isConnected) row.focus();
      else headings.current[tab]?.focus();
    }
    was.current = { tab, isOpen };
  }, [isOpen, tab]);

  // The Inbox's row that has the keyboard. A list that still has rows moves it to the next one
  // itself; one that went with the row leaves it nowhere.
  const inboxRow = useRef<Element | null>(null);
  useEffect(() => {
    const row = inboxRow.current;
    if (row === null || row.isConnected) return;
    inboxRow.current = null;
    const listWentToo = row.closest('[role="grid"]') !== null;
    if (listWentToo && document.activeElement === document.body) headings.current.inbox?.focus();
  });

  const setStack = (of: PhoneTab, to: (was: readonly Place[]) => readonly Place[]) =>
    setStacks((was) => ({ ...was, [of]: to(was[of]) }));
  /** Opens `to` from the tab's first screen, keeping the row it was opened from. */
  const fromList = (to: Place) => {
    const on = document.activeElement;
    left.current[tab] = lists.current[tab]?.contains(on) === true ? on : null;
    setStack(tab, () => [to]);
  };
  const open = (to: Place) => setStack(tab, (was) => [...was, to]);
  const choose = (id: string) => {
    const to = id as PhoneTab;
    if (to !== tab) {
      setTab(to);
      return;
    }
    // The tab you are on: back to its first screen, or to the top of its list.
    if (stacks[to].length > 0) setStack(to, () => []);
    else lists.current[to]?.querySelector(".phone-scroll")?.scrollTo({ top: 0 });
  };

  const { snapshot } = shown;
  const now = useSnoozeClock(snapshot);
  const named = (id: string) => {
    const chat = snapshot.chats.find((one) => one.chat === id);
    return chat === undefined ? "A chat" : chatSaid(chat);
  };
  const titleOf = (one: Place): string => {
    if (one.at === "ask") return askerSaid(one.ask);
    if (one.at === "settings") return "Settings";
    if (one.at === "usage") return "Usage data";
    if (one.at === "new") return "New chat";
    return one.at === "file" ? oneLine(one.file.path) : named(one.chat);
  };
  const under = stack.at(-2);
  const back: Back = {
    to: under === undefined ? TAB_SAID[tab] : titleOf(under),
    go: () => setStack(tab, (was) => was.slice(0, -1)),
    toTab: under === undefined,
  };
  const computer =
    settings === undefined ? undefined : (
      <IconButton
        size="touch"
        variant="ghost"
        aria-label="Your computer and settings"
        icon={<Laptop aria-hidden size={22} />}
        onPress={() => fromList({ at: "settings" })}
      />
    );
  const newChat =
    startable(shown).length === 0 ? undefined : (
      <IconButton
        size="touch"
        variant="ghost"
        aria-label="New chat"
        icon={<Plus aria-hidden size={22} />}
        onPress={() => fromList({ at: "new" })}
      />
    );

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
            ways={home.approvals}
            onChat={(chat) => open(toChat(chat))}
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
            shown={shown}
            home={reads.home}
            memory={memory}
            drafts={drafts}
            unlock={unlock}
            back={back}
            tab={place.tab}
            onTab={(to) => setStack(tab, (was) => [...was.slice(0, -1), { ...place, tab: to }])}
            onChat={(to) => open(toChat(to))}
            onSwitch={(to) =>
              setStack(tab, (was) => {
                const under = was.slice(0, -1);
                // The chat it was opened from: back to it, or Back would show it a second time.
                const last = under.at(-1);
                const isUnder = last?.at === "chat" && last.chat === to;
                return [...(isUnder ? under.slice(0, -1) : under), toChat(to)];
              })
            }
            onAsk={(ask) => open({ at: "ask", ask })}
            onFile={(file) => open({ at: "file", file })}
          />
        );
      }
      case "file":
        return <FilePage key={place.file.path} file={place.file} back={back} />;
      case "new":
        return (
          <NewChat
            key="new"
            shown={shown}
            back={back}
            act={home.act}
            unlock={unlock}
            ways={home.approvals}
            onStarted={(chat) => setStack(tab, (was) => [...was.slice(0, -1), toChat(chat)])}
          />
        );
      case "settings":
        return (
          <PhonePage key="settings" title="Settings" back={back} screen="settings">
            {settings?.(() => open({ at: "usage" }))}
          </PhonePage>
        );
      case "usage":
        return usage && <UsageDataPage usage={usage} back={back} />;
    }
  };
  const asks = byMark(snapshot, now);
  const waits = asks.waiting.length;
  return (
    <main className="phone" data-open={isOpen || undefined}>
      <div className="phone-panes">
        <div className="phone-list">
          <div
            className="phone-tab"
            hidden={tab !== "inbox"}
            ref={(element) => {
              lists.current.inbox = element;
            }}
            onFocus={(event) => {
              inboxRow.current = event.target;
            }}
            onBlur={() => {
              inboxRow.current = null;
            }}
          >
            <PhoneInbox
              shown={shown}
              asks={asks}
              end={computer}
              standing={<Standing shown={shown} />}
              question={usage && <UsageDataQuestion usage={usage} />}
              conversation={reads.ahead}
              act={home.act}
              ways={home.approvals}
              heading={(element) => {
                headings.current.inbox = element;
              }}
              onAsk={(id) => {
                const ask = snapshot.asks.find((one) => one.ask === id);
                if (ask !== undefined) fromList({ at: "ask", ask });
              }}
              onChat={(chat) => fromList(toChat(chat))}
            />
          </div>
          <div
            className="phone-tab"
            hidden={tab !== "chats"}
            ref={(element) => {
              lists.current.chats = element;
            }}
          >
            <PhoneChats
              shown={shown}
              end={
                <>
                  {newChat}
                  {computer}
                </>
              }
              standing={<Standing shown={shown} />}
              heading={(element) => {
                headings.current.chats = element;
              }}
              onChat={(chat) => fromList(toChat(chat))}
            />
          </div>
          <TabBar
            label="Places"
            selected={tab}
            onSelect={choose}
            tabs={[
              {
                id: "inbox",
                label: TAB_SAID.inbox,
                icon: <InboxIcon aria-hidden strokeWidth={1.5} />,
                count: waits,
                countSaid: waitingSaid(waits),
              },
              {
                id: "chats",
                label: TAB_SAID.chats,
                icon: <MessagesSquare aria-hidden strokeWidth={1.5} />,
              },
            ]}
          />
        </div>
        <div className="phone-detail">{drawn()}</div>
      </div>
    </main>
  );
}
