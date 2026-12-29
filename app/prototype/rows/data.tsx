// PROTOTYPE (#10913), throwaway: never merged. What the rows page draws: the busy window's own
// invented chats, updates and notices, and a few lists written for one question each.
import { File, FileText, Folder, FolderOpen } from "lucide-react";
import { STATES, type State } from "../calm/Shape";
import type { Node } from "../calm/parts";
import { SCENES } from "../scenes";
import * as world from "../world";

const SIZE = SCENES.busy.size;
const states = new Map(world.statesOf(0, SIZE).map((one) => [one.session, one]));
const stuck = new Set(world.noticedOf(0, SIZE).filter((one) => one.stuck).map((one) => one.session));

function stateOf(session: number, reported: boolean): State {
  const one = states.get(session);
  if (stuck.has(session)) return "stuck";
  if (one?.asking) return "needs";
  if (one?.needs_you) return "failed";
  if (one?.state === "running") return "working";
  if (reported) return "ended";
  return session % 9 === 0 ? "waiting" : session % 12 === 0 ? "hibernated" : session % 5 === 0 ? "cant-tell" : "idle";
}

/** The chats of the busy window's first workspaces, as the tree it draws. */
export function chats(workspaces = 2): Node[] {
  const roots: Node[] = [];
  const path: Node[] = [];
  for (const one of world.chatsOf(0, SIZE)) {
    if (!world.WORKSPACES.slice(0, workspaces).includes(one.workspace)) continue;
    const s = one.chat.session;
    const state = stateOf(s, one.chat.from?.reported === true);
    const node: Node = {
      id: String(s), name: one.chat.name, who: one.chat.persona ?? "steward", state,
      news: (state === "ended" && s % 4 === 0) || s === 7,
      fact: state === "needs" ? `${3 + ((s * 7) % 50)}m` : undefined,
      under: [],
    };
    path.length = one.depth;
    (one.depth === 0 ? roots : path[one.depth - 1].under!).push(node);
    path[one.depth] = node;
  }
  return roots;
}

/** Each of the nine states once, as short and as long names, new and not. */
export const nine = (stem: string): Node[] =>
  STATES.map((state, at) => ({
    id: `${stem}${state}`, who: ["writer", "devops", "builder", "steward", "reviewer", "analyst", "writer-west", "wide-web", "accessibility-specialist"][at], state,
    name: ["Rename the column", "Run the suite on the older runtime", "Port the last eleven fixtures", "Measure the cold start", "Address form", "Update the runbook", "Read the vendor's changelog", "Nightly rebuild is slow", "Quarterly numbers"][at],
    fact: state === "needs" ? "12m" : undefined,
    news: state === "ended",
  }));

/** Names that are hard to fit, five levels, two folds. */
export const hard: Node[] = [
  {
    id: "h1", who: "analyst", state: "waiting", name: "First-run screens for people who arrive from an invitation link and have no account yet",
    under: [
      { id: "h2", who: "writer", state: "working", name: "half-even-rounding-with-carry-for-split-invoices", under: [
        { id: "h3", who: "devops", state: "working", name: "Read the vendor's changelog since March", under: [
          { id: "h4", who: "reviewer", state: "needs", fact: "4m", name: "Second reading of the ledger diff", under: [
            { id: "h5", who: "builder", state: "idle", name: "A fifth level: said, and drawn at the fourth" },
          ] },
        ] },
      ] },
      { id: "h6", who: "steward", state: "ended", name: "Überprüfung der Rechnungsrundung für geteilte Rechnungen" },
      { id: "h7", who: "builder", state: "working", name: "Fix", under: [
        { id: "h8", who: "writer", state: "ended", name: "Write the failing test first" },
        { id: "h9", who: "devops", state: "needs", name: "Bisect the slow commit" },
        { id: "h10", who: "writer", state: "ended", name: "Take the pictures" },
      ] },
    ],
  },
  { id: "h11", who: "writer", state: "ended", name: "Tidy the empty states", under: [
    { id: "h12", who: "writer", state: "ended", name: "List them" },
    { id: "h13", who: "writer", state: "ended", name: "Word them" },
    { id: "h14", who: "writer", state: "ended", name: "Draw them" },
  ] },
];

/** 520 chats, four levels, most of them over. */
export function many(): Node[] {
  const names = world.MEMORIES;
  let at = 0;
  const one = (depth: number): Node => {
    const n = at++;
    const roll = (n * 7919) % 100;
    const state: State = roll < 60 ? "ended" : roll < 74 ? "working" : roll < 80 ? "waiting" : roll < 86 ? "idle" : roll < 90 ? "needs" : roll < 92 ? "failed" : roll < 93 ? "stuck" : roll < 97 ? "hibernated" : "cant-tell";
    return { id: `m${n}`, name: names[(n * 13) % names.length], who: world.PERSONAS[(n * 5) % world.PERSONAS.length], state, fact: state === "needs" ? `${n % 59}m` : undefined,
      under: depth < 3 ? Array.from({ length: [3, 2, 1][depth] }, () => one(depth + 1)) : undefined };
  };
  const out: Node[] = [];
  while (at < 520) out.push(one(0));
  return out;
}

export type Line = { id: string; who?: string; state?: State; name: string; why: string; at: string; news: boolean; day: string; way?: string; wrong?: boolean };
const KIND: Record<string, [State, string]> = {
  "task-done": ["ended", "Finished: the failing test is written"], "turn-finished": ["idle", "Finished its turn, work left for you"],
  "task-failed": ["failed", "Could not start: its database never answered"], "report-sent": ["ended", "Reported: eleven fixtures ported, one left"],
  resumed: ["working", "Resumed where it was"], "merge-to-check": ["ended", "Merged while you were away"],
  "refused-away": ["idle", "Refused: a write outside the project"], stuck: ["stuck", "Has said nothing for 40 minutes"],
};
export const updates: Line[] = world.updatesOf(0, SIZE).map((one, at) => {
  const chat = world.chatsOf(0, SIZE).find((had) => had.chat.session === one.session)!.chat;
  const [state, why] = KIND[one.kind] ?? ["idle", one.says];
  const hours = 0.2 + at * 0.9;
  return { id: one.key, who: chat.persona ?? "steward", state, name: chat.name, why, news: at < 6,
    at: hours < 1 ? `${Math.round(hours * 60)}m` : hours < 24 ? `${Math.floor(hours)}h` : `${Math.floor(hours / 24)}d`, day: hours < 9 ? "Today" : hours < 33 ? "Yesterday" : "Earlier" };
});
export const notices: Line[] = [
  { id: "n1", name: "The project is not saved", why: "The forge refused the push. Your changes are on this machine", at: "5h", news: true, day: "Went wrong", way: "Save again", wrong: true },
  { id: "n2", name: "Compare three date pickers did not start", why: "Its folder is gone. It is tried again at the next launch", at: "now", news: true, day: "Went wrong", way: "Open its log", wrong: true },
  { id: "n3", name: "Commits have no email address", why: "The forge can't tell whose they are", at: "1d", news: false, day: "To set right", way: "Set it" },
  { id: "n4", name: "Two hosts are not allowed yet", why: "Installs may fail", at: "2d", news: false, day: "To set right", way: "Review" },
  { id: "n5", name: "Memory of billing-and-invoices-migration-to-the-new-ledger is long", why: "412 notes. Chats read less of it each time", at: "3d", news: false, day: "To set right", way: "Tidy it" },
  { id: "n6", name: "Nine skills are not linked", why: "Chats started from a terminal don't have them", at: "8d", news: false, day: "To set right", way: "Link them" },
];

const folder = <Folder aria-hidden="true" />;
const open = <FolderOpen aria-hidden="true" />;
const file = <File aria-hidden="true" />;
const text = <FileText aria-hidden="true" />;
export const files: Node[] = [
  { id: "design-kit", name: "design-kit", icon: folder, iconOpen: open, under: [{ id: "dk1", name: "tokens.json", icon: file }] },
  { id: "ledger", name: "ledger-service", icon: folder, iconOpen: open, fact: "2 changed", under: [
    { id: "l-src", name: "src", icon: folder, iconOpen: open, under: [
      { id: "l-r", name: "rounding", icon: folder, iconOpen: open, under: [
        { id: "l-r1", name: "half-even-with-carry-for-split-invoices.ts", icon: file, fact: "changed" },
        { id: "l-r2", name: "index.ts", icon: file },
        { id: "l-r3", name: "rounding.test.ts", icon: file, fact: "new" },
      ] },
      { id: "l-m", name: "main.ts", icon: file },
    ] },
    { id: "l-p", name: "package.json", icon: file },
  ] },
  { id: "parcel-api", name: "parcel-api", icon: folder, iconOpen: open, under: [{ id: "p1", name: "routes.ts", icon: file }] },
  { id: "storefront", name: "storefront", icon: folder, iconOpen: open, fact: "6 changed", under: [{ id: "s1", name: "basket.ts", icon: file }] },
  { id: "readme", name: "README.md", icon: text },
  { id: "basket", name: "basket.ts", icon: file },
  { id: "styles", name: "styles.css", icon: file },
];

/** At 201 px a name comes before its fact: a number, or one letter. */
export const short = (nodes: Node[]): Node[] =>
  nodes.map((one) => ({ ...one, fact: one.fact?.replace(" changed", "").replace("changed", "M").replace("new", "A"), under: one.under && short(one.under) }));

/** Every row with rows under it. */
export function parents(nodes: readonly Node[]): string[] {
  return nodes.flatMap((one) => (one.under?.length ? [one.id, ...parents(one.under)] : []));
}
export function find(nodes: readonly Node[], id: string | undefined): Node | undefined {
  for (const one of nodes) {
    if (one.id === id) return one;
    const below = find(one.under ?? [], id);
    if (below) return below;
  }
  return undefined;
}
export const change = (nodes: readonly Node[], id: string, to: Partial<Node>): Node[] =>
  nodes.map((one) => ({ ...one, ...(one.id === id ? to : {}), under: one.under && change(one.under, id, to) }));
