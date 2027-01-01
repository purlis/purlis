// PROTOTYPE (#10909), throwaway: never merged. Work can be moved (160 M5): what a branch, a repo and a file let you do where they stand, and
// "Hand to…", which gives a chat's branch and a summary you can change to another persona. And what a turn used (160 M4).
import { noRemote } from "./folder";
import { mainSays } from "../one/onlyhere";
import { useDraft } from "./drafts";
import { KEYLIST } from "../one/keylist";
import { alsoHere, clockOf, differs, goBack, linesOf, type Version } from "./folder";
import { useState } from "react";
import { Dialog } from "../../src/ui/dialog/Dialog";
import { Button } from "../../src/ui/button/Button";
import { useAll } from "./ui";
import { TextArea } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { PERSONAS, PROJECTS } from "../world";
import { branchOf, worksOn, type Chat, type StartsAt } from "./data";
import { byWords, wordsOf, type On } from "../one/ways";
import { keepsBranch } from "../one/real";
import { get, openChat, say, set } from "./store";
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
const PUSH = "Push main…", EDITOR = "Open in your editor", SHELL = "Shell here", CHAT = "Go to its chat", START = "Start a chat here…";
const chatOf = (kind: Kind, id: string) => {
  const branch = kind === "branch" ? id.split("/").at(-1) : kind === "busyFile" ? "basket-survives-a-reload" : undefined;
  return branch === undefined ? undefined : Object.values(get().chats).find((one) => !one.id.startsWith("page:") && branchOf(one)?.name === branch);
};
/** The menu's words: what goes to the work first, then what changes it, what loses something last. */
export const menuFor = (kind: Kind, id: string) => [...(chatOf(kind, id) ? [CHAT] : []), EDITOR, ...(kind === "repo" || kind === "branch" ? [SHELL, START] : []), ...(kind === "repo" && id === "storefront" && !noRemote(get()) && mainSays(get()) ? [PUSH] : []), ...wordsOf(kind).filter((one) => kind !== "branch" || !/^Delete/.test(one) || keepsBranch(id.split("/").at(-1)!) === undefined)];
export function menuAct(kind: Kind, says: string, id: string, on: On): void {
  const name = id.split("/").at(-1)!;
  if (says === EDITOR) return say(`${name} is open in your editor`, undefined, kind === "repo" || kind === "branch" ? "repos" : undefined);
  if (says === PUSH) return askFor({ is: "modal", row: 73, name: "main" });
  if (says === SHELL) return openPage("shell", name);
  if (says === CHAT) { const chat = chatOf(kind, id); if (chat) openChat(chat.id); return; }
  if (says === START) return askFor({ is: "start", at: kind === "repo" ? { repo: id, from: "main", own: true } : { repo: id.split("/")[0], from: name, own: true } });
  byWords(kind, says, on);
}

// ---- Versions ------------------------------------------------------------------------------------------------------
/** Every version of the folder, newest first: when, which chat, how many files. Going back says first which files change, keeps what
 *  stands there, and is refused while a chat works. Nothing here is written into the person's folder. */
export function Versions({ close, drop }: { close: () => void; drop?: boolean }) {
  const s = useAll(), all = s.versions, name = PROJECTS[s.project], [look, setLook] = useState<string | null>(null), [to, setTo] = useState<Version | null>(null);
  const files = (n: number) => `${n} ${n === 1 ? "file" : "files"}`, busy = alsoHere(s);
  if (drop) return (
    <Dialog title={`Delete ${all.length === 1 ? "the version" : `the ${all.length} versions`} of ${name}?`} onClose={close} main={{ children: all.length === 1 ? "Delete the version" : `Delete ${all.length} versions`, variant: "danger", onPress: () => { set({ versions: [] }); close(); say(`The versions of ${name} are deleted`); } }}>
      <p className="dg-says">Your files stay as they are. You can't go back to a version after this. There is no undo.</p>
    </Dialog>
  );
  if (to) {
    const change = differs(to.texts, s.texts);
    return busy.length > 0 ? (
      <Dialog key="busy" title="Not while a chat works" onClose={() => setTo(null)} cancel={{ children: "Back" }}>
        <p className="dg-says">“{busy[0].name}”{busy.length > 1 ? ` and ${busy.length - 1} more` : ""} {busy.length > 1 ? "work" : "works"} in this folder now. Go back when {busy.length > 1 ? "they are" : "it is"} done, or stop {busy.length > 1 ? "them" : "it"} first.</p>
      </Dialog>
    ) : (
      <Dialog key="to" title={`Go back to ${clockOf(to.at)}?`} subtitle={to.says} onClose={() => setTo(null)} main={{ children: "Go back", byReturn: false, onPress: () => { goBack(to); setTo(null); } }}>
        <p className="dg-says">{files(change.length)} {change.length === 1 ? "changes" : "change"}. What is here now is kept first.</p>
        <ul className="vs-files">{change.map((file) => <li key={file}>{file}{to.texts[file] === undefined ? <small>goes, it was not there then</small> : s.texts[file] === undefined ? <small>comes back</small> : null}</li>)}</ul>
      </Dialog>
    );
  }
  return (
    <Dialog key="all" title={`Versions of ${name}`} subtitle={s.keeps ? "Versions are kept on this Mac. purlis sends them nowhere." : "Versions are off. You turn them on in Settings."} size="wide" onClose={close} cancel={{ children: "Close" }}>
      {all.length === 0 && <p className="vs-none">No version yet. {s.keeps ? "One is kept before each turn that changes files." : ""}</p>}
      <ol className="vs">
        {all.map((one, at) => {
          // What came after it, up to the next version or to what stands there now.
          const after = at === 0 ? s.texts : all[at - 1].texts, some = differs(one.texts, after), open = look === one.id, same = all.some((two) => two !== one && clockOf(two.at) === clockOf(one.at)), when = same ? new Date(one.at).toLocaleTimeString("en-GB") : clockOf(one.at), now = differs(one.texts, s.texts).length === 0;
          return (
            <li key={one.id}>
              <div><time>{when}</time><span><b>{one.says}</b><small>{some.length === 0 ? "" : `${some.length > 2 ? files(some.length) : some.join(" and ")} changed after it`}{now && some.length > 0 ? ". The folder is as it was then" : ""}</small>{one.left && <small>{one.left} files not kept: too large</small>}</span>
                {some.length > 0 && <Button size="sm" variant="ghost" aria-expanded={open} aria-label={`Look at ${when}, ${one.says}`} onPress={() => setLook(open ? null : one.id)}>Look</Button>}
                {!now && <Button size="sm" aria-label={one.says === "Before you went back" ? `Undo going back, at ${when}` : `Go back to ${when}, ${one.says}`} onPress={() => setTo(one)}>{one.says === "Before you went back" ? "Undo going back" : "Go back"}</Button>}</div>
              {open && some.map((file) => <section key={file} aria-label={file}><h3>{file}</h3>{linesOf(one.texts[file] ?? "", after[file] ?? "").map((hunk) => <ol key={hunk.id} className="pg-code">{hunk.lines.map((line, n) => <li key={n} data-is={line[0] === "+" ? "new" : line[0] === "-" ? "gone" : undefined}><i /><b>{line[0]}</b><code>{line.slice(2) || " "}</code></li>)}</ol>)}</section>)}
            </li>
          );
        })}
      </ol>
    </Dialog>
  );
}
export const Help = ({ close }: { close: () => void }) => (
  <Dialog title="Help" onClose={close} cancel={{ children: "Close" }}>
    <dl className="pg-sheet">{KEYLIST.map(({ says, key }) => <div key={says} className="pg-fact"><dt>{says}</dt><dd>{key}</dd></div>)}</dl>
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
  const words = useDraft(`hand:${id}`, summaryOf(chat)), says = words.value, setSays = words.set;
  const at: StartsAt = place ? { repo: place[0], from: place[1], own: false } : { repo: "storefront", from: "main", own: true };
  const start = () => {
    if (says.trim() === "") return;
    words.done();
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
