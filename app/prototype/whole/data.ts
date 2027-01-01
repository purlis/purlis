// PROTOTYPE (#10905), throwaway: never merged. The invented world of `world.ts`, as this window
// reads it. Nothing real is in it.
import type { ReactNode } from "react";
import * as world from "../world";
import type { Size } from "../world";
import type { State } from "../calm/Shape";
import { SAID } from "../calm/Shape";

/** Where a chat starts: a branch of its own cut from another, or on that one itself. */
export type StartsAt = { repo: string; from: string; own: boolean; /** In a folder with versions: the person picked a branch for it. */ apart?: boolean };
export type Chat = {
  at?: StartsAt;
  /** How often it did the same step again: busy, and in a circle. */
  again?: number;
  id: string; project: number; name: string; who: string; ws: string; from?: string;
  state: State; news: boolean; doing: string; open?: boolean; context: number; harness?: string;
  /** A new chat's changed file, and whether it is committed. */
  edited?: string; committed?: boolean;
  /** What came of its tests since its last edit: they passed, you said no, or nobody answered. Nothing: it did not come to them. */
  /** Made while chats are stopped: its first words wait here, and go when chats may start. */ starts?: string;
  ran?: "passed" | "denied" | "never"; /** Its own last words in the terminal. */ spoke?: string;
  /** Work of it is not committed, and nowhere else. */
  loose?: boolean;
  /** It works in the project's folder itself: there is no repo, so no branch and no version to go back to (177 M2). */
  here?: boolean;
  /** The name it began with, once it has another: its first words and its branch stay. */
  began?: string;
  /** Another chat of the same name was there first: its branch is "…-2". */
  nth?: number;
  /** What its bell holds: worth knowing, and nothing the terminal shows. */
  held?: string[];
};
export type Ask = {
  id: string; project: number; chat: string; kind: "permission" | "delete" | "question" | "reply" | "save";
  /** The question, which says what a yes does. */
  asks: string;
  /** The command or the file, as the machine wrote it. */
  exact?: string; more?: string; age: string;
  /** About the project and no chat (#10906): who asks, and the card it draws itself. */
  from?: string; draw?: () => ReactNode;
};
export const idOf = (project: number, session: number) => `${project}:${session}`;
const REST: State[] = ["ended", "idle", "waiting", "ended", "ended", "hibernated", "waiting", "cant-tell"];
const DOING = ["Thinking", "Running npm test", "Editing basket.ts", "Reading 4 files", "Searching the repo", "2 helpers at work", "Running npm test"];

export function chatsIn(project: number, size: Size): Chat[] {
  const states = new Map(world.statesOf(project, size).map((one) => [one.session, one]));
  const noticed = new Map(world.noticedOf(project, size).map((one) => [one.session, one]));
  const stuck = new Set(world.noticedOf(project, size).filter((one) => one.stuck !== null).map((one) => one.session));
  return world.chatsOf(project, size).map(({ chat, workspace }): Chat => {
    const s = chat.session;
    const told = states.get(s)!;
    const state: State = told.asking ? "needs" : told.needs_you ? "failed" : stuck.has(s) ? "stuck"
      : told.state === "running" ? "working" : REST[(s / 3) % REST.length | 0];
    const again = state === "working" && project === 0 && /legacy table|before and after pictures$/.test(chat.name) ? 6 : undefined;
    const ago = `${2 + (s * 7) % 50} min ago`;
    return {
      id: idOf(project, s), project, name: chat.name, who: chat.persona ?? "steward", ws: workspace,
      from: chat.from?.chat == null ? undefined : idOf(project, chat.from.chat),
      state, news: state === "ended" && chat.from?.chat == null,
      again, doing: again ? `Same step again, ${again} times` : state === "working" ? DOING[s % DOING.length] : state === "ended" ? `Finished ${ago}` : SAID[state][0].toUpperCase() + SAID[state].slice(1),
      open: s % 9 === 0, context: 20 + (s * 13) % 62, harness: chat.harness ?? undefined,
      held: [
        ...(noticed.get(s)?.mode ? ["It runs in Accept edits, though Ask first is set"] : []),
        ...(noticed.get(s)?.sign_in ?? []).map((one) => `Its sign-in to ${one.host} ended`),
        ...(noticed.get(s)?.memory_ended ? ["Two of its programs were ended for memory"] : []),
        ...(told.refusals ?? []),
      ],
    };
  });
}

/** The chats of the project itself, in no workspace. */
export const rootChats = (): Chat[] => ([["Write down how we name branches", "steward", "idle", "Waits for your next words"], ["Which skills do we share?", world.PERSONAS[1], "ended", "Finished 3 h ago"], ["Look over the personas", "steward", "hibernated", "Hibernated"]] as const)
  .map(([name, who, state, doing], at) => ({ id: idOf(0, 8001 + at), project: 0, name, who, ws: world.ROOT, state, news: false, doing, context: 24 + at * 9 }));
/** The project's own files. */
export const ROOT_FILES: File[] = [
  { name: "personas", under: [{ name: "steward", under: [{ name: "persona.md" }] }, { name: "writer", under: [{ name: "persona.md" }] }] },
  { name: "skills", under: [{ name: "review", under: [{ name: "SKILL.md" }] }] },
  { name: "memory", under: [{ name: "branches.md", changed: true }, { name: "prices.md" }] },
  { name: "purlis.toml", changed: true }, { name: "README.md" },
];

export function asksIn(project: number, size: Size): Ask[] {
  return world.asksWaiting(project, size).map((one, at): Ask => {
    const base = { id: `${project}/${one.ask}`, project, chat: idOf(project, one.session as number), age: at === 0 ? "now" : `${at * 9} min` };
    const says = one.says ?? "";
    const exact = says.replace(/^(Run|Edit): /, "");
    if (says.startsWith("Run:")) return { ...base, kind: "permission", asks: "Run the migration on staging?", exact };
    if (says.startsWith("Edit:")) return { ...base, kind: "permission", asks: "Change how split invoices round?", exact };
    if (says.startsWith("Delete")) return { ...base, kind: "delete", asks: "Delete 214 files that git does not keep?", exact: "rm -r build/old-pictures" };
    return { ...base, kind: one.source === "task-question" ? "reply" : "question", asks: says, more: (one as { last_message?: string }).last_message };
  });
}

export const updatesIn = (project: number, size: Size) =>
  world.updatesOf(project, size).map((one, at) => ({
    id: one.key, chat: idOf(project, one.session as number), name: one.chain[0], says: one.says ?? "", read: one.read ?? false,
    wrong: /fail|stuck|refused/.test(String(one.kind)), when: at < 2 ? `${12 + at * 40} min` : at < 24 ? `${at} h` : `${(at / 24) | 0} d`,
  }));
/** What went wrong and nobody has read: the bell has a dot for it. */
export const BLOCKER = { id: "doctor", wrong: true, subject: "Doctor", detail: "Doctor found 1 blocker: no chat can start on runner-2.", way: "Open Doctor" };
/** Which version the project asks for: it was a dialog of its own. */
const PIN = { id: "pin", wrong: false, subject: "The project pins purlis 1.4.0", detail: "This purlis is 1.3.2.", way: "See the update" };
export const noticesIn = (size: Size) => [...(size.noise ? [BLOCKER, PIN] : []), ...world.alertsOf(size).map((one, at) => ({
  id: `n${at}`, wrong: one.severity === "fail", subject: one.subject, detail: one.detail,
  way: ["Add an email address", "Save again", "Review the hosts", "Shorten the memory", "Link the skills"][at],
}))];
export const DAYS: [string, number][] = [["Today", 1], ["Yesterday", 1], ["Earlier", 99]];
export const memoriesIn = (size: Size) => world.MEMORIES.slice(0, size.noise ? 21 : 7).map((text, at) => ({ id: `m${at}`, text, day: at === 0 ? "Today" : at === 1 ? "Yesterday" : "Earlier", when: at < 2 ? "" : `${at + 1} Dec` }));
export const todosIn = (size: Size) => [...world.MEMORIES].reverse().slice(0, size.noise ? 14 : 5).map((text, at) => ({ id: `t${at}`, text }));
export const sessionsIn = (size: Size) => world.MEMORIES.slice(4, size.noise ? 22 : 9).map((text, at) => ({ id: `s${at}`, text, who: world.PERSONAS[at % 7], when: `${at + 1} d` }));
export const SKILLS = ["Review a pull request", "Write a release note", "Tidy the memory", "Explain a repo", "Plan a migration", "Take before and after pictures"];

/** `pushed`: how often, and when last. */
export type Branch = { name: string; changed: number; stale?: boolean; pushed?: string };
export const BRANCHES: Record<string, Branch[]> = {
  storefront: [
    { name: "basket-survives-a-reload", changed: 3, pushed: "Pushed once, 09:12" }, { name: "half-even-rounding-with-carry", changed: 0 },
    { name: "retire-old-webhook", changed: 0 }, { name: "search-shards", changed: 2 },
    { name: "invitation-first-run", changed: 0, stale: true }, { name: "date-picker-trial", changed: 0 },
    { name: "parcel-map-flicker", changed: 5 },
  ],
  "ledger-service": [{ name: "split-invoices", changed: 1 }, { name: "carry-the-rest", changed: 0 }],
  "parcel-api": [{ name: "drag-two-people", changed: 0 }], "design-kit": [{ name: "empty-states", changed: 3 }],
};
const WORKS_ON: [RegExp, string][] = [[/basket survive/, "basket-survives-a-reload"], [/search index/, "search-shards"], [/parcel map/, "parcel-map-flicker"], [/split invoices/, "split-invoices"], [/empty states/, "empty-states"], [/First-run/, "invitation-first-run"], [/old webhook/, "retire-old-webhook"]];
export const branchNamed = (name: string) => Object.values(BRANCHES).flat().find((one) => one.name === name);
/** The branch a chat the person started works on. */
const cut = (chat: Chat) => (chat.began ?? chat.name).toLowerCase().split(/[^a-z0-9]+/).filter(Boolean).slice(0, 5).concat(chat.nth ? [String(chat.nth)] : []).join("-") || "new-branch";
/** The name a new chat's branch has from its first words on, before anything is changed on it. */
export const cutFor = (chat: Chat) => (chat.here || chat.name === "New chat" ? undefined : chat.at && !chat.at.own ? chat.at.from : cut(chat));
export const branchOf = (chat: Chat | undefined): Branch | undefined => chat?.here ? undefined : chat?.edited && chat.at && !chat.at.own ? { name: chat.at.from, changed: 1 } : chat?.edited ? { name: cut(chat), changed: 1 } : (chat && !/:new\d+$/.test(chat.id) && chat.from === undefined && chat.project === 0 ? branchNamed(WORKS_ON.find(([is]) => is.test(chat.began ?? chat.name))?.[1] ?? "") : undefined);
export type File = { name: string; under?: File[]; changed?: boolean };
export const FILES: File[] = [
  { name: "src", under: [
    { name: "basket", under: [{ name: "keep.ts", changed: true }, { name: "keep.test.ts", changed: true }, { name: "price.ts" }, { name: "BasketLine.tsx" }] },
    { name: "search", under: [{ name: "shards.ts" }, { name: "rank.ts" }] },
    { name: "invoice", under: [{ name: "round.ts" }, { name: "split.ts" }, { name: "InvoiceTable.tsx" }] },
    { name: "main.tsx" }, { name: "routes.ts" },
  ] },
  { name: "docs", under: [{ name: "basket.md" }, { name: "release.md" }] },
  { name: "package.json" }, { name: "README.md" },
];

/** What a new chat's terminal shows. */
export const freshScreen = "\x1b[2mClaude Code, in checkout-flow. Say what to do.\x1b[0m\r\n\r\n> ";
const MORE = ["Show me the failing test before you change anything.", "Keep what is there readable for a week.", "Stop and ask when a name is not clear.", "Leave the other packages as they are."];
/** What the person began a chat with. Its name is the first line of it. */
export const wroteFirst = (chat: Chat) => {
  if (chat.from !== undefined || chat.id.includes("new") || chat.id.startsWith("page:")) return null;
  const n = Number(chat.id.split(":")[1]);
  return { says: `${chat.began ?? chat.name}. ${MORE[n % MORE.length]}`, when: `${String(8 + (n % 9)).padStart(2, "0")}:${String((n * 7) % 60).padStart(2, "0")}` };
};
/** What a chat asks stands in its terminal too, in the same words, and nothing else does. */
export const screenFor = (chat: Chat, asks = "") =>
  chat.id.includes("new") ? freshScreen : world.screenOf(chat.began ?? chat.name, chat.state === "working" ? "running" : chat.state, asks).replace(chat.began ?? chat.name, wroteFirst(chat)?.says ?? chat.name);

export type Bit = { text: string; bold?: boolean; faint?: boolean; colour?: string };
const COLOURS: Record<string, string> = { "31": "red", "32": "green", "33": "yellow", "36": "cyan" };
/** The invented screen's colour codes, as spans. */
export function bits(screen: string): Bit[] {
  const out: Bit[] = [];
  let now: Omit<Bit, "text"> = {};
  // eslint-disable-next-line no-control-regex
  for (const part of screen.replaceAll("\r\n", "\n").split(/(\x1b\[\d+m)/)) {
    const code = part.startsWith("\x1b") ? part.slice(2, -1) : null;
    if (code === null) { if (part) out.push({ ...now, text: part }); continue; }
    now = code === "0" ? {} : code === "1" ? { ...now, bold: true } : code === "2" ? { ...now, faint: true } : { ...now, colour: COLOURS[code] };
  }
  return out;
}

/** What it is called where a person reads it: a chat without a name says so, and what it was asked first. */
/** Its program runs again after a stop, and its turn did not end: it waits for the person's word. Row, tab and every count read this. */
export const BACK = "Back, waits for you";
export const isBack = (chat: Chat | undefined) => chat !== undefined && chat.state === "idle" && chat.doing === BACK;
export const called = (one: Pick<Chat, "id" | "name">, wrote: Record<string, { says: string }> = {}) => one.name.trim() || (wrote[one.id] ? `No name: ${wrote[one.id].says}` : "No name");

/** How full a chat's context is, its cache at the last turn, and what was read again. The core's own thresholds (`usage.rs`):
 *  context from 50 is a warning and from 80 bad; cache under 80 a warning, under 50 bad. Some chats have none yet. */
export type Gauge = { full: number; cache: number; rebuilds: number; again: string; cold: number };
export function gaugeOf(chat: Chat): Gauge | null {
  const n = Number(chat.id.split(":")[1]);
  if (!Number.isFinite(n) || chat.context <= 0 || n % 11 === 7) return null;
  const cold = n % 13 === 9;
  return { full: chat.context, cache: cold ? 12 + (n % 30) : 81 + (n * 7) % 17, rebuilds: cold ? 3 : n % 4 === 0 ? 1 : 0, again: cold ? "412k" : "96k", cold: cold ? 2 : 0 };
}
export const fullTone = (full: number) => (full < 50 ? undefined : full < 80 ? "warn" : "bad");
export const isCold = (gauge: Gauge) => gauge.cache < 50;
export const startedAt = (chat: Chat) => { const n = Number(chat.id.split(":")[1]); return Number.isFinite(n) ? `Today, ${String(8 + n % 6).padStart(2, "0")}:${String((n * 17) % 60).padStart(2, "0")}` : "Just now"; };
/** The repo and the branch a chat works on, where it has one. */
export const worksOn = (chat: Chat): [string, string] | undefined => { const branch = branchOf(chat); return branch && [Object.keys(BRANCHES).find((repo) => BRANCHES[repo].includes(branch)) ?? chat.at?.repo ?? chat.ws, branch.name]; };
