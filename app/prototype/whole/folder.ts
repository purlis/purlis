// PROTOTYPE (#10909), throwaway: never merged. A folder without a repo (attack 28): chats work in the folder itself, purlis keeps a version
// before each turn that changes files, always and in its own place (193), and going back keeps one first, so it can be undone. Nothing here has a branch or a remote.
import type { Chat, File } from "./data";
import type { Changed, Hunk } from "./finished";
import { get, say, set, type S } from "./store";

/** What a chat changed in the folder: the file as it was before its turn, and after it. */
export type Edit = { chat: string; file: string; before: string; after: string; at: number; /** Versions were off: the text before is not known. */ blind?: boolean };
/** The whole folder at one moment, and why it was kept. */
export type Version = { id: string; at: number; says: string; chat?: string; files: string[]; texts: Record<string, string>; /** The edits that were out of the folder then. */ out?: number[]; /** So many were too large to keep. */ left?: number };

const ESSAY = ["# Moving house", "", "We moved in March, with nine boxes and a plant.", "The plant was the last thing out of the old flat and the first thing into the new one.", "", "Every box had a word on it. After a week I had stopped reading them.", "What I looked for was never in the box that said so.", "", "In the end I kept three boxes shut. I still do not know what I own."].join("\n");
const TEXTS: Record<string, string> = {
  "essay.md": ESSAY, "reading-list.md": ["# To read", "", "- A book about maps", "- Letters from an island", "- The one Ann lent me"].join("\n"),
  "drafts/opening.md": ["It began with a list.", "", "The list was longer than the flat."].join("\n"),
  "refund.md": ["# How a refund works", "", "A refund goes back the way the money came. It takes 3 to 5 days.", "Whoever wrote the invoice may refund it, up to 14 days after it was paid.", "The buyer sees \"On its way back\" from the moment the refund is sent."].join("\n"),
};
const walk = (some: File[], at = ""): string[] => some.flatMap((one) => (one.under ? walk(one.under, `${at}${one.name}/`) : [`${at}${one.name}`]));
export const textsOf = (files: File[] = []) => Object.fromEntries(walk(files).map((file) => [file, TEXTS[file] ?? ""]));
export const isFolder = (s: S) => s.first?.code === "folder";
/** Nowhere to push to: a folder that was opened without a repo has no remote. */
export const noRemote = (s: S) => isFolder(s) || s.local;

/** What it writes when it is asked this: a shorter text, another title, or a line more. */
function rewritten(text: string, words: string): string {
  const lines = text.split("\n");
  if (text.trim() === "") return ["# Notes", "", "What was asked for stands here first."].join("\n");
  if (/short|cut|kürz/i.test(words)) { const long = lines.map((line, at) => [line, at] as const).filter(([line, at]) => at > 0 && line.trim() !== ""); const out = new Set(long.filter((_, at) => at % 3 === 1).map(([, at]) => at)); return lines.filter((_, at) => !out.has(at)).join("\n"); }
  if (/title|name|heading/i.test(words)) return ["# Three boxes I never opened", ...lines.slice(1)].join("\n");
  return `${text}\n\nThat is all I would add today.`;
}
/** The turn of a chat in this folder changes one file. A version of what stood there is kept first, unless versions are off in Settings. */
export function editIn(id: string, file: string, words: string): Edit {
  const s = get(), before = s.texts[file] ?? "", apart = s.chats[id]?.at?.own === true, from = apart ? s.edits.filter((one) => one.chat === id && one.file === file).at(-1)?.after ?? before : before;
  const edit: Edit = { chat: id, file, before: from, after: rewritten(from, words), at: Math.max(Date.now(), moment + 1), blind: !s.keeps };
  const keeps = s.keeps && !apart;
  if (keeps) keepVersion(`Before "${words.length > 40 ? `${words.slice(0, 39)}…` : words}"`, id, [file]);
  if (keeps) edit.at = ++moment;
  // A branch of its own holds the change; the folder has it once it is merged.
  set((now) => ({ edits: [...now.edits, edit], ...(apart ? {} : { texts: { ...now.texts, [file]: edit.after } }) }));
  return edit;
}
let made = 0;
/** The last moment that was given away: a version and the edit after it never share one. */
let moment = 0;
export function keepVersion(says: string, chat?: string, files: string[] = []) {
  set((s) => ({ versions: [{ id: `v${++made}`, at: (moment = Math.max(Date.now(), moment + 1)), says, chat, files, texts: s.texts, out: s.out }, ...s.versions] }));
}
export function goBack(version: Version) {
  const s = get(), differ = differs(version.texts, s.texts);
  keepVersion("Before you went back", undefined, differ);
  set({ texts: version.texts, backAt: clockOf(Date.now()), out: [...new Set([...(version.out ?? []), ...s.edits.filter((one) => one.at > version.at).map((one) => one.at)])] });
  say(`Went back to ${clockOf(version.at)}. What stood there is kept as a version`);
}
export const clockOf = (at: number) => new Date(at).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
export const differs = (a: Record<string, string>, b: Record<string, string>) => [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((file) => a[file] !== b[file]);
export const mergeApart = (id: string) => set((s) => ({ texts: { ...s.texts, ...Object.fromEntries(s.edits.filter((one) => one.chat === id).map((one) => [one.file, one.after])) } }));

/** Before and after, line by line, with two lines around what changed. */
export function linesOf(before: string, after: string): Hunk[] {
  const a = before === "" ? [] : before.split("\n"), b = after.split("\n"), n = a.length, m = b.length;
  const len = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i -= 1) for (let j = m - 1; j >= 0; j -= 1) len[i][j] = a[i] === b[j] ? len[i + 1][j + 1] + 1 : Math.max(len[i + 1][j], len[i][j + 1]);
  const all: { text: string; at: number }[] = [];
  let i = 0, j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] === b[j]) { all.push({ text: `  ${a[i]}`, at: j + 1 }); i += 1; j += 1; }
    else if (i < n && (j >= m || len[i + 1][j] >= len[i][j + 1])) { all.push({ text: `- ${a[i]}`, at: j + 1 }); i += 1; }
    else { all.push({ text: `+ ${b[j]}`, at: j + 1 }); j += 1; }
  }
  const near = all.map((_, at) => all.slice(Math.max(0, at - 2), at + 3).some((one) => one.text[0] !== " "));
  const out: Hunk[] = [];
  all.forEach((one, at) => { if (!near[at]) return; if (at === 0 || !near[at - 1]) out.push({ id: `w${at}`, at: "", from: one.at, lines: [] }); out.at(-1)!.lines.push(one.text); });
  return out;
}
/** What changed here while this chat worked, from before its first edit to after its last. */
export function changedHere(s: S, chat: Chat): Changed[] {
  const all_ = s.edits.filter((one) => one.chat === chat.id), kept = chat.here ? all_.filter((one) => !s.out.includes(one.at)) : all_, mine = kept.length ? kept : all_;
  return [...new Set(mine.map((one) => one.file))].map((file) => { const all = mine.filter((one) => one.file === file); return { file, note: all[0].blind ? "No version before this turn: versions are off" : all[0].before === "" ? "New" : undefined, hunks: all[0].blind ? [{ id: "w0", at: "", from: 1, lines: all.at(-1)!.after.split("\n").map((line) => `  ${line}`) }] : linesOf(all[0].before, all.at(-1)!.after) }; }).filter((one) => one.hunks.length > 0);
}
/** Who works in the same folder now: nothing keeps two of them apart. */
export const alsoHere = (s: S, but?: string) => Object.values(s.chats).filter((one) => one.id !== but && one.project === s.project && one.here && ["working", "needs"].includes(one.state));
