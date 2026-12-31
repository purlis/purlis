// PROTOTYPE (#10909), throwaway: never merged. Work can be moved (160 M5): what a branch, a repo and a file let you do where they stand, and
// "Hand to…", which gives a chat's branch and a summary you can change to another persona. And what a turn used (160 M4).
import { clockOf, differs, goBack, keepVersion, linesOf, textsOf } from "./folder";
import { useState } from "react";
import { Dialog } from "../../src/ui/dialog/Dialog";
import { Button } from "../../src/ui/button/Button";
import { useAll } from "./ui";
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
  const { first, project, versions } = useAll(), name = PROJECTS[project];
  if (versions) return <Versions close={close} />;
  const go = () => { close(); if (!first) set({ texts: textsOf([{ name: "refund.md" }]) }); keepVersion("When you began to keep versions", undefined, Object.keys(get().texts)); say(`Versions of ${name} are kept from now on`); toTerminal(); };
  return (
    <Dialog title={`Keep versions of ${name}?`} subtitle={first?.folder} onClose={close} main={{ children: "Keep versions", onPress: go }}>
      <div className="dg-form">
        <p className="dg-says">purlis makes a Git repo in this folder and keeps a version before each change. Chats go on working in the folder itself. Nothing leaves this Mac.</p>
        <p className="dg-says">Your files stay as they are. You can look at each version, and go back to it.</p>
      </div>
    </Dialog>
  );
}
/** Every version of the folder, newest first: when, which chat, how many files. Going back keeps what stands there first. */
function Versions({ close }: { close: () => void }) {
  const s = useAll(), all = s.versions ?? [], [look, setLook] = useState<string | null>(null);
  return (
    <Dialog title={`Versions of ${PROJECTS[s.project]}`} subtitle={s.first?.folder} size="wide" onClose={close} cancel={{ children: "Close" }}>
      <ol className="vs">
        {all.map((one, at) => {
          // What came after it, up to the next version or to what stands there now.
          const after = at === 0 ? s.texts : all[at - 1].texts, files = differs(one.texts, after), open = look === one.id;
          return (
            <li key={one.id}>
              <div><time>{clockOf(one.at)}</time><span><b>{one.says}</b><small>{[one.chat && s.chats[one.chat] && !one.says.includes(s.chats[one.chat].name.replace(/…$/, "")) && `By ${s.chats[one.chat].name}`, files.length === 0 ? "Nothing changed after it" : `${files.length} ${files.length === 1 ? "file" : "files"} changed after it`].filter(Boolean).join(", ")}</small></span>
                <Button size="sm" variant="ghost" isDisabled={files.length === 0} aria-expanded={open} aria-label={`Look at ${clockOf(one.at)}, ${one.says}`} onPress={() => setLook(open ? null : one.id)}>Look</Button>
                <Button size="sm" isDisabled={differs(one.texts, s.texts).length === 0} aria-label={`Go back to ${clockOf(one.at)}, ${one.says}`} onPress={() => goBack(one)}>Go back</Button></div>
              {open && files.map((file) => <section key={file} aria-label={file}><h3>{file}</h3>{linesOf(one.texts[file] ?? "", after[file] ?? "").map((hunk) => <ol key={hunk.id} className="pg-code">{hunk.lines.map((line, n) => <li key={n} data-is={line[0] === "+" ? "new" : line[0] === "-" ? "gone" : undefined}><i /><b>{line[0]}</b><code>{line.slice(2) || " "}</code></li>)}</ol>)}</section>)}
            </li>
          );
        })}
      </ol>
    </Dialog>
  );
}
const KEYS: [string, string][] = [["Do or find anything", "⌘K"], ["Go to the next ask", "⌘⇧I"], ["Read, and the next finished chat", "⌘⇧D"], ["Start a chat", "⌘N"], ["New tab", "⌘T"], ["Find in the pane", "⌘F"], ["Chats", "⌘⇧C"], ["Explorer", "⌘⇧E"], ["Search", "⌘⇧F"], ["The next pane", "⌥⌘ and an arrow"], ["The next part of the window", "F6"], ["Undo the last act", "⌘Z"], ["Settings", "⌘,"]];
export const Help = ({ close }: { close: () => void }) => (
  <Dialog title="Help" onClose={close} cancel={{ children: "Close" }}>
    <dl className="pg-sheet">{KEYS.map(([says, key]) => <div key={says} className="pg-fact"><dt>{says}</dt><dd>{key}</dd></div>)}</dl>
  </Dialog>
);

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
