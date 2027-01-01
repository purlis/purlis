// PROTOTYPE (#10909), throwaway. One source for two questions (points.md 47.1, 47.3, 47.4): what is only on this Mac, and what a Quit ends. Repos, its menu,
// Command K, closing a chat, Quit and Restart all read it here, and the number of chats is the one that Stop has.
import { aheadOf, commitsOf, truthOf } from "../whole/finished";
import { branchOf } from "../whole/data";
import { wouldStop, type S } from "../whole/store";

const some = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
/** Main's own merges that no remote has. */
export const mainSays = (s: S) => (aheadOf(s) > 0 ? `main, ${aheadOf(s)} to push` : undefined);
/** What a chat's branch has that main does not. */
export function notInMain(s: S, id: string): string | undefined {
  const chat = s.chats[id], branch = chat && branchOf(chat)?.name;
  if (!chat || !branch || id.startsWith("page:") || chat.state !== "ended") return undefined;
  const t = truthOf(s, id);
  if (t.discarded || t.gone || t.merged === "all" || t.piece.files.length === 0) return undefined;
  const loose = t.loose.length, n = commitsOf(s, id) - (loose > 0 && loose === t.piece.files.length ? 1 : 0);
  return [n > 0 && `${some(n, "commit")} on ${branch} ${n === 1 ? "is" : "are"} not in main`, loose > 0 && `${some(loose, "file")} ${loose === 1 ? "is" : "are"} not committed`].filter(Boolean).join(", and ") || undefined;
}
/** Invented: runner-1 has the first four tasks at work. What runs there needs no Mac. */
export function endsOf(s: S): { now: string[]; on: string[] } {
  const all = wouldStop(s, false), on = s.first ? [] : all.filter((id) => s.chats[id].state === "working" && s.chats[id].from !== undefined).slice(0, 4);
  return { now: all.filter((id) => !on.includes(id)), on };
}
/** What nobody else has, one line each, for the question before a Quit. */
export function onlyHere(s: S): { text: string; says?: string }[] {
  const merges = aheadOf(s);
  return [
    ...(merges ? [{ text: "main", says: `${some(merges, "merge")} not pushed` }] : []),
    ...s.order.filter((id) => s.chats[id]?.project === s.project).flatMap((id) => { const says = notInMain(s, id); return says ? [{ text: s.chats[id].name, says }] : []; }),
  ];
}
