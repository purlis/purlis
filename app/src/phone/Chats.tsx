// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Chats tab** (#10099, #9916, the phone design's "Lists, rows and grouping"): every
 * chat the home sends, each opening the chat.
 *
 * - **Grouped by project, then workspace** (`grouped.ts`): each project a section with its name
 *   once there are two, each workspace a group that folds, with how many chats it holds and the
 *   waiting colour while anything in it waits for you. Each task stands one step in under the chat
 *   that started it, and the done chats of a group fold into one line at its end: a done chat
 *   only once every task under it is done and nothing in it waits for you.
 * - **What is folded is kept** while the phone is open: the tab stays drawn under the other one,
 *   and the folds are held here by their group's key, so a snapshot that moves a group keeps it.
 * - **Search** looks in chat names, as their rows show them, their last line, and workspace and
 *   project names, and lists what it finds as one flat list, waiting first, with where each chat
 *   is under its name. **The project filter** narrows the groups and the search alike, once there
 *   are two projects.
 * - **A row draws only what the home sent**: the chat's mark where the home sent its Chat state,
 *   when it last did something, its last line. A home before protocol 1.4 sends none of it, nor
 *   any workspace, so its chats are one flat list, each with its project under its name.
 */
import { useState, type ReactNode } from "react";
import { Search } from "lucide-react";
import { Badge } from "../ui/badge/Badge";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { TextField } from "../ui/field/Field";
import { ListFoldSection, ListRun } from "../ui/list/Fold";
import { List, ListRow } from "../ui/list/List";
import { RowBelow, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { Select } from "../ui/select/Select";
import {
  byNeed,
  grouped,
  isFound,
  isGrouped,
  projectName,
  stateOf,
  stateSaid,
  whereSaid,
  type Placed,
} from "./grouped";
import type { Chat, Shown } from "./home";
import { PhonePage } from "./Page";
import { ago, chatSaid, oneLine } from "./said";

/** What search says it looks in. */
export const SEARCH_LOOKS_IN =
  "Search looks in chat names, their last line, and workspace and project names.";

/** **One chat's row**: its mark, name and time on the line, and under them its last line, or in a
 *  flat list where it is. A task that waits for you is said at the start of its chat's line.
 *  The Inbox draws its stuck and failed chats with it too. */
export function chatRow(
  chat: Chat,
  shown: Shown,
  { level = 1, taskWaits = false, where = false, noLine }: Row = {},
) {
  const { snapshot } = shown;
  const name = chatSaid(chat);
  const state = stateOf(chat);
  const word = stateSaid(chat);
  const kind = chat.kind === "task" ? "Task" : chat.kind === "chat" ? "Chat" : undefined;
  const line = where
    ? whereSaid(chat, snapshot)
    : chat.line === undefined
      ? noLine
      : oneLine(chat.line);
  const when = chat.last === undefined ? undefined : ago(chat.last, snapshot.now);
  const heard = [name, kind, word, taskWaits ? "a task waits for you" : undefined]
    .filter((part) => part !== undefined)
    .join(", ");
  return (
    <ListRow
      key={chat.chat}
      id={chat.chat}
      level={level === 2 ? 2 : undefined}
      textValue={line === undefined ? heard : `${heard}. ${line}`}
    >
      {state !== undefined && (
        <RowLead>
          <ChatMark state={state} word={word} />
        </RowLead>
      )}
      <RowLabel>{name}</RowLabel>
      {/* With no Chat state sent, whether it runs is said in words, as the protocol asks. */}
      {(state === undefined || when !== undefined) && (
        <RowTrail>
          {state === undefined && <span>{word}</span>}
          {when !== undefined && <span>{when}</span>}
        </RowTrail>
      )}
      {(line !== undefined || taskWaits) && (
        <RowBelow clamp={where ? 1 : 2}>
          {taskWaits && (
            <span className="phone-below-badge">
              <Badge variant="waiting">Task waits</Badge>
            </span>
          )}
          {line}
        </RowBelow>
      )}
    </ListRow>
  );
}

interface Row {
  level?: 1 | 2;
  taskWaits?: boolean;
  /** Say where it is under its name, in place of its last line. */
  where?: boolean;
  /** What stands under its name where the home sent no last line: nothing where left out. */
  noLine?: string;
}

const placedRow = (shown: Shown) => (placed: Placed) => chatRow(placed.chat, shown, placed);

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
  /** What stands under the title: the computer's reach, Quiet and away (`Standing`). */
  standing?: ReactNode;
  onChat: (chat: string) => void;
}) {
  const { snapshot } = shown;
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState("");
  /** Each fold by its key: a group's folded, a run of done chats unfolded. */
  const [folds, setFolds] = useState<Record<string, boolean>>({});
  const fold = (id: string, folded: boolean) => setFolds((was) => ({ ...was, [id]: folded }));

  const { chats } = snapshot;
  // The projects a chat is in, each by the name the home sent: one with no name is no choice.
  const projects: { value: string; label: string }[] = [];
  for (const chat of chats) {
    const name = projectName(chat.project, snapshot);
    if (name !== undefined && !projects.some((one) => one.value === chat.project))
      projects.push({ value: chat.project, label: name });
  }
  // A project with no chat left is no filter, and nor is any once fewer than two have a name and
  // the filter is not drawn: the pick is let go, so it does not come back with a second project.
  const project = projects.length > 1 && projects.some((one) => one.value === picked) ? picked : "";
  if (picked !== project) setPicked(project);
  const inProject = chats.filter((chat) => project === "" || chat.project === project);
  const typed = query.trim();

  const open = (key: unknown) => onChat(String(key));

  const body = (): ReactNode => {
    if (chats.length === 0)
      return (
        <EmptyState
          variant="panel"
          headline="No chats on your computer yet"
          body="A chat you start there shows here."
        />
      );
    if (typed !== "" || !isGrouped(snapshot)) {
      const found = inProject
        .filter((chat) => isFound(chat, typed, snapshot))
        .sort(byNeed(snapshot));
      if (found.length === 0)
        return (
          <EmptyState
            variant="panel"
            headline={`No chat matches “${typed}”`}
            body={SEARCH_LOOKS_IN}
          />
        );
      const rows = found.map((chat) => chatRow(chat, shown, { where: true }));
      return typed === "" ? (
        <List aria-label="Chats" size="touch" onAction={open}>
          {rows}
        </List>
      ) : (
        // How many were found is the section's name, over the list as the Inbox's are, so the
        // list holds only rows a finger opens.
        <section aria-labelledby="phone-found">
          <h2 id="phone-found" className="phone-section ui-text-label">
            {found.length === 1 ? "1 chat found" : `${found.length} chats found`}
          </h2>
          <List aria-label="Chats found" size="touch" onAction={open}>
            {rows}
          </List>
        </section>
      );
    }
    const shownProjects = grouped(inProject, snapshot);
    const titled = shownProjects.length > 1;
    return shownProjects.map((one) => {
      const name = one.name ?? "A project";
      const list = (
        <List aria-label={titled ? `Chats in ${name}` : "Chats"} size="touch" onAction={open}>
          {one.groups.map((group) => (
            <ListFoldSection
              key={group.id}
              id={group.id}
              title={group.title}
              named={group.named}
              count={group.count}
              tone={group.waits ? "waiting" : undefined}
              folded={folds[group.id] ?? false}
              onFoldedChange={(to) => fold(group.id, to)}
            >
              {group.live.map(placedRow(shown))}
              <ListRun
                id={`${group.id}:done`}
                items={group.done}
                says={(count) => (count === 1 ? "1 done" : `${count} done`)}
                folded={folds[`${group.id}:done`] ?? true}
                onFoldedChange={(to) => fold(`${group.id}:done`, to)}
              >
                {placedRow(shown)}
              </ListRun>
            </ListFoldSection>
          ))}
        </List>
      );
      return titled ? (
        <section key={one.project} aria-labelledby={`phone-project-${one.project}`}>
          <h2 id={`phone-project-${one.project}`} className="phone-section ui-text-label">
            {name}
          </h2>
          {list}
        </section>
      ) : (
        <div key={one.project}>{list}</div>
      );
    });
  };

  return (
    <PhonePage title="Chats" large heading={heading} end={end}>
      {standing}
      {chats.length > 0 && (
        <div className="phone-find" role="search">
          <TextField
            type="search"
            size="touch"
            aria-label="Search chats"
            placeholder="Search chats"
            icon={<Search aria-hidden size={16} />}
            value={query}
            onChange={setQuery}
            enterKeyHint="search"
            className="phone-search"
          />
          {projects.length > 1 && (
            <Select
              size="touch"
              aria-label="Project"
              value={project}
              options={[{ value: "", label: "All projects" }, ...projects]}
              onValueChange={setPicked}
              className="phone-filter"
            />
          )}
        </div>
      )}
      {body()}
    </PhonePage>
  );
}
