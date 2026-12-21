// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Chats tab** (#10099): every chat the home sends, each opening the chat. It lists
 * them as the home sends them today, with their project and whether they run; grouping by
 * workspace, each task under its chat and search come with client protocol 1.4 (#9916, #10098).
 */
import type { ReactNode } from "react";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowTrail } from "../ui/list/Row";
import type { Shown } from "./home";
import { PhonePage } from "./Page";
import { chatSaid, projectSaid } from "./said";

export function PhoneChats({
  shown,
  heading,
  end,
  standing,
  onChat,
}: {
  shown: Shown;
  /** Its heading, which takes the keyboard where the row that was left is gone. */
  heading?: (element: HTMLHeadingElement | null) => void;
  /** What stands at the bar's end: the computer button. */
  end?: ReactNode;
  /** What stands under the title: the computer's reach, Quiet and away (`Standing`), drawn
   *  in the tab in view alone, so a reader hears it once. */
  standing?: ReactNode;
  onChat: (chat: string) => void;
}) {
  const { chats } = shown.snapshot;
  return (
    <PhonePage title="Chats" large heading={heading} end={end}>
      {standing}
      {chats.length === 0 ? (
        <EmptyState
          variant="panel"
          headline="No chats on your computer yet"
          body="A chat you start there shows here."
        />
      ) : (
        <List aria-label="Chats" size="touch" onAction={(key) => onChat(String(key))}>
          {chats.map((chat) => {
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
      )}
    </PhonePage>
  );
}
