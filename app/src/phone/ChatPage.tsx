// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **One chat on a phone** (#9763, #10104; the phone design's "A chat"): its name in the bar, its
 * state and where it is under it, a line for its tasks where it has any or is one (`Tasks.tsx`,
 * #9915), and three tabs: its **Conversation**, with the composer under it
 * while it is the one shown; the **Changes** its branch made; and its terminal **Screen**, which is
 * a second view of the same chat and never types (ADR 0139).
 */
import { useEffect } from "react";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { PageTabs } from "../ui/tabs/PageTabs";
import { ChangesView } from "./ChangesPage";
import { ChatActs } from "./ChatActs";
import { Conversation } from "./Conversation";
import type { Drafts } from "./drafts";
import { stateOf, stateSaid, whereSaid } from "./grouped";
import type { Ask, ChangedFile, Chat, Home, Shown, Unlock } from "./home";
import type { TalkMemory } from "./memory";
import { PhonePage, type Back } from "./Page";
import { chatSaid } from "./said";
import { ScreenView } from "./ScreenPage";
import { ChatTasks } from "./Tasks";
import { useTalk } from "./talk";

/** What a chat's page shows of it. */
export type ChatTab = "talk" | "changes" | "screen";

export function ChatPage({
  chat,
  shown,
  home,
  memory,
  drafts,
  unlock,
  back,
  tab,
  onTab,
  onChat,
  onSwitch,
  onAsk,
  onFile,
}: {
  chat: Chat;
  shown: Shown;
  home: Home;
  /** What the phone keeps of the conversations it read. */
  memory: TalkMemory;
  /** The words written to each chat and not sent. */
  drafts: Drafts;
  unlock: Unlock;
  back: Back;
  /** The tab shown: the owner's, so a screen opened from one comes back to it. */
  tab: ChatTab;
  onTab: (tab: ChatTab) => void;
  /** Opens another chat: a task, or the chat that started this one. */
  onChat: (chat: string) => void;
  /** Goes to another chat of its tree, in this one's place. */
  onSwitch: (chat: string) => void;
  onAsk: (ask: Ask) => void;
  onFile: (file: ChangedFile) => void;
}) {
  const { snapshot, reached } = shown;
  const name = chatSaid(chat);
  const state = stateOf(chat);
  const { talk, older, again, refresh, topRef } = useTalk({
    chat: chat.chat,
    run: chat.run,
    conversation: home.conversation,
    follow: home.follow,
    forgotten: shown.forgotten,
    memory,
    // All the home says of a chat that moves when it says or does more.
    moved: JSON.stringify([chat.last, chat.line]),
    // And what moves when an ask, a message or a task of its may have ended too.
    changed: JSON.stringify([
      chat.state,
      chat.chat_state,
      chat.turn,
      snapshot.asks
        .filter((ask) => ask.project === chat.project && ask.chat === chat.number)
        .map((ask) => ask.ask),
    ]),
    reached,
    running: chat.state === "running",
    isShown: tab === "talk",
  });
  const waiting =
    talk.is === "shown"
      ? talk.entries.filter(
          ({ kind }) => "sent" in kind && kind.sent.by === "phone" && kind.sent.state === "waiting",
        ).length
      : 0;
  const files = chat.changed?.files;
  const { lookedAtChanges } = home;
  const what = `${chat.project} ${chat.branch ?? chat.chat}`;
  useEffect(() => {
    if (tab === "changes") lookedAtChanges?.(what);
  }, [tab, what, lookedAtChanges]);
  return (
    <PhonePage
      title={name}
      back={back}
      screen={tab === "changes" ? "change_review" : undefined}
      fills
      under={
        <>
          {state !== undefined && <ChatMark state={state} />}
          <span>{[stateSaid(chat), whereSaid(chat, snapshot)].filter(Boolean).join(" · ")}</span>
        </>
      }
      foot={
        // Kept while another tab is shown, so the words being written are too.
        <div className="phone-foot" hidden={tab !== "talk"}>
          <ChatActs
            chat={chat}
            drafts={drafts}
            reached={reached}
            waiting={waiting}
            act={(...doing) =>
              // What you sent is read at once where the home does not send it by itself.
              home.act(...doing).finally(refresh)
            }
            unlock={unlock}
            approval={shown.approval}
            ways={home.approvals}
          />
        </div>
      }
    >
      <ChatTasks chat={chat} shown={shown} onSwitch={onSwitch} />
      <div className="phone-chat">
        <PageTabs
          size="touch"
          label={`What to see of ${name}`}
          selected={tab}
          onSelect={(to) => onTab(to as ChatTab)}
          tabs={[
            { id: "talk", label: "Conversation" },
            {
              id: "changes",
              label: "Changes",
              count: files,
              countSaid: files === 1 ? "1 file" : `${files} files`,
            },
            { id: "screen", label: "Screen" },
          ]}
        >
          {(at) =>
            at === "changes" ? (
              <div className="phone-part">
                <ChangesView chat={chat.chat} changes={home.changes} onFile={onFile} />
              </div>
            ) : at === "screen" ? (
              <div className="phone-part">
                <ScreenView
                  chat={chat.chat}
                  name={name}
                  screen={home.screen}
                  history={home.history}
                />
              </div>
            ) : (
              <Conversation
                chat={chat}
                shown={shown}
                talk={talk}
                topRef={topRef}
                onOlder={older}
                onAgain={again}
                onChat={onChat}
                onAsk={onAsk}
              />
            )
          }
        </PageTabs>
      </div>
    </PhonePage>
  );
}
