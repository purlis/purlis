// PROTOTYPE (#10909), throwaway: never merged. What a pane holds that is no chat: a file, a diff, a text (a memory, a
// record), a persona, and a table (Dispatches). The rule: the head and the foot are the pane's, the middle is the page's.
// Every pane has one head and no foot: its lead, its name over one fact, one act at most, the pane's buttons. What was
// just done, with Undo, and "No sandbox" stand in the head's second line.
import { useState, type ReactNode } from "react";
import { ChevronRight, FileText, GitCompare, GraduationCap, ListTree, NotebookPen, Save, Undo2, UserRound } from "lucide-react";
import { Mark } from "../calm/parts";
import { SAID, Shape } from "../calm/Shape";
import { Button } from "../../src/ui/button/Button";
import { Table, TableBody, TableCell, TableColumn, TableHeader, TableRow } from "../../src/ui/table/Table";
import type { Chat } from "./data";
import { frontOf, get, openChat, say, set, split, startAs, tabOf, panesOf, wsOf } from "./store";
import { SaveNow, Saving, Studio } from "./listpage";
import { Nothing } from "./rests";
import { useAll, useLook } from "./ui";

export type Kind = "file" | "diff" | "note" | "persona" | "table" | "saving" | "skills";
/** `page:file:src/basket/keep.ts` */
export const kindOf = (id: string): Kind | undefined => (id.startsWith("page:") ? (id.split(":")[1] as Kind) : undefined);
const keyOf = (id: string) => id.split(":").slice(2).join(":");
export const ICONS: Record<Kind, ReactNode> = {
  file: <FileText aria-hidden="true" />, diff: <GitCompare aria-hidden="true" />, note: <NotebookPen aria-hidden="true" />,
  persona: <UserRound aria-hidden="true" />, table: <ListTree aria-hidden="true" />, saving: <Save aria-hidden="true" />, skills: <GraduationCap aria-hidden="true" />,
};
const SAYS: Record<Kind, string> = { file: "file", diff: "changes", note: "note", persona: "persona", table: "table", saving: "list with a page", skills: "list with a page" };
export const kindSays = (id: string) => { const kind = kindOf(id); return kind && SAYS[kind]; };

/** Opens a page in a tab of its own, or beside the pane in front; one that is open already comes to the front. */
export function openPage(kind: Kind, key: string, doing = doingOf(kind, key), beside = false) {
  const s = get();
  const id = `page:${kind}:${key}`;
  const made: Chat = { id, project: s.project, ws: wsOf(s), name: nameOf(kind, key), who: "steward", state: "idle", news: false, doing, context: 0 };
  set({ chats: { ...s.chats, [id]: made } });
  const front = frontOf(get());
  if (beside && front !== undefined && front !== id) split(front, "row", id);
  else openChat(id);
}
const nameOf = (kind: Kind, key: string) => (kind === "file" ? key.split("/").at(-1)! : kind === "diff" ? `Changes in ${key}` : kind === "table" ? "Dispatches" : kind === "saving" ? "Saving" : kind === "skills" ? "Skill studio" : key);
function doingOf(kind: Kind, key: string) {
  if (kind === "file") return key.split("/").slice(0, -1).join("/") || "At the top of the repo";
  if (kind === "diff") return "Compared with main";
  if (kind === "persona") return "Persona";
  if (kind === "table" || kind === "skills") return "In this project";
  if (kind === "saving") return "Not saved since 09:40";
  return "Memory, edited 5 min ago";
}

// ---- What the invented files hold ----------------------------------------------------------------------
const CODE = [
  "import { moved } from \"./moved\";", "import type { Basket, Device } from \"./types\";", "", "export const VERSION = 3;", "",
  "/** Reads what this device kept, whatever version wrote it. */", "export function read(device: Device): Basket {", "  const kept = device.get(\"basket\");",
  "  if (kept === undefined) return empty();", "  if (kept.version < VERSION) return moved(kept);", "  return kept;", "}", "",
  "/** Nothing is asked of the shop until it is needed. */", "export function empty(): Basket {", "  return { version: VERSION, items: [], since: Date.now() };", "}", "",
  "export function keep(device: Device, basket: Basket): void {", "  device.set(\"basket\", { ...basket, version: VERSION });", "}",
];
const NEW = [9, 10];
type Hunk = { id: string; at: string; from: number; lines: string[] };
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
const count = (hunks: Hunk[], sign: string) => hunks.flatMap((one) => one.lines).filter((one) => one.startsWith(sign)).length;

// ---- The middle ----------------------------------------------------------------------------------------
export function Page({ id }: { id: string }) {
  const kind = kindOf(id)!;
  const key = keyOf(id);
  const { chats, bad } = useAll();
  return (
    <div className="pg w-scroll" data-kind={kind} role="region" aria-label={`${chats[id].name}, ${SAYS[kind]}`} tabIndex={0}>
      {bad ? <Nothing of="page" bad={bad} /> : kind === "file" ? <FileIn /> : kind === "diff" ? <DiffIn /> : kind === "persona" ? <PersonaIn who={key} /> : kind === "table" ? <DispatchesIn /> : kind === "saving" ? <Saving /> : kind === "skills" ? <Studio /> : <NoteIn />}
    </div>
  );
}
const Line = ({ at, text, is }: { at: number | string; text: string; is?: "new" | "gone" }) => (
  <li data-is={is}><i>{at}</i><b aria-label={is === "new" ? "added" : is === "gone" ? "removed" : undefined}>{is === "new" ? "+" : is === "gone" ? "-" : " "}</b><code>{text || " "}</code></li>
);
const FileIn = () => <ol className="pg-code">{CODE.map((text, at) => <Line key={at} at={at + 1} text={text} is={NEW.includes(at + 1) ? "new" : undefined} />)}</ol>;

/** Discards are kept in the store's own record, so that Undo on the foot brings one back. */
function DiffIn() {
  const { discarded } = useAll();
  const [shut, setShut] = useState<string[]>([]);
  const left = CHANGED.map((one) => ({ ...one, hunks: one.hunks.filter((hunk) => !discarded.includes(hunk.id)) })).filter((one) => one.hunks.length > 0);
  if (left.length === 0) return <div className="w-empty"><p>Nothing differs from main.</p></div>;
  return left.map(({ file, hunks }) => {
    const open = !shut.includes(file);
    return (
      <section key={file} className="pg-file" aria-label={file}>
        <h3><button type="button" aria-expanded={open} onClick={() => setShut(open ? [...shut, file] : shut.filter((one) => one !== file))}><ChevronRight aria-hidden="true" /><span>{file}</span><small>+{count(hunks, "+")} −{count(hunks, "-")}</small></button></h3>
        {open && hunks.map((hunk) => {
          let at = hunk.from;
          return (
            <div key={hunk.id} className="pg-hunk">
              <div><span>{hunk.at}</span><Button size="sm" variant="ghost" data-discard="" aria-label={`Discard the change in ${hunk.at}`} onPress={() => { const was = get().discarded; set({ discarded: [...was, hunk.id] }); say(`Discarded a change in ${file.split("/").at(-1)}`, { discarded: was }); }}><Undo2 aria-hidden="true" />Discard</Button></div>
              <ol className="pg-code">{hunk.lines.map((text, n) => { const is = text[0] === "+" ? "new" as const : text[0] === "-" ? "gone" as const : undefined; return <Line key={n} at={is === "gone" ? "" : at++} text={text.slice(2)} is={is} />; })}</ol>
            </div>
          );
        })}
      </section>
    );
  });
}
const NoteIn = () => (
  <div className="pg-text">
    <p>What the basket has to survive: a reload, a closed tab, and a new version of the shop.</p>
    <p>Not a different person on the same machine. Their basket is their own, and it goes when they sign out.</p>
    <h3>Why 30 days</h3>
    <p>Most people who come back do so within two weeks. After a month the prices have moved, so an old basket promises something the shop no longer sells.</p>
  </div>
);
const Fact = ({ name, children }: { name: string; children: ReactNode }) => <div className="pg-fact"><dt>{name}</dt><dd>{children}</dd></div>;
function PersonaIn({ who }: { who: string }) {
  const { theme } = useLook();
  return (
    <div className="pg-text">
      <div className="pg-who"><Mark who={who} theme={theme} /><p>Looks after the project: what is asked for, what is decided, and what a new chat has to know.</p></div>
      <section aria-label="Starts with"><h3>Starts with</h3><dl className="pg-sheet"><Fact name="Harness">Claude Code</Fact><Fact name="Model">The harness's own</Fact><Fact name="Sandbox">On, with the project's hosts</Fact></dl></section>
      <section aria-label="Skills"><h3>Skills</h3><dl className="pg-sheet"><Fact name="Review a pull request">Used 14 times</Fact><Fact name="Tidy the memory">Used 3 times</Fact></dl></section>
      <section aria-label="Remembers"><h3>Remembers</h3><dl className="pg-sheet"><Fact name="Prices are rounded half to even">4 days ago</Fact><Fact name="The shop's test device keeps nothing">2 weeks ago</Fact></dl></section>
    </div>
  );
}
/** Every task a chat gave another. A row opens its chat; one that is open beside the table is the chosen one. */
function DispatchesIn() {
  const s = useAll();
  const { theme } = useLook();
  const tasks = s.order.map((id) => s.chats[id]).filter((one) => one?.project === s.project && one.from !== undefined).slice(0, 40);
  const here = panesOf(tabOf(s)!.tree);
  return (
    <Table aria-label="Dispatches" className="pg-table" onRowAction={(key) => openChat(String(key))}>
      <TableHeader><TableColumn isRowHeader>Task</TableColumn><TableColumn>State</TableColumn><TableColumn>Given by</TableColumn></TableHeader>
      <TableBody empty="No chat has given another a task.">
        {tasks.map((one) => (
          <TableRow key={one.id} id={one.id} textValue={one.name} data-here={here.includes(one.id) || undefined}>
            <TableCell><span className="pg-task"><Mark who={one.who} theme={theme} /><span>{one.name}</span></span></TableCell>
            <TableCell><span className="pg-state"><Shape state={one.state} alone />{SAID[one.state]}</span></TableCell>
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
  const { chats, discarded, unsaved } = useAll();
  if (kind === "file") return <Button size="sm" variant="ghost" onPress={() => openPage("diff", chats[id].name === "keep.ts" ? "basket-survives-a-reload" : "this file")}>See changes</Button>;
  if (kind === "diff") return <Button size="sm" variant="ghost" isDisabled={discarded.length === CHANGED.flatMap((one) => one.hunks).length} onPress={() => openPage("file", "src/basket/keep.ts")}>Open the file</Button>;
  if (kind === "persona") return <Button size="sm" variant="ghost" onPress={() => startAs(keyOf(id))}>Start a chat</Button>;
  if (kind === "saving") return <SaveNow />;
  if (kind === "note") return unsaved.includes(id) ? <Button size="sm" onPress={() => { set({ unsaved: unsaved.filter((one) => one !== id) }); say("Saved"); }}>Save</Button>
    : <Button size="sm" variant="ghost" onPress={() => set({ unsaved: [...unsaved, id] })}>Edit</Button>;
  return null;
}
/** The one fact under a page's name. */
export function factOf(id: string, s: ReturnType<typeof get>): string {
  const kind = kindOf(id);
  if (s.unsaved.includes(id)) return "Not saved";
  if (kind === "file") return `${s.chats[id].doing}, 2 lines changed`;
  if (kind === "diff") { const left = CHANGED.flatMap((one) => one.hunks).filter((one) => !s.discarded.includes(one.id)); const files = CHANGED.filter((one) => one.hunks.some((hunk) => left.includes(hunk))).length; return `${files} ${files === 1 ? "file" : "files"}, ${count(left, "+")} added, ${count(left, "-")} removed`; }
  if (kind === "persona") return "Used by 6 chats here";
  if (kind === "saving") return s.kept === null ? "5 files, 1 to decide first" : "5 files, nothing to decide";
  if (kind === "skills") return "3 skills, 1 never started";
  if (kind !== "table") return s.chats[id].doing;
  const tasks = Object.values(s.chats).filter((one) => one.project === s.project && one.from !== undefined);
  return `${tasks.length} tasks, ${tasks.filter((one) => one.state === "working").length} at work`;
}
