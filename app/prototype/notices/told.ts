// PROTOTYPE (#10909), throwaway: never merged. What a terminal has been told since its first screen, kept by its chat, so that
// going to another workspace and back loses nothing (152 S2). And the one scripted answer of a new chat (152 M5): it reads, edits
// one file, asks to run the tests, and ends. Interrupted it stops where it is, and the next words go on from there.
import { editIn, isFolder, linesOf } from "../whole/folder";
import type { Terminal } from "@xterm/xterm";
import { get, say, set, wrote, heldBack } from "../whole/store";
import { add, listen, make, q } from "./queue";

export const dim = (text: string) => `\x1b[2m${text}\x1b[0m`;
const E = "\x1b[", dot = `${E}32m●${E}0m`;
/** By chat: all that was written after its first screen, and the words that are not sent yet. */
export const told = new Map<string, string>();
export const lines = new Map<string, string>();
/** Its terminal while it is in sight. */
export const shown = new Map<string, Terminal>();
export function tell(id: string, text: string) {
  told.set(id, (told.get(id) ?? "") + text);
  shown.get(id)?.write(text);
}
/** The scripted answer writes over the empty prompt, and gives the words typed meanwhile back under it. */
/** The last thing it said itself, in plain letters: "It says" repeats this and nothing else. */
const spoke = new Map<string, string>();
export function answer(id: string, text: string) { if (text.startsWith(dot)) spoke.set(id, text.slice(dot.length).replace(/\x1b\[\d*m/g, "").replace(/\s*\r\n\s*/g, " ").trim()); tell(id, `\r${E}K${text}\r\n\r\n> ${lines.get(id) ?? ""}`); }

/** Where each chat's answer stands, and what waits to come next. */
const at = new Map<string, { step: number; next?: number; asked?: string }>();
const isNew = (id: string) => /:new\d+$/.test(id);
const FILE = "src/theme.ts";
const change = (id: string, to: object) => set((s) => (s.chats[id] ? { chats: { ...s.chats, [id]: { ...s.chats[id], ...to } } } : {}));
const hasCode = () => { const code = get().first?.code; return code === undefined || code === "repo" || code === "added" || code === "folder"; };
/** The file it changes: in a folder without a repo one of the folder's own, or a new one. */
const fileOf = (id: string) => (isFolder(get()) || get().chats[id]?.here ? get().first?.files?.find((one) => !one.under)?.name ?? "notes.md" : FILE);
const STEPS: [number, (id: string) => void][] = [
  [1200, (id) => answer(id, `${dot} I'll look at how it is done now.\r\n\r\n${get().chats[id]?.here && !get().first?.files?.length ? "The folder is empty, so I start a file." : `${dot} Read ${fileOf(id)} ${dim(`(${isFolder(get()) ? (get().texts[fileOf(id)] ?? "").split("\n").length : 48} lines)`)}`}`)],
  [1600, (id) => {
    if (isFolder(get())) {
      const edit = editIn(id, fileOf(id), get().wrote[id]?.says ?? ""), all = linesOf(edit.before, edit.after).flatMap((one) => one.lines), n = (sign: string) => all.filter((one) => one[0] === sign).length;
      answer(id, `${dot} Edit ${edit.file}\r\n  ${dim([[n("+"), "added"], [n("-"), "removed"]].filter(([many]) => many).map(([many, how]) => `${many} ${many === 1 ? "line" : "lines"} ${how}`).join(", "))}`);
      set((s) => ({ sawFiles: s.sawFiles.filter((one) => one !== id) }));
    } else answer(id, `${dot} Edit ${fileOf(id)}\r\n  ${dim("3 lines added")}`);
    change(id, { edited: fileOf(id), ran: undefined });
    // What an earlier run said is of other files now.
    set((s) => (s.fin[id] ? { fin: { ...s.fin, [id]: { ...s.fin[id], proof: undefined, output: undefined } } } : {}));
  }],
  [1400, (id) => {
    // Without a repo there is no branch and there are no tests: it says where the change is, and ends.
    if (isFolder(get()) && !get().chats[id]?.here) { answer(id, `${dot} The change to ${fileOf(id)} is on this chat's own branch. The file in your folder is as it was, until you merge.`); return ends(id); }
    if (get().chats[id]?.here) { answer(id, `${dot} The change is in ${fileOf(id)}, in this folder. Read it, or tell me what to do next.`); return ends(id); }
    const ask = { ...make("permission", id, get().chats[id].project), command: "npm test", q: "Run `npm test`?", short: "Run npm test" };
    at.get(id)!.asked = ask.id;
    answer(id, `${dot} I'd like to run the tests.\r\n  ${dim("npm test")}`);
    add(ask);
  }],
  [2200, (id) => { change(id, { ran: "passed" }); answer(id, `${dot} 12 passed. The change is on this chat's branch. Read it, or tell me what to do next.`); ends(id); }],
];
/** Its turn is over, and its program is not: it is to read, whoever began it, and its prompt takes the next words (157a, 160 M2). */
const ends = (id: string) => {
  at.set(id, { step: STEPS.length });
  change(id, { state: "ended", doing: "Finished just now", news: true, spoke: spoke.get(id) });
  set((s) => (s.fin[id]?.says ? { fin: { ...s.fin, [id]: { ...s.fin[id], says: undefined } } } : {}));
  const { chats, wrote: last } = get(), chat = chats[id];
  if (chat) set((s) => ({ sawFiles: s.sawFiles.filter((one) => one !== id), past: [{ says: `${chat.name} finished`, second: last[id] ? `You had written: “${last[id].says}”` : undefined, at: Date.now(), project: chat.project, chat: id }, ...s.past].slice(0, 60) }));
};
function goes(id: string) {
  const now = at.get(id);
  if (!now || now.step >= STEPS.length) return;
  clearTimeout(now.next);
  now.next = window.setTimeout(() => {
    // Interrupted, ended or stopped: it stays where it is.
    if (get().chats[id]?.state !== "working") return;
    const [, does] = STEPS[now.step];
    now.step += 1;
    does(id);
    // After its ask it waits for the answer.
    if (now.asked === undefined) goes(id);
  }, STEPS[now.step][0]);
}
listen(() => {
  for (const [id, now] of at) {
    const end = now.asked === undefined ? undefined : q().ended.find((one) => one.ask.id === now.asked);
    if (!end) continue;
    now.asked = undefined;
    if (/^(Not|No|Denied|Refused)/i.test(end.says) || end.how !== "answered") { change(id, { ran: end.how === "answered" ? "denied" : "never" }); answer(id, `${dot} I did not run it. The change is on this chat's branch, untested.`); setTimeout(() => ends(id), 0); } else { change(id, { state: "working", doing: "Running npm test" }); goes(id); }
  }
});
/** The person sent a line. What a chat cannot take yet stays in its prompt. */
export function sent(id: string): boolean {
  const { first } = get(), says = lines.get(id) ?? "";
  if (first?.chat === id && first.harness !== "ready") {
    if (first.harness === "out") signIn(id);
    return false;
  }
  // Nothing that was typed is dropped: what cannot go now stays in the prompt, and that is said.
  if (says.trim() !== "" && heldBack(get(), get().chats[id])) { say("Chats are stopped, so your words wait in its prompt. Press Let chats start, at the foot of the window"); return false; }
  lines.delete(id);
  tell(id, "\r\n");
  if (says.trim() === "") { tell(id, "> "); return true; }
  const was = get().chats[id]?.state;
  wrote(id, says, true);
  tell(id, "\r\n> ");
  if (!isNew(id)) {
    if (was === "needs") answer(id, dim("It reads this once you have answered what it asks."));
    else if (["working", "stuck", "waiting", "cant-tell"].includes(was)) setTimeout(() => answer(id, dim("It reads this at its next step.")), 600);
    else setTimeout(() => { if (get().chats[id]?.state !== "working") return; answer(id, `${dot} Done, as you asked. Tell me what to do next.`); ends(id); }, 3000);
    return true;
  }
  // A repo is being added, or is still to be chosen: the words are held, and go by themselves once it is there (177 S4).
  if (["adding", "many"].includes(first?.code ?? "")) {
    change(id, { state: "idle", doing: "Waits for a repo" });
    answer(id, dim(first!.code === "many" ? "Held until you choose a repo below." : "Held until the repo is here."));
    const wait = window.setInterval(() => {
      if (!get().chats[id] || !get().first) return clearInterval(wait);
      if (!hasCode()) return undefined;
      clearInterval(wait); at.set(id, { step: 0 }); change(id, { state: "working", doing: "Thinking" }); return goes(id);
    }, 300);
    return true;
  }
  if (!hasCode()) { setTimeout(() => { if (get().chats[id]?.state === "working") { answer(id, `${dot} I can talk it through, but there is no code here to change yet. Add a repo, and I'll begin.`); ends(id); } }, 1800); return true; }
  if (isFolder(get()) && !get().chats[id]?.at?.own) change(id, { here: true });
  if (/\bcommit\b/i.test(says) && get().chats[id]?.edited && !get().chats[id]?.here) { setTimeout(() => { if (get().chats[id]?.state !== "working") return; answer(id, `${dot} Committed 1 file on this chat's branch. Nothing is pushed.`); change(id, { committed: true }); ends(id); }, 1600); return true; }
  const now = at.get(id);
  if (!now || now.step >= STEPS.length) at.set(id, { step: 0 });
  goes(id);
  return true;
}
/** Words written elsewhere (the form, an empty tab's line) and sent. */
export function sendTo(id: string, says: string) {
  // What stood in the prompt and was not sent stands there again.
  const kept = lines.get(id);
  if (kept) tell(id, `\r${E}K> `);
  lines.set(id, says);
  tell(id, says.replaceAll("\n", "\r\n  "));
  if (sent(id) && kept) typeTo(id, kept);
}
/** Words that came while it could not take them: they stand in its prompt, in sight or not. */
export function typeTo(id: string, text: string) { lines.set(id, (lines.get(id) ?? "") + text); tell(id, text); }
/** Words the window puts into a prompt: what the person typed there stays, and these begin on a line of their own (177 S3). */
export function addLine(id: string, text: string) {
  const kept = (lines.get(id) ?? "").trimEnd();
  lines.set(id, kept ? `${kept}\n${text}` : text);
  tell(id, kept ? `\r\n  ${text}` : text);
}
/** Its own sign-in, begun by Return as its line says. */
export function signIn(id: string) {
  if (at.get(id)?.next !== undefined) return;
  tell(id, `\r${E}KClaude Code opened its sign-in in your browser.\r\n${dim("Waiting for it…")}\r\n\r\n> ${lines.get(id) ?? ""}`);
  at.set(id, { step: 0, next: window.setTimeout(() => {
    at.delete(id);
    set((s) => ({ first: s.first && { ...s.first, harness: "ready" } }));
    answer(id, "Signed in.");
  }, 2400) });
}
/** Resume of a new chat that was interrupted: its answer goes on. */
export const goesOn = (id: string) => { if (at.has(id) && !heldBack(get(), get().chats[id])) { change(id, { state: "working", doing: "Thinking" }); goes(id); } };
/** The way in begins again: nothing of the last time is left. */
export function forget() { for (const one of at.values()) clearTimeout(one.next); at.clear(); told.clear(); lines.clear(); }
