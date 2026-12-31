// PROTOTYPE (#10909), throwaway: never merged. Work can be moved (160 M5): what a branch, a repo and a file let you do where they stand, and
// "Hand to…", which gives a chat's branch and a summary you can change to another persona. And what a turn used (160 M4).
import { useState } from "react";
import { Dialog } from "../../src/ui/dialog/Dialog";
import { TextArea } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { PERSONAS, PROJECTS } from "../world";
import { branchOf, worksOn, type Chat, type StartsAt } from "./data";
import { byWords, wordsOf, type On } from "../one/ways";
import { get, openChat, say, set, toTerminal } from "./store";
import { openPage } from "./pages";
import { askFor, startWith } from "./dialogs";

// ---- What a turn used. Invented; the core does not know it yet (decided.md) --------------------------------------
export type Turn = { min: number; tokens: number; money?: number };
export function turnOf(chat: Chat | undefined): Turn | undefined {
  if (chat === undefined || chat.state !== "working" || chat.id.includes("new")) return undefined;
  const n = Number(chat.id.split(":")[1]) + 1;
  const min = chat.again ? 47 : 2 + ((n * 17) % 41);
  const tokens = min * (700 + ((n * 137) % 900)) + (chat.again ? 90_000 : 0);
  // Money only where the harness gives it.
  return { min, tokens, money: /codex/i.test(chat.harness ?? "") ? undefined : tokens / 78_000 };
}
export const usedSays = (turn: Turn) => {
  const tokens = turn.tokens < 1000 ? String(turn.tokens) : `${Math.round(turn.tokens / 1000)}k`;
  return turn.money === undefined ? `${tokens} tokens` : `${tokens} tokens, $${turn.money.toFixed(2)}`;
};
export const turnSays = (chat: Chat) => {
  const turn = turnOf(chat);
  return turn && `${turn.min} min, ${usedSays(turn)}`;
};

// ---- Menus ---------------------------------------------------------------------------------------------------------
type Kind = "repo" | "branch" | "file" | "busyFile";
const EDITOR = "Open in your editor", SHELL = "Shell here", CHAT = "Go to its chat", START = "Start a chat here…";
const chatOf = (kind: Kind, id: string) => {
  const branch = kind === "branch" ? id.split("/").at(-1) : kind === "busyFile" ? "basket-survives-a-reload" : undefined;
  return branch === undefined ? undefined : Object.values(get().chats).find((one) => !one.id.startsWith("page:") && branchOf(one)?.name === branch);
};
/** The menu's words: what goes to the work first, then what changes it, what loses something last. */
export const menuFor = (kind: Kind, id: string) => [...(chatOf(kind, id) ? [CHAT] : []), EDITOR, ...(kind === "repo" || kind === "branch" ? [SHELL, START] : []), ...wordsOf(kind)];
export function menuAct(kind: Kind, says: string, id: string, on: On): void {
  const name = id.split("/").at(-1)!;
  if (says === EDITOR) return say(`${name} is open in your editor`, undefined, kind === "repo" || kind === "branch" ? "repos" : undefined);
  if (says === SHELL) return openPage("shell", name);
  if (says === CHAT) { const chat = chatOf(kind, id); if (chat) openChat(chat.id); return; }
  if (says === START) return askFor({ is: "start", at: kind === "repo" ? { repo: id, from: "main", own: true } : { repo: id.split("/")[0], from: name, own: true } });
  byWords(kind, says, on);
}

// ---- Keep versions -------------------------------------------------------------------------------------------------
/** A folder without a repo gets one, on this Mac alone (177 M2). It says before the yes what it does. */
export function KeepVersions({ close }: { close: () => void }) {
  const { first, project } = get(), name = PROJECTS[project], repo = name.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean).join("-") || "project";
  const go = () => { close(); set((s) => ({ first: s.first && { ...s.first, code: "repo", repo } })); say(`Versions of ${name} are kept from now on`); toTerminal(); };
  return (
    <Dialog title={`Keep versions of ${name}?`} subtitle={first?.folder} onClose={close} main={{ children: "Keep versions", onPress: go }}>
      <div className="dg-form">
        <p className="dg-says">purlis makes a Git repo in this folder, with everything in it as the first version. Your files stay as they are. Nothing leaves this Mac.</p>
        <p className="dg-says">From then on each new chat works on a branch of its own, and you can go back to any version. A chat that is open already goes on in the folder itself.</p>
      </div>
    </Dialog>
  );
}

// ---- Hand to… ------------------------------------------------------------------------------------------------------
/** Facts first, then what the chat said: the person reads and changes it before anybody else does. */
function summaryOf(chat: Chat) {
  const place = worksOn(chat), files = branchOf(chat)?.changed ?? 0;
  const work = place ? `The work is on ${place[1]}, in ${place[0]}, with ${files === 1 ? "1 changed file" : `${files} changed files`}.` : "It changed no files.";
  return [`Go on with: ${chat.name}.`, work, "Done: the old key is read and 38 of 39 tests pass.", "Open: one test expects 3 items and gets 0."].join("\n");
}
export function HandTo({ id, close }: { id: string; close: () => void }) {
  const chat = get().chats[id], place = worksOn(chat);
  const others = PERSONAS.filter((one) => one !== chat.who);
  const [who, setWho] = useState(others[0]);
  const [says, setSays] = useState(() => summaryOf(chat));
  const at: StartsAt = place ? { repo: place[0], from: place[1], own: false } : { repo: "storefront", from: "main", own: true };
  const start = () => {
    if (says.trim() === "") return;
    close();
    startWith(says, chat.name, at, who);
  };
  const where = place ? `A new chat goes on with ${place[1]}, in ${place[0]}.` : "A new chat starts on a branch of its own.";
  const stays = chat.state === "working" ? "The first chat is working. Stop it first, or both may change the same files." : "The first chat stays as it is.";
  return (
    <Dialog
      title="Hand to another persona" subtitle={chat.name} onClose={close} initialFocus="field"
      main={{ children: `Hand to ${who}`, unavailable: says.trim() === "", byReturn: false, byChord: true, onPress: start }}
    >
      <div className="dg-form">
        <div className="dg-field"><span aria-hidden="true">Persona</span><Select aria-label="Persona" value={who} options={others.map((one) => ({ value: one, label: one }))} onValueChange={setWho} /></div>
        <TextArea label="What it is told" value={says} onChange={setSays} rows={5} help="Written from this chat. Change what is not right." />
        <p className="dg-says">{where} {stays}</p>
      </div>
    </Dialog>
  );
}
