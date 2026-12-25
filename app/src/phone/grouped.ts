// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **How the Chats tab orders what the home sends** (#9916, the phone design's "Lists, rows and
 * grouping"): project, then workspace, then chat, then task, waiting first, and search over it.
 * Plain functions of the snapshot, so the rules are tested without drawing them.
 *
 * - **Only what the home sends is used, and nothing is made up for what it leaves out.** A Chat
 *   state, a time and a last line are drawn only where the home sends them (protocol 1.4, each
 *   optional). A Chat state the phone does not know is read as the chat's `state` says.
 * - **A chat waits for you** where the home says so: its Chat state is Waiting on you, or one of
 *   the asks the home sent is from it.
 * - **A home before protocol 1.4 sends no workspace and no projects**, so its chats are one flat
 *   list ({@link isGrouped}): grouping them would put every chat under "Not in a workspace",
 *   which the home never said.
 * - **The computer is no level here**: a phone shows one computer today, and the design draws
 *   the computer level from two (#10097).
 */
import { KEPT_FOR_MS } from "../inboxRules";
import { CHAT_STATE_NAMES, CHAT_STATES, type ChatState } from "../shownState";
import type { Chat, Snapshot } from "./home";
import { chatSaid, oneLine } from "./said";

/** A chat's Chat state, where the home sent one this phone knows. */
export function stateOf(chat: Chat): ChatState | undefined {
  const sent = chat.chat_state;
  return CHAT_STATES.find((one) => one === sent);
}

/** The word for a chat's state: its Chat state's name, else whether it runs. */
export function stateSaid(chat: Chat): string {
  const known = stateOf(chat);
  if (known !== undefined) return CHAT_STATE_NAMES[known];
  return chat.state === "running" ? "Running" : "Ended";
}

/** Whether a chat is done: its Chat state is Done, or with none known, its program ended. */
export function isDone(chat: Chat): boolean {
  const known = stateOf(chat);
  return known === undefined ? chat.state === "ended" : known === "ended";
}

/** Whether a chat waits for you, as the home says: by its Chat state or by an ask from it. */
export function waitsOn(chat: Chat, snapshot: Snapshot): boolean {
  if (stateOf(chat) === "needs") return true;
  return snapshot.asks.some((ask) =>
    ask.ask_chat === undefined
      ? ask.project === chat.project && ask.chat === chat.number
      : ask.ask_chat === chat.chat,
  );
}

/** Whether the home sent what grouping needs (protocol 1.4): projects, or a workspace, a kind or
 *  a starter on any chat. */
export function isGrouped(snapshot: Snapshot): boolean {
  if ((snapshot.projects ?? []).length > 0) return true;
  return snapshot.chats.some(
    (chat) => chat.workspace !== undefined || chat.kind !== undefined || chat.parent !== undefined,
  );
}

/** A project's name, from the home's projects or a chat of it: none where the home sent none. */
export function projectName(project: string, snapshot: Snapshot): string | undefined {
  const name =
    snapshot.projects?.find((one) => one.project === project)?.name ??
    snapshot.chats.find((chat) => chat.project === project && chat.project_name !== undefined)
      ?.project_name;
  return name === undefined ? undefined : oneLine(name);
}

/** What a group of no workspace is called. */
export const NOT_IN_A_WORKSPACE = "Not in a workspace";

/** A workspace's name: its masked name, or a stand-in where the home could not send it. */
export function workspaceSaid(chat: Chat): string {
  if (chat.workspace === undefined) return NOT_IN_A_WORKSPACE;
  return chat.workspace_name === undefined ? "A workspace" : oneLine(chat.workspace_name);
}

/** **Where a chat is**, said under its name in a flat list: its project, then its workspace,
 *  each where the home sent it. A chat at the project's root is said by its project alone. */
export function whereSaid(chat: Chat, snapshot: Snapshot): string | undefined {
  const parts = [
    projectName(chat.project, snapshot),
    chat.workspace === undefined ? undefined : workspaceSaid(chat),
  ].filter((part) => part !== undefined);
  return parts.length === 0 ? undefined : parts.join(" › ");
}

/** Two numbers, the larger first, with what is missing last. */
const latestFirst = (a: number | undefined, b: number | undefined): number =>
  a === b ? 0 : a === undefined ? 1 : b === undefined ? -1 : b - a;

/** **The order chats are read in**: what waits for you, then by Chat state (ADR 0121's order),
 *  then what last did something. Chats the home says nothing more of keep the home's order. */
export function byNeed(snapshot: Snapshot): (a: Chat, b: Chat) => number {
  const rank = (chat: Chat) => {
    const known = stateOf(chat);
    return known === undefined ? CHAT_STATES.length : CHAT_STATES.indexOf(known);
  };
  return (a, b) =>
    Number(waitsOn(b, snapshot)) - Number(waitsOn(a, snapshot)) ||
    rank(a) - rank(b) ||
    latestFirst(a.last, b.last);
}

/**
 * **The chats that are stuck or failed** (#10103), for the Inbox: those the computer gives either
 * Chat state, stuck first, then what moved last. Nothing the computer would not list:
 *
 * - **A failure is listed for a day**, as the computer's Inbox keeps an update (`KEPT_FOR_MS`).
 *   One whose time the home did not send is listed until its state changes. A chat that may be
 *   stuck is listed for as long as the computer says so, as it is there.
 * - **A chat with an ask is listed under its ask**, so no chat has two rows.
 */
export function stuckOrFailed(snapshot: Snapshot): Chat[] {
  const isListed = (chat: Chat) => {
    const state = stateOf(chat);
    if (state === "stuck") return true;
    if (state !== "failed") return false;
    return chat.last === undefined || (snapshot.now - chat.last) * 1000 < KEPT_FOR_MS;
  };
  return snapshot.chats
    .filter((chat) => isListed(chat) && !waitsOn(chat, snapshot))
    .sort(byNeed(snapshot));
}

/** One chat as a row: how far in it stands, and whether a task under it waits for you. */
export interface Placed {
  chat: Chat;
  level: 1 | 2;
  /** A task under it waits for you, and it does not itself. */
  taskWaits: boolean;
}

/** One workspace's chats, or those of none. */
export interface Group {
  /** Its key: the project's id and the workspace's. */
  id: string;
  title: string;
  /** Whether the title is the workspace's own name, drawn as written. */
  named: boolean;
  /** How many chats it holds at its top, the tasks under them aside. */
  count: number;
  waits: boolean;
  /** The chats not done, each followed by every task under it, and the done chats with a task
   *  not done or anything that waits for you. */
  live: Placed[];
  /** The chats done, with every task under them done and nothing that waits for you: folded
   *  into one line. */
  done: Placed[];
}

/** One project's groups. */
export interface ProjectGroups {
  project: string;
  /** Its name, where the home sent one. */
  name?: string;
  groups: Group[];
}

/**
 * **A group's chats as blocks**: each chat at the top, with every task under it, its tasks' own
 * among them, waiting first at each level. A chat stands at the top where nothing in its group
 * started it, and so does the first of a loop of starters, so every chat is listed once.
 */
function blocks(
  inGroup: readonly Chat[],
  order: (a: Chat, b: Chat) => number,
): { top: Chat; tasks: Chat[] }[] {
  const ids = new Set(inGroup.map((chat) => chat.chat));
  const seen = new Set<string>();
  const under = (parent: string): Chat[] => {
    const tasks = inGroup.filter((one) => one.parent === parent && !seen.has(one.chat));
    return [...tasks].sort(order).flatMap((task) => {
      seen.add(task.chat);
      return [task, ...under(task.chat)];
    });
  };
  const block = (top: Chat) => {
    seen.add(top.chat);
    return { top, tasks: under(top.chat) };
  };
  const tops = inGroup.filter((chat) => chat.parent === undefined || !ids.has(chat.parent));
  const found = [...tops].sort(order).map(block);
  for (const chat of inGroup) if (!seen.has(chat.chat)) found.push(block(chat));
  return found.sort((a, b) => order(a.top, b.top));
}

/** **The chats by project, then workspace**: groups that wait first, then by what last did
 *  something; in a group, chats by {@link byNeed}, each task under the chat that started it. */
export function grouped(chats: readonly Chat[], snapshot: Snapshot): ProjectGroups[] {
  const order = byNeed(snapshot);
  const projects: string[] = [];
  for (const one of snapshot.projects ?? []) projects.push(one.project);
  for (const chat of chats) if (!projects.includes(chat.project)) projects.push(chat.project);
  const shown = projects
    .map((project): ProjectGroups => {
      const own = chats.filter((chat) => chat.project === project);
      const spaces: (string | undefined)[] = [];
      for (const chat of own) if (!spaces.includes(chat.workspace)) spaces.push(chat.workspace);
      // The chats at the project's root come after its workspaces, as the design lists them.
      spaces.sort((a, b) => Number(a === undefined) - Number(b === undefined));
      const groups = spaces.map((space): { group: Group; waits: boolean; latest?: number } => {
        const inIt = own.filter((chat) => chat.workspace === space);
        const all = blocks(inIt, order);
        const place = ({ top: chat, tasks }: { top: Chat; tasks: Chat[] }): Placed[] => [
          {
            chat,
            level: 1,
            taskWaits: !waitsOn(chat, snapshot) && tasks.some((task) => waitsOn(task, snapshot)),
          },
          ...tasks.map((task): Placed => ({ chat: task, level: 2, taskWaits: false })),
        ];
        const lasts = inIt.map((chat) => chat.last).filter((last) => last !== undefined);
        const waits = inIt.some((chat) => waitsOn(chat, snapshot));
        // A block folds as done only when its chat and every task under it are done and none
        // waits for you: a done chat whose task still runs, or that asks, stays in view.
        const finished = ({ top, tasks }: { top: Chat; tasks: Chat[] }) =>
          [top, ...tasks].every((one) => isDone(one) && !waitsOn(one, snapshot));
        return {
          group: {
            id: `${project}:${space ?? ""}`,
            title: inIt[0] === undefined ? NOT_IN_A_WORKSPACE : workspaceSaid(inIt[0]),
            named: space !== undefined && inIt[0]?.workspace_name !== undefined,
            count: all.length,
            waits,
            live: all.filter((one) => !finished(one)).flatMap(place),
            done: all.filter(finished).flatMap(place),
          },
          waits,
          latest: lasts.length === 0 ? undefined : Math.max(...lasts),
        };
      });
      groups.sort((a, b) => Number(b.waits) - Number(a.waits) || latestFirst(a.latest, b.latest));
      return {
        project,
        name: projectName(project, snapshot),
        groups: groups.map(({ group }) => group),
      };
    })
    .filter((one) => one.groups.length > 0);
  // A project with something that waits for you comes first; the rest keep their order.
  return shown.sort(
    (a, b) =>
      Number(b.groups.some((group) => group.waits)) - Number(a.groups.some((group) => group.waits)),
  );
}

/** **Whether a chat is found by `typed`**: in the name its row shows, its last line, its
 *  workspace's name or its project's, whatever the case. */
export function isFound(chat: Chat, typed: string, snapshot: Snapshot): boolean {
  const looked = typed.trim().toLowerCase();
  if (looked === "") return true;
  const words = [
    chatSaid(chat),
    chat.line,
    chat.workspace_name,
    projectName(chat.project, snapshot),
  ].filter((one) => one !== undefined);
  return words.some((one) => one.toLowerCase().includes(looked));
}
