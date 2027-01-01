// PROTOTYPE (#10909), throwaway: never merged. What a pane holds that is no chat: changes, a text (a memory, a
// record), a table (Dispatches), and those of `things.tsx`. The rule: the head is the pane's, the rest is the page's.
// Every pane has one head and no foot: its lead, its name over one fact, one act at most, the pane's buttons. What was
// just done, with Undo, and "No sandbox" stand in the head's second line.
import { changedHere, isFolder, noRemote } from "./folder";
import { addLine } from "../notices/told";
import { useState, type ReactNode } from "react";
import { ChevronRight, FileText, GitCompare, Globe, GraduationCap, KeyRound, ListTree, NotebookPen, Plus, Save, SquareTerminal, Undo2, UserRound } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "../../src/ui/table/Table";
import { branchNamed, branchOf, type Chat } from "./data";
import { closeTab, frontOf, inPlace, get, openChat, say, set, split, startChat, tabOf, panesOf, toTerminal, wsOf } from "./store";
import { SaveNow, Saving, Studio, Versions } from "./listpage";
import { askFor, isNewHere, keepChoices, lastChoices, startWith, WhoPicks } from "./dialogs";
import { keepPlace, placeInHand, PlacePicks, placeWarns } from "./startat";
import { useDraft } from "./drafts";
import { TextField } from "../../src/ui/field/Field";
import { Nothing } from "./rests";
import { BrowserIn, factIn, FileIn, KEEP, PersonaIn, putIt, save, VaultIn } from "./things";
import { filesOn, isFinished, manyIn, pieceOn, putFin, clock, type Changed, type Hunk } from "./finished";
import { useAll, useLook } from "./ui";
import { modalOf, Shaped } from "../one/shapes";
import { real } from "../one/real";
import { groupsOf, nextOf, way } from "../one/ways";
import type { Group } from "./ui";

export type Kind = "file" | "diff" | "note" | "persona" | "table" | "saving" | "skills" | "vault" | "browser" | "shell" | "modal" | "empty";
/** `page:file:src/basket/keep.ts` */
export const kindOf = (id: string): Kind | undefined => (id.startsWith("page:") ? (id.split(":")[1] as Kind) : undefined);
const keyOf = (id: string) => id.split(":").slice(2).join(":");
export const ICONS: Record<Kind, ReactNode> = {
  file: <FileText aria-hidden="true" />, diff: <GitCompare aria-hidden="true" />, note: <NotebookPen aria-hidden="true" />,
  persona: <UserRound aria-hidden="true" />, table: <ListTree aria-hidden="true" />, saving: <Save aria-hidden="true" />, skills: <GraduationCap aria-hidden="true" />,
  vault: <KeyRound aria-hidden="true" />, browser: <Globe aria-hidden="true" />, shell: <SquareTerminal aria-hidden="true" />, modal: <FileText aria-hidden="true" />, empty: <Plus aria-hidden="true" />,
};
const SAYS: Record<Kind, string> = { file: "file", diff: "changes", note: "note", persona: "persona", table: "table", saving: "list with a page", skills: "list with a page", vault: "vault", browser: "browser", shell: "shell", modal: "page", empty: "empty tab" };
export const kindSays = (id: string) => { const kind = kindOf(id); return kind && SAYS[kind]; };

/** Opens a page in a tab of its own, or beside the pane in front; one that is open already comes to the front. */
export function openPage(kind: Kind, key: string, doing = doingOf(kind, key), beside = false) {
  const s = get();
  const id = `page:${kind}:${key}`;
  const made: Chat = { id, project: s.project, ws: wsOf(s), name: nameOf(kind, key), who: "steward", state: "idle", news: false, doing, context: 0 };
  set({ chats: { ...s.chats, [id]: made }, ...(kind === "diff" ? { sawFiles: [...s.sawFiles, ...Object.values(s.chats).filter((one) => branchOf(one)?.name === key).map((one) => one.id)] } : {}) });
  const front = frontOf(get());
  if (beside && front !== undefined && front !== id) split(front, "row", id);
  else if (!inPlace(id)) openChat(id);
}
/** A dialog drawn as a page, with the chat it is about after a ~. */
const modalAt = (key: string) => { const [row, chat] = key.split("~"); return real(modalOf(Number(row))!, { chat }); };
const nameOf = (kind: Kind, key: string) => (kind === "modal" ? modalAt(key).title : kind === "file" ? key.split("/").at(-1)! : kind === "diff" ? `Changes in ${key}` : kind === "table" ? "Dispatches" : kind === "saving" ? "Saving" : kind === "skills" ? "Skill studio" : key);
function doingOf(kind: Kind, key: string) {
  if (kind === "modal") return modalAt(key).group.split(":")[0];
  if (kind === "file") return key.split("/").slice(0, -1).join("/") || (isFolder(get()) ? get().first!.folder! : "At the top of the repo");
  if (kind === "diff") return "Compared with main";
  if (kind === "persona") return "Persona";
  if (kind === "table" || kind === "skills") return "In this project";
  if (kind === "saving") return "Not saved since 09:40";
  if (kind === "vault" || kind === "browser" || kind === "shell") return "";
  return "Memory, edited 5 min ago";
}

// ---- What the invented files hold ----------------------------------------------------------------------
const CHANGED: { file: string; hunks: Hunk[] }[] = [
  { file: "src/basket/keep.ts", hunks: [
    { id: "k1", at: "read", from: 7, lines: ["  const kept = device.get(\"basket\");", "- if (!kept) return empty();", "+ if (kept === undefined) return empty();", "+ if (kept.version < VERSION) return moved(kept);", "  return kept;"] },
    { id: "k2", at: "keep", from: 19, lines: ["- device.set(\"basket\", basket);", "+ device.set(\"basket\", { ...basket, version: VERSION });"] },
  ] },
  { file: "src/basket/keep.test.ts", hunks: [
    { id: "t1", at: "keeps a basket across a reload", from: 31, lines: ["+ it(\"keeps a basket across a reload\", () => {", "+   keep(device, three);", "+   expect(read(device).items).toHaveLength(3);", "+ });"] },
  ] },
  { file: "docs/basket.md", hunks: [{ id: "d1", at: "How long", from: 4, lines: ["- A basket is kept for a week.", "+ A basket is kept for 30 days."] }] },
];
const MORE: typeof CHANGED = ["src/basket/price.ts", "src/basket/BasketLine.tsx", "src/ui/Total.tsx"].map((file, at) => ({ file, hunks: [{ id: `m${at}`, at: "total", from: 12 + at * 9, lines: ["- const sum = add(lines);", "+ const sum = add(lines, rounding);"] }] }));
/** What a new chat changes (152 M5). */
const THEME: typeof CHANGED = [{ file: "src/theme.ts", hunks: [{ id: "th1", at: "themes", from: 12, lines: ["  export const light = make(\"light\");", "+ export const dark = make(\"dark\");", "+ export const asked = matchMedia(\"(prefers-color-scheme: dark)\");", "+ export const now = () => (asked.matches ? dark : light);"] }] }];
/** What a branch changed and nobody threw away: the page, its head, Repos and the chat's own head count this. */
export function changedIn(key: string, discarded: string[]): Changed[] {
  const five = filesOn(key);
  if (five) return five;
  return (branchNamed(key) || ["keep.ts", "this file"].includes(key) ? [...CHANGED, ...MORE] : THEME).slice(0, branchNamed(key)?.changed ?? 1).map((one) => ({ ...one, hunks: one.hunks.filter((hunk) => !discarded.includes(hunk.id)) })).filter((one) => one.hunks.length > 0);
}
/** How many of them, the generated ones of a finished piece with it. */
export const manyOn = (key: string, discarded: string[]) => manyIn({ files: changedIn(key, discarded), rest: pieceOn(key)?.rest });
/** "3 files" while the person has not looked at what changed while the chat worked; nothing when there is nothing new. */
export function NewFiles({ id, front }: { id: string; front: boolean }) {
  const s = useAll(), { chats, discarded, sawFiles, fin } = s;
  if (fin[id]?.on === "changes") return null;
  const branch = branchOf(chats[id]);
  const n = sawFiles.includes(id) || kindOf(id) ? 0 : branch ? manyOn(branch.name, discarded) : chats[id].here ? changedHere(s, chats[id]).length : 0;
  if (n === 0) return null;
  return <Button size="sm" variant="ghost" className="w-new-files" excludeFromTabOrder={!front} aria-label={`${n} ${n === 1 ? "file" : "files"} changed while this chat worked`} onPress={() => (isFinished(chats[id]) || !branch ? putFin(id, { on: "changes", seen: clock() }) : openPage("diff", branch!.name))}>{n} {n === 1 ? "file" : "files"}</Button>;
}
const count = (hunks: Hunk[], sign: string) => hunks.flatMap((one) => one.lines).filter((one) => one.startsWith(sign)).length;

/** What an empty tab offers: it starts nothing before it is pressed. */
function EmptyIn() {
  const words = useDraft("first-words"), [at, setAt] = useState(() => placeInHand()), [by, setBy] = useState(lastChoices);
  const fresh = isNewHere(by.harness), warns = placeWarns(at);
  const whole = () => askFor({ is: "start", harness: by.harness, at, picked: by });
  const go = () => { const says = words.value; if (!says.trim()) return undefined; if (fresh) return whole(); words.done(); keepPlace(at); keepChoices(by); startWith(says, "", at, by.who, by.harness); return undefined; };
  return (
    <div className="pg-new" role="group" aria-label="What goes in this tab">
      <form onSubmit={(event) => { event.preventDefault(); go(); }}>
        <TextField label="What should it do?" value={words.value} onChange={words.set} spellCheck={false} help={fresh ? `${by.harness} is new here. Return shows what it would run, before it starts.` : "Return starts it."} />
      </form>
      <div className="pg-new-picks" role="group" aria-label="Who does it, and where">
        <WhoPicks value={by} onChange={setBy} />
        <PlacePicks value={at} onChange={setAt} />
      </div>
      {warns && <p className="pg-new-warns" role="status">{warns}</p>}
      <div className="pg-new-acts">
        <Button variant="secondary" onPress={whole}>More choices…</Button>
        <Button variant="ghost" onPress={() => openPage("shell", "zsh")}>New shell</Button>
      </div>
    </div>
  );
}
/** Where a change is kept, and what brings it home: today's app pushes and merges a branch, and leaves the commit to the chat. */
function KeptOn({ of }: { of: string }) {
  const { chats, discarded } = useAll();
  if (changedIn(of, discarded).length === 0) return null;
  const chat = Object.values(chats).find((one) => branchOf(one)?.name === of), waits = chat?.edited !== undefined && !chat.committed;
  if (!chat && !branchNamed(of)) return null;
  return (
    <div className="pg-kept">
      <p>Kept on the branch <b>{of}</b>. {waits ? "Not committed yet. " : ""}{get().first?.cloned ? `The project's own folder, ${get().first!.folder}, stays as it is.` : "Your folder stays as it is."}</p>
      <div>
        {waits ? <Button size="sm" onPress={() => askToCommit(chat!.id)}>Ask the chat to commit</Button> : <>
          {!noRemote(get()) && <Button size="sm" onPress={() => askFor({ is: "modal", row: 73, name: of })}>Push…</Button>}
          <Button size="sm" variant="ghost" onPress={() => askFor({ is: "modal", row: 70, name: of })}>Merge…</Button></>}
      </div>
    </div>
  );
}
/** The words stand in the chat's prompt; the person sends them. */
export function askToCommit(id: string) { openChat(id); toTerminal(); setTimeout(() => addLine(id, "Commit this, and say what it changes."), 400); }

// ---- The middle ----------------------------------------------------------------------------------------
export function Page({ id }: { id: string }) {
  const kind = kindOf(id)!;
  const key = keyOf(id);
  const { chats, bad, dialog } = useAll();
  return (
    <div className="pg w-scroll" data-kind={kind} role="region" aria-label={`${chats[id].name}, ${SAYS[kind]}`} tabIndex={kind === "file" || kind === "browser" ? undefined : 0}>
      {kind === "empty" ? <EmptyIn key={String(dialog === null)} /> : bad && kind !== "modal" && !(kind === "file" && isFolder(get()) && bad.how === "empty") && !(kind === "diff" && Object.values(chats).some((one) => one.edited && branchOf(one)?.name === key)) ? <Nothing of="page" bad={bad} /> : kind === "file" ? <FileIn id={id} /> : id.endsWith("modal:142") ? <Versions /> : kind === "modal" ? <Shaped of={modalAt(key)} page onDone={(answer, says) => { const out = modalAt(key).answers.find((one) => one.kind === "way out"); if (answer === out?.words) return closeTab(get().tabs.find((tab) => panesOf(tab.tree).includes(id))!.id); const next = nextOf(modalAt(key).row, answer); if (next) return way.go(next); say(says ?? `${answer}: done`); }} /> : kind === "vault" ? <VaultIn name={keyOf(id)} /> : kind === "browser" ? <BrowserIn /> : kind === "diff" ? <><KeptOn of={key} /><DiffIn of={key} /></> : kind === "persona" ? <PersonaIn who={key} /> : kind === "table" ? <DispatchesIn /> : kind === "saving" ? <Saving /> : kind === "skills" ? <Studio /> : <NoteIn id={id} />}
    </div>
  );
}
const Line = ({ at, text, is }: { at: number | string; text: string; is?: "new" | "gone" }) => (
  <li data-is={is}><i>{at}</i><b aria-label={is === "new" ? "added" : is === "gone" ? "removed" : undefined}>{is === "new" ? "+" : is === "gone" ? "-" : " "}</b><code>{text || " "}</code></li>
);

/** Discards are kept in the store's own record, so that Undo on the foot brings one back. */
function DiffIn({ of }: { of: string }) {
  const { discarded, chats } = useAll();
  // A chat works in this folder: Discard asks first, so the press itself throws nothing away.
  const there = Object.values(chats).find((one) => ["working", "needs"].includes(one.state) && branchOf(one)?.name === of);
  const [shut, setShut] = useState<string[]>([]);
  const left = changedIn(of, discarded);
  if (left.length === 0) return <div className="w-empty"><p>Nothing differs from main.</p></div>;
  const rest = pieceOn(of)?.rest;
  return <>{left.map(({ file, hunks }) => {
    const open = !shut.includes(file);
    return (
      <section key={file} className="pg-file" aria-label={file}>
        <h3><button type="button" aria-expanded={open} onClick={() => setShut(open ? [...shut, file] : shut.filter((one) => one !== file))}><ChevronRight aria-hidden="true" /><span>{file}</span><small>+{count(hunks, "+")} −{count(hunks, "-")}</small></button></h3>
        {open && hunks.map((hunk) => {
          let at = hunk.from;
          return (
            <div key={hunk.id} className="pg-hunk">
              <div><span>{hunk.at}</span><Button size="sm" variant="ghost" data-discard={there ? undefined : ""} aria-label={`Discard the change in ${hunk.at}`} onPress={() => { if (there) return askFor({ is: "discard", id: there.id, at: hunk.id, file }); const was = get().discarded; set({ discarded: [...was, hunk.id] }); say(`Discarded a change in ${file.split("/").at(-1)}`, { discarded: was }); }}><Undo2 aria-hidden="true" />Discard</Button></div>
              <ol className="pg-code">{hunk.lines.map((text, n) => { const is = text[0] === "+" ? "new" as const : text[0] === "-" ? "gone" as const : undefined; return <Line key={n} at={is === "gone" ? "" : at++} text={text.slice(2)} is={is} />; })}</ol>
            </div>
          );
        })}
      </section>
    );
  })}{rest && <section className="pg-file" aria-label="Generated and lock files"><h3><span className="fw-gen">{rest.length} generated and lock files</span></h3></section>}</>;
}
/** A memory, a todo or a session record: its own words (67.2). Only one of them has a long text in the sample. */
function NoteIn({ id }: { id: string }) {
  const s = useAll(), says = s.chats[id].name, kind = s.chats[id].doing, done = s.hidden.includes(`done:${says}`);
  if (says === "New note") return <div className="pg-text"><p>Nothing is written yet.</p></div>;
  if (/^Todo/.test(kind)) return (
    <div className="pg-text">
      <p>{says}</p>
      <p>Written down by steward on 30 December.</p>
      <div className="pg-acts"><Button onPress={() => startWith(says, says)}>Start a chat on it</Button><Button variant="ghost" onPress={() => tick(says)}>{done ? "Open it again" : "Mark as done"}</Button></div>
    </div>
  );
  if (/^Session record/.test(kind)) return <div className="pg-text"><h3>What was asked</h3><p>{says}</p><h3>Where it ended</h3><p>It is done, and its branch is in main. Nothing is open.</p></div>;
  return /^Baskets are kept/.test(says) ? <Basket /> : <div className="pg-text"><p>{says}</p><p>Written down by steward, from what was decided in a chat.</p></div>;
}
/** One state of a todo for its row and its page. */
export const tick = (says: string) => { const was = get().hidden, key = `done:${says}`, on = was.includes(key); set({ hidden: on ? was.filter((one) => one !== key) : [...was, key] }); say(on ? `Open again: ${says}` : `Done: ${says}`, { hidden: was }, "foot"); };
const Basket = () => (
  <div className="pg-text">
    <p>What the basket has to survive: a reload, a closed tab, and a new version of the shop.</p>
    <p>Not a different person on the same machine. Their basket is their own, and it goes when they sign out.</p>
    <h3>Why 30 days</h3>
    <p>Most people who come back do so within two weeks. After a month the prices have moved, so an old basket promises something the shop no longer sells.</p>
  </div>
);
/** Every task a chat gave another. A row opens its chat; one that is open beside the table is the chosen one. */
function DispatchesIn() {
  const s = useAll();
  const { theme } = useLook();
  const tasks = s.order.map((id) => s.chats[id]).filter((one) => one?.project === s.project && one.from !== undefined).slice(0, 40);
  const here = panesOf(tabOf(s)!.tree);
  return (
    <Table aria-label="Dispatches" className="pg-table pg-tasks" onRowAction={(key) => openChat(String(key))}>
      <TableHeader><TableColumn isRowHeader>Task</TableColumn><TableColumn>State</TableColumn><TableColumn>Given by</TableColumn></TableHeader>
      <TableBody empty="No chat has given another a task.">
        {tasks.map((one) => (
          <TableRow key={one.id} id={one.id} textValue={one.name} data-here={here.includes(one.id) || undefined}>
            <TableCell><span className="pg-task"><Mark who={one.who} theme={theme} /><span>{one.name}</span></span></TableCell>
            <TableCell><span className="pg-state"><Shape state={one.state} alone /><span>{SAID[one.state]}</span></span></TableCell>
            <TableCell>{s.chats[one.from!]?.name ?? "A chat that ended"}</TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

// ---- What the head and the foot say of it --------------------------------------------------------------------
/** At most one act stands in the head of the page in front; the rest are in its menu. */
export function PageAct({ id }: { id: string }) {
  const kind = kindOf(id);
  const { chats, discarded, unsaved, it } = useAll();
  // A file of a folder without a repo: what a chat changed in it, where one did.
  if (kind === "file" && isFolder(get()) && !unsaved.includes(id)) { const by = get().edits.filter((one) => one.file === keyOf(id) && chats[one.chat]?.here).at(-1); return by ? <Button size="sm" variant="ghost" onPress={() => { putFin(by.chat, { on: "changes", seen: clock() }); openChat(by.chat); }}>See changes</Button> : null; }
  if (kind === "file" && id === KEEP && it.changed) return <Button size="sm" onPress={() => openPage("diff", "keep.ts", "On disk, and yours", true)}>Compare</Button>;
  // Only a file that was changed has changes to see.
  if (kind === "file" && !unsaved.includes(id) && !changedIn("basket-survives-a-reload", discarded).some((one) => one.file === keyOf(id))) return null;
  if (kind === "file") return unsaved.includes(id) ? <Button size="sm" onPress={() => save(id)}>Save</Button> : <Button size="sm" variant="ghost" onPress={() => openPage("diff", "basket-survives-a-reload")}>See changes</Button>;
  if (kind === "browser") return it.driving ? <Button size="sm" onPress={() => putIt({ driving: false })}>Done</Button> : null;
  if (kind === "shell") return it.byHand ? <Button size="sm" onPress={() => { putIt({ byHand: false }); startChat(); }}>Open as chat</Button> : null;
  if (kind === "diff") return <Button size="sm" variant="ghost" isDisabled={changedIn(keyOf(id), discarded).length === 0} onPress={() => openPage("file", changedIn(keyOf(id), discarded)[0].file)}>Open the file</Button>;
  if (kind === "saving") return <SaveNow />;
  if (kind === "note") return unsaved.includes(id) ? <Button size="sm" onPress={() => save(id)}>Save</Button>
    : <Button size="sm" variant="ghost" onPress={() => set({ unsaved: [...unsaved, id] })}>Edit</Button>;
  return null;
}
/** The one fact under a page's name. */
export function factOf(id: string, s: ReturnType<typeof get>): string {
  const kind = kindOf(id);
  if (kind === "file" || kind === "vault" || kind === "browser" || kind === "shell") return factIn(kind, s, id);
  if (s.unsaved.includes(id)) return "Not saved";
  if (kind === "diff") { const all = changedIn(keyOf(id), s.discarded), left = all.flatMap((one) => one.hunks), files = manyOn(keyOf(id), s.discarded); return `${files} ${files === 1 ? "file" : "files"}, ${count(left, "+")} added, ${count(left, "-")} removed`; }
  if (kind === "persona") { const n = Object.values(s.chats).filter((one) => one.project === s.project && one.who === keyOf(id) && !one.id.startsWith("page:") && one.state !== "ended").length; return `Persona, ${n} ${n === 1 ? "chat runs" : "chats run"} as it`; }
  if (kind === "saving") return s.kept === null ? "5 files, 1 to decide first" : "5 files, nothing to decide";
  if (kind === "skills") return "6 skills, 3 never started";
  if (kind !== "table") return s.chats[id].doing;
  const tasks = Object.values(s.chats).filter((one) => one.project === s.project && one.from !== undefined);
  return `${tasks.length} tasks, ${tasks.filter((one) => one.state === "working").length} at work`;
}

/** The acts of a page, in its own menu (154). */
export function actsOf(id: string): Group[] {
  const kind = kindOf(id), name = keyOf(id);
  return kind === "diff" ? groupsOf("diff", { name }).map((one) => ({ rows: one.rows.filter((row) => !noRemote(get()) || !/Push|pull request/.test(String(row.says))) })) : kind === "saving" ? groupsOf("saving") : kind === "vault" ? groupsOf("vault", { name }) : kind === "persona" ? groupsOf("persona", { name })
    : kind === "skills" ? groupsOf("studio") : id.endsWith("modal:142") ? groupsOf("report") : [];
}
