// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Chats tab** (#10099, #9916, the phone design's "Lists, rows and grouping"): every
 * chat the home sends, each opening the chat.
 *
 * - **Grouped by project, then workspace** (`grouped.ts`): each project a section with its name
 *   once there are two, each workspace a group that folds, with how many chats it holds and the
 *   waiting colour while anything in it waits for you. The done chats of a group fold into one line
 *   at its end: a done chat only once every task under it is done and nothing in it waits for you.
 * - **Each task stands one step in under the chat that started it, at any depth** (#9915). A chat and
 *   its tasks are always drawn; a task's own tasks fold into one line under it, which counts all
 *   that is inside and says how it stands, and a press unfolds one level. Nothing unfolds by
 *   itself. A task is under its chat though it works in another workspace, which its line says.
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
import { Fragment, useMemo, useState, type ReactNode } from "react";
import { Search } from "lucide-react";
import { Badge } from "../ui/badge/Badge";
import { ChatMark } from "../ui/chat-mark/ChatMark";
import { EmptyState } from "../ui/empty-state/EmptyState";
import { TextField } from "../ui/field/Field";
import { ListFoldLine, ListFoldSection, ListRun } from "../ui/list/Fold";
import { List, ListRow } from "../ui/list/List";
import { placesOf, type ListRowPlace } from "../ui/list/place";
import { RowBelow, RowDepth, RowLabel, RowLead, RowTrail } from "../ui/list/Row";
import { Select } from "../ui/select/Select";
import {
  byNeed,
  grouped,
  isFound,
  isGrouped,
  NOT_IN_A_WORKSPACE,
  projectName,
  standingsOf,
  standingsSaid,
  stateOf,
  stateSaid,
  tasksSaid,
  treeRows,
  waitsOn,
  whereSaid,
  workspaceSaid,
  type Branch,
} from "./grouped";
import type { Chat, Shown } from "./home";
import { PhonePage } from "./Page";
import { ago, chatSaid, oneLine } from "./said";
import { TaskCounts } from "./TaskCounts";

/** What search says it looks in. */
export const SEARCH_LOOKS_IN =
  "Search looks in chat names, their last line, and workspace and project names.";

/** **One chat's row**: its mark, name and time on the line, and under them its last line, or in a
 *  flat list where it is. A task that waits for you is said at the start of its chat's line, and so
 *  are a level its steps do not show and the workspace it works in where that is another.
 *  The Inbox draws its stuck and failed chats with it too. */
export function chatRow(
  chat: Chat,
  shown: Shown,
  { place, taskWaits = false, elsewhere, isHere = false, where = false, clamp, noLine }: Row = {},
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
  const level = place?.level ?? 1;
  const words = [elsewhere, line].filter((part) => part !== undefined).join(" · ");
  const when = chat.last === undefined ? undefined : ago(chat.last, snapshot.now);
  const heard = [
    name,
    kind,
    level > 1 ? `level ${level}` : undefined,
    word,
    taskWaits ? "a task waits for you" : undefined,
    isHere ? "you are here" : undefined,
  ]
    .filter((part) => part !== undefined)
    .join(", ");
  return (
    <ListRow
      key={chat.chat}
      id={chat.chat}
      place={place}
      current={isHere ? "page" : undefined}
      textValue={words === "" ? heard : `${heard}. ${words}`}
    >
      {state !== undefined && (
        <RowLead>
          <ChatMark state={state} word={word} />
        </RowLead>
      )}
      <RowLabel>{name}</RowLabel>
      {/* With no Chat state sent, whether it runs is said in words, as the protocol asks. */}
      {(state === undefined || when !== undefined || isHere) && (
        <RowTrail>
          {state === undefined && <span>{word}</span>}
          {isHere ? <span>You are here</span> : when !== undefined && <span>{when}</span>}
        </RowTrail>
      )}
      {(words !== "" || taskWaits || level > 1) && (
        <RowBelow clamp={clamp ?? (where ? 1 : 2)}>
          {taskWaits && (
            <span className="phone-below-badge">
              <Badge variant="waiting">Task waits</Badge>
            </span>
          )}
          <RowDepth level={level}>{words === "" ? `Level ${level}` : `Level ${level} · `}</RowDepth>
          {words}
        </RowBelow>
      )}
    </ListRow>
  );
}

interface Row {
  /** Where it stands in a tree. */
  place?: ListRowPlace;
  taskWaits?: boolean;
  /** The workspace it works in, as its line says it, where that is not the one it is listed in. */
  elsewhere?: string;
  /** It is the chat that is open. */
  isHere?: boolean;
  /** Say where it is under its name, in place of its last line. */
  where?: boolean;
  /** The lines under its name: two, or one in a flat list, where left out. */
  clamp?: 1 | 2;
  /** What stands under its name where the home sent no last line: nothing where left out. */
  noLine?: string;
}

/** What a tree of rows is drawn with. */
interface Drawing {
  /** Whether the tasks of a task are unfolded. */
  isOpen: (chat: string) => boolean;
  onFold: (chat: string, folded: boolean) => void;
  /** The workspace the tree is listed in: a task that works in another says so. */
  workspace?: string;
  /** The chat that is open, in a list of its tree: its row is marked, and each has one line under
   *  its name. */
  here?: string;
}

/** **The rows of `trees`**: each chat, with its tasks under it, and the lines that fold what is
 *  deeper. The sheet of an open chat's tasks draws them too. */
export function treeOfRows(trees: readonly Branch[], shown: Shown, drawing: Drawing) {
  const { snapshot } = shown;
  const { isOpen, onFold, workspace, here } = drawing;
  const rows = treeRows(trees, isOpen);
  const places = placesOf(rows.map((one) => one.level));
  return rows.map((one, at) => {
    const { chat, inside, holdsAsk } = one.of;
    if (one.is === "fold") {
      const counts = standingsOf(inside, snapshot);
      const says = tasksSaid(inside.length);
      return (
        <ListFoldLine
          key={`${chat.chat}:tasks`}
          id={`${chat.chat}:tasks`}
          place={places[at]}
          says={says}
          heard={[`${says} under ${chatSaid(chat)}`, standingsSaid(counts)]
            .filter((part) => part !== "")
            .join(", ")}
          folded={!one.isOpen}
          onFoldedChange={(folded) => onFold(chat.chat, folded)}
        >
          {standingsSaid(counts) === "" ? undefined : <TaskCounts counts={counts} />}
        </ListFoldLine>
      );
    }
    const isElsewhere = one.level > 1 && chat.workspace !== workspace;
    return chatRow(chat, shown, {
      place: places[at],
      taskWaits: here === undefined && one.level === 1 && holdsAsk && !waitsOn(chat, snapshot),
      elsewhere: !isElsewhere
        ? undefined
        : chat.workspace === undefined
          ? NOT_IN_A_WORKSPACE
          : `in ${workspaceSaid(chat)}`,
      isHere: chat.chat === here,
      clamp: here === undefined ? undefined : 1,
    });
  });
}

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
  /** Each fold by its key: a group's folded, a run of done chats or a task's own tasks unfolded. */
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
  const inProject = useMemo(
    () => chats.filter((chat) => project === "" || chat.project === project),
    [chats, project],
  );
  // Worked out once for each snapshot, whatever is folded or typed meanwhile.
  const byProject = useMemo(() => grouped(inProject, snapshot), [inProject, snapshot]);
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
    const titled = byProject.length > 1;
    const rowsOf = (trees: readonly Branch[], workspace?: string) =>
      treeOfRows(trees, shown, {
        isOpen: (chat) => !(folds[`${chat}:tasks`] ?? true),
        onFold: (chat, folded) => fold(`${chat}:tasks`, folded),
        workspace,
      });
    return byProject.map((one) => {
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
              {rowsOf(group.live, group.workspace)}
              <ListRun
                id={`${group.id}:done`}
                items={group.done}
                says={() =>
                  `${group.done.reduce((sum, tree) => sum + 1 + tree.inside.length, 0)} done`
                }
                folded={folds[`${group.id}:done`] ?? true}
                onFoldedChange={(to) => fold(`${group.id}:done`, to)}
              >
                {(tree) => (
                  <Fragment key={tree.chat.chat}>{rowsOf([tree], group.workspace)}</Fragment>
                )}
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
