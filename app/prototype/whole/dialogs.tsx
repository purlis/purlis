// PROTOTYPE (#10909), throwaway: never merged. Dialogs with forms, on the app's own dialog, field and choice.
// One shape: the label over its field, 16 px between two fields, 4 px between a label and its field; a refused field
// says why under itself, and an answer that is off says why on the footer's line, where the summary stands.
import { savedSays, standOf } from "../one/stands";
import { mainWent, discardOf, isFive, looseSays, mergeOf, putFin, truthOf } from "./finished";
import { branchOf, cutFor } from "./data";
import { HandTo, Help, Versions } from "./moves";
import { going, real } from "../one/real";
import { keepPlace, placeInHand, PlacePicks, placeWarns } from "./startat";
import type { StartsAt } from "./data";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { LeaveQuestion } from "../../src/UnsavedWorkQuestion";
import { AlertDialog, Dialog } from "../../src/ui/dialog/Dialog";
import { TextArea, TextField } from "../../src/ui/field/Field";
import { Select } from "../../src/ui/select/Select";
import { Checkbox } from "../../src/ui/choice/Checkbox";
import { Radio, RadioGroup } from "../../src/ui/choice/Radio";
import { Mark } from "../calm/parts";
import { SAID } from "../calm/Shape";
import { PERSONAS, PROJECTS, REPOS } from "../world";
import { addRepo } from "./AtPrompt";
import { put as putSettings } from "../settings/state";
import { lines, sendTo } from "../notices/told";
import { folderOf, folderSays, useDraft } from "./drafts";
import { back, frontOf, forkWs, left, closePane, deleteWs, get, makeWs, panesOf, say, set, startChat, stopAll, stopTree, tabOf, under, workspacesOf, wouldStop, wsOf } from "./store";
import { discard, KEEP, save } from "./things";
import { askerOf, Dot } from "./place";
import { add, finish, q, receipt } from "../notices/queue";
import type { Ask } from "../notices/cards";
import { Parts, useAll, useLook } from "./ui";
import { modalOf, Shaped, TO_END, useEnd } from "../one/shapes";
import { nextOf, way } from "../one/ways";
import { naming } from "./things";

export type Asked = { is: "help" } | { is: "versions"; drop?: boolean } | { is: "hand"; id: string } | { is: "start"; harness?: string; at?: StartsAt; picked?: { who: string; harness: string; where: string } } | { is: "end"; id: string } | { is: "leave"; id: string } | { is: "stop"; id: string; ids: string[]; more?: boolean } | { is: "stopping"; ids: string[]; here: boolean | "ws" } | { is: "workspace"; from?: string } | { is: "repo" } | { is: "modal"; row: number; name?: string; chat?: string; ask?: string; at?: number; of?: number } | { is: "discard"; id: string; at: string; file: string };
/** Where the keyboard was: it goes back there, and to the terminal where that is gone. */
let came: Element | null = null;
/** What comes by itself: one at a time, over nothing else, and not while a key was just down. What is in hand is never swapped. */
let waits: Asked[] = [], own: Asked | null = null, keyAt = 0, pump = 0;
let alone = 0;
addEventListener("keydown", (event) => { keyAt = performance.now(); did(event); }, true);
/** Work, not an answer to a dialog: after it two more may come by themselves. */
const did = (event: Event) => { if (!(event.target as Element).closest?.('[role="dialog"], [role="alertdialog"], .one-bar')) alone = 0; };
addEventListener("pointerdown", did, true);
/** A project's changed policy is an ask in the hand, on its own project: it holds nothing up, and is answered when the person wants. */
export function policyAsks(name: string) {
  const project = PROJECTS.indexOf(name);
  const id = `loosen-${name}`;
  if (q().asks.some((one) => one.id === id)) return;
  add({
    id, kind: "loosen", project: project < 0 ? get().project : project, chat: null, since: Date.now(), short: `Loosen 3 rules in ${name}`, q: `Loosen 3 rules in ${name}?`, heavy: "Every chat here",
    facts: [{ says: "Its policy changed. Until you say yes, your chats keep the one you accepted before." }], no: { says: "Keep my current rules", done: "Kept the rules" },
    leads: { says: "Read the 3 rules", act: () => readPolicy(id) },
  } as Ask);
}
const policies = () => q().asks.filter((one) => one.kind === "loosen");
/** Several projects: one after the other, and it says which of how many. */
const readPolicy = (id: string, at = 1, of = policies().length) => { const ask = policies().find((one) => one.id === id); if (ask) askFor({ is: "modal", row: 14, name: PROJECTS[ask.project], ask: id, at, of }); };
export function comeByItself(dialog: Asked) {
  if (dialog.is === "modal" && dialog.row === 14) return policyAsks(dialog.name ?? PROJECTS[get().project]);
  // What purlis may send is asked in Notices, quietly: nothing is sent before.
  if (dialog.is === "modal" && dialog.row === 18) return set({ reports: true });
  waits.push(dialog);
  pump ||= window.setInterval(() => {
    const s = get();
    if (s.dialog === null) own = null;
    if (waits.length === 0) { if (own === null) { clearInterval(pump); pump = 0; } return; }
    if (s.dialog || s.way || s.palette || s.leaving || performance.now() - keyAt < 1000 || alone >= 2) return;
    alone += 1;
    own = waits.shift()!;
    set({ dialog: own });
  }, 300);
}
/** A press of the person's own puts the one that came by itself away unanswered; it comes again after. */
const putAway = () => { if (own && get().dialog === own) { waits = [own, ...waits]; own = null; } };
const NOTHING = [70, 71, 72, 73, 74];
export const askFor = (dialog: Asked) => {
  if (dialog.is === "modal" && NOTHING.includes(dialog.row)) {
    const plain = modalOf(dialog.row, dialog.name), is = plain && real(plain, dialog);
    if (is && is.answers.length === 1 && is.shape === "Read only") return say(`${is.title}. ${is.lines.join(" ")}`);
  }
  putAway(); came = document.activeElement?.closest(".w-palette, .one-bar") ? null : document.activeElement; set({ dialog }); };
const close = () => {
  set({ dialog: null });
  back();
};
const rowSoon = back;

/** One thing to choose: its label over it, as the field family draws its own. */
const Choose = ({ label, children }: { label: string; children: ReactNode }) => <div className="dg-field"><span aria-hidden="true">{label}</span>{children}</div>;
const all = (list: readonly string[]) => list.map((one) => ({ value: one, label: one }));

const MODELS: Record<string, string[]> = { "Claude Code": ["Claude Code's default", "Opus", "Sonnet"], Codex: ["Codex's default"] };
/** What the last chat was started with: the form begins with it, and a line typed in an empty tab starts with it at once.
 *  "Without the sandbox" is never kept, and neither is a runner that does not answer. */
const last = { who: "steward", harness: "Claude Code", model: MODELS["Claude Code"][0], where: "mac" };
const RUNNERS: { id: string; says: string; dead?: boolean }[] = [{ id: "runner-1", says: "4 of 8 chats run there" }, { id: "runner-2", says: "No answer since 11:20, so it can't be chosen.", dead: true }];
export type Choices = { who: string; harness: string; where: string };
export const lastChoices = (): Choices => ({ who: get().first ? "steward" : last.who, harness: last.harness, where: get().first ? "mac" : last.where });
export const keepChoices = (to: Choices) => Object.assign(last, to, to.harness === last.harness ? {} : { model: MODELS[to.harness][0] ?? "" });
/** A program nobody has approved here yet is a grant: it is pressed in the whole window, never started by Return. */
export const isNewHere = (harness: string) => harness === "Codex";
/** Who, on what and where, each a picker: the new chat page has them in one row. */
export function WhoPicks({ value, onChange }: { value: Choices; onChange: (to: Choices) => void }) {
  const { first } = get();
  return <>
    <Choose label="Persona"><Select aria-label="Persona" value={value.who} options={all(first ? ["steward"] : PERSONAS)} onValueChange={(who) => onChange({ ...value, who })} /></Choose>
    <Choose label="Harness"><Select aria-label="Harness" value={value.harness} options={all(Object.keys(MODELS))} onValueChange={(harness) => onChange({ ...value, harness })} /></Choose>
    <Choose label="Where"><Select aria-label="Where" value={value.where} options={[{ value: "mac", label: "This Mac" }, ...(first ? [] : RUNNERS).map((one) => ({ value: one.id, label: one.id, isDisabled: one.dead, tooltip: one.dead ? one.says : undefined }))]} onValueChange={(where) => onChange({ ...value, where })} /></Choose>
  </>;
}
left.send = sendTo;
/** Starts a chat with the last choices, and sends it these words. */
export function startWith(says: string, name = "", at: StartsAt = placeInHand(), who = last.who, harness = last.harness) {
  const id = startChat(who);
  if (harness !== "Claude Code") set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], harness } } }));
  if (!get().first || at.apart) set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], at } } }));
  if (name.trim()) set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], name: name.trim() } } }));
  // Two chats of one name never share a branch.
  set((s) => { const mine = cutFor(s.chats[id]), same = mine === undefined ? 0 : Object.values(s.chats).filter((one) => one.id !== id && (branchOf(one)?.name ?? "").replace(/-\d+$/, "") === mine).length; return same ? { chats: { ...s.chats, [id]: { ...s.chats[id], nth: same + 1 } } } : {}; });
  const line = says.trim().replace(/\s*\n\s*/g, " ");
  if (get().chats[id].starts !== undefined) set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], starts: line, ...(name.trim() || !line ? {} : { name: line.length > 48 ? `${line.slice(0, 47)}…` : line }) } } }));
  else if (line) sendTo(id, line);
  return id;
}
/** The form as it was left: everything that was chosen waits with the first words, until it is used. Never the start without the sandbox. */
let form: { by: Choices; at: StartsAt; model: string; name: string } | null = null;
function Start({ program = last.harness, at: asked, picked }: { program?: string; at?: StartsAt; picked?: Choices }) {
  const [by, setBy] = useState<Choices>(() => picked ?? (program === last.harness ? form?.by : undefined) ?? { ...lastChoices(), harness: program }), { who, harness, where } = by;
  const [model, setModel] = useState(!picked && program === last.harness && form ? form.model : program === last.harness ? last.model : MODELS[program][0] ?? "");
  const [name, setName] = useState(() => form?.name ?? "");
  const words = useDraft("first-words");
  const [at, setAt] = useState<StartsAt>(() => asked ?? form?.at ?? placeInHand(came));
  const changed = JSON.stringify([by, at, model, name]), was = useRef(changed);
  useEffect(() => { if (changed !== was.current) form = { by, at, model, name }; }, [changed]);
  const first = words.value;
  const models = MODELS[harness];
  const [bare, setOpen] = useState(false), [reason, setReason] = useState("");
  // On a runner the sandbox is always on, as in today's app: the tick stays in its place, off, and says why (180).
  const pool = where !== "mac", open = bare && !pool;
  // A program nobody has approved yet, and a start without the sandbox, are grants: pressed, never found by a key.
  const fresh = harness === "Codex", grants = fresh || open;
  const yes = fresh ? (open ? "Approve and start without the sandbox" : "Approve and start") : open ? "Start without the sandbox" : "Start chat";
  const start = () => {
    close();
    words.done(); form = null;
    Object.assign(last, { who, harness, model, where });
    keepPlace(at);
    const id = startWith(first, name, at, who, harness);
    if (id && open) set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], open: true } } }));
  };
  return (
    <Dialog title="Start a chat" subtitle={`In ${wsOf(get())}`} onClose={close} initialFocus="field" returnFocus={() => get().dialog !== null}
      main={{ children: grants ? yes : <>{yes}<kbd aria-hidden="true">⌘↩</kbd></>, ...(grants ? { variant: "grants" as const } : { byReturn: false, byChord: true }), onPress: start }}>
      <div className="dg-form">
        <TextArea label="First words" value={first} onChange={words.set} rows={3} help={words.back ? "Your words from before are kept." : undefined} placeholder="What should it do? Leave it empty to write in the chat." />
        {/* The same five as on the new chat page, in its order, and nothing folded away (build 229). */}
        <div className="pg-new-picks" role="group" aria-label="Who does it, and where">
          <WhoPicks value={by} onChange={(to) => { if (to.harness !== harness) setModel(MODELS[to.harness][0] ?? ""); setBy(to); }} />
          <PlacePicks value={at} onChange={setAt} />
        </div>
        {placeWarns(at) && <p className="pg-new-warns" role="status">{placeWarns(at)}</p>}
        <div className="dg-two">
          <Choose label="Model"><Select aria-label="Model" value={model} options={all(models)} onValueChange={setModel} /></Choose>
          <TextField label="Name" value={name} onChange={setName} spellCheck={false} help="Empty: from your first words." />
        </div>
        {/* It keeps its place where it is off, and says why. */}
        <Checkbox isSelected={open} onChange={setOpen} isDisabled={pool} description={pool ? `A chat on ${where} always runs in the sandbox.` : "This one chat could reach every host and your vaults. Its tab says so, and purlis records it. After a relaunch or a resume, the sandbox is back."}>Start without the sandbox</Checkbox>
        {open && <TextField label="Why, if you want it recorded" value={reason} onChange={setReason} help="Optional. Kept on this Mac with the record that this chat ran without the sandbox." />}
        {fresh && <p className="sh-refused">purlis has not run this profile before. It would run: <code>codex --model lantern-large</code></p>}
      </div>
    </Dialog>
  );
}

const LIVE = ["working", "needs", "stuck", "waiting"];
const reach = (id: string) => [id, ...under(get(), id)].filter((one) => ["working", "needs", "stuck"].includes(get().chats[one].state));
/** Every stop asks, as today, and shows each chat it stops by its workspace; it stops those and no other (137). */
export const stopAsks = (id: string) => { const ids = reach(id); if (ids.length > 0) askFor({ is: "stop", id, ids }); };
function byPlace(ids: string[]): [string, string[]][] {
  const s = get(), out = new Map<string, string[]>([[wsOf(s), []]]);
  for (const id of ids) out.set(s.chats[id].ws, [...(out.get(s.chats[id].ws) ?? []), id]);
  return [...out].filter(([, all]) => all.length > 0);
}
/** Chats by the workspace they work in; one that works for a chat elsewhere says for whom. */
function ByPlace({ ids, whom = false }: { ids: string[]; whom?: boolean }) {
  const s = useAll();
  const { theme } = useLook();
  // One place, and it is this one: nothing to tell apart.
  const places = byPlace(ids), alone = places.length === 1 && places[0][0] === wsOf(s);
  return places.map(([ws, all]) => (
    <section key={ws} className="dg-place-group"><h3 hidden={alone}>{ws === wsOf(s) ? "Here" : <><Dot ws={ws} /><span>In {ws}</span></>}</h3>
      <ul className="dg-list" aria-label={ws === wsOf(s) ? "Here" : `In ${ws}`}>{all.map((one) => {
        const chat = s.chats[one], asker = whom ? askerOf(s, chat) : undefined;
        return <li key={one} data-whom={asker ? "" : undefined}><Mark who={chat.who} state={chat.state} theme={theme} /><span>{chat.name}{asker && <em>for {asker.name}, in {asker.ws}</em>}</span><small>{SAID[chat.state]}</small></li>;
      })}</ul>
    </section>
  ));
}
function StopThese({ id, ids, more }: { id: string; ids: string[]; more?: boolean }) {
  const s = useAll();
  const chats = (n: number) => (n === 1 ? "1 chat" : `${n} chats`);
  const stop = () => {
    close();
    stopTree(id, ids);
    // One that started since was not shown, so it is asked about.
    const since = reach(id).filter((one) => !ids.includes(one));
    if (since.length > 0) setTimeout(() => askFor({ is: "stop", id, ids: since, more: true }), 120);
  };
  const inside = useRef<HTMLDivElement>(null), seen = useEnd(inside);
  const { name, from } = s.chats[id], one = ids.length === 1, only = s.chats[ids[0]];
  const title = more ? `Stop ${chats(ids.length)} more?` : one ? `Stop chat ${only.name}?` : `Stop chat ${name} and everything below it?`;
  const below = ids.filter((each) => each !== id).length;
  const line = more ? "Started while you read the list."
    : !one ? `${ids.includes(id) ? `${name} and the ${below} ${below === 1 ? "chat" : "chats"} below it stop` : `The ${below} chats below ${name} stop`}, deepest first. A chat that another chat started gets one short turn first, to write what it did, and the chat that asked is told you stopped it. Nothing outside them is touched.`
      : only.from !== undefined || (only.id !== id && from !== undefined) ? `${only.name} gets one short turn to write what it did, then it stops. The chat that asked is told you stopped it.` : `${only.name} stops. The chat stays.`;
  return (
    <AlertDialog title={title} onClose={close} description={<p>{line}</p>} summary={seen ? undefined : `${chats(ids.length)}. ${TO_END}`} main={{ children: one && !more ? "Stop chat" : `Stop ${chats(ids.length)}`, variant: "danger", unavailable: !seen, onPress: () => { if (seen) stop(); } }}>
      <div ref={inside} hidden />
      {(!one || more) && <ByPlace ids={ids} />}
    </AlertDialog>
  );
}

/** The foot's Stop asks only where one of them works for a chat in another workspace. Nothing is lost by it, so nothing is red. */
function Stopping({ ids, here }: { ids: string[]; here: boolean | "ws" }) {
  const s = useAll();
  const theirs = ids.filter((one) => { const asker = askerOf(s, s.chats[one]); return asker && !ids.includes(asker.id); });
  const waiting = ids.filter((one) => s.chats[one].state === "waiting").length;
  // To be judged, under Try (attack 60): a turn that is nearly done is not thrown away.
  const asks = document.documentElement.hasAttribute("data-turns"), [when, setWhen] = useState<"now" | "turn">("now"), later = asks && when === "turn", many = ids.length === 1 ? "1 chat" : `${ids.length} chats`;
  const stop = () => { close(); if (!later) return stopAll(here); say(`${many} ${ids.length === 1 ? "stops" : "stop"} when ${ids.length === 1 ? "its turn ends" : "their turns end"}`); setTimeout(() => { if (get().stopped === null) stopAll(here); }, 5000); };
  return (
    <Dialog title={`Stop ${ids.length === 1 ? "1 chat" : `${ids.length} chats`}?`} subtitle={here === "ws" ? `In ${wsOf(s)}` : here ? `In ${PROJECTS[s.project]}` : "In every project"} onClose={close} main={{ children: later ? `Stop ${many} after their turn` : `Stop ${many}`, onPress: stop }} alternative={here === false ? undefined : { children: `Stop everything, ${wouldStop(s, false).length}`, onPress: () => { close(); stopAll(false); } }}>
      <div className="dg-form">{asks && <Parts label="When they stop" parts={[["now", "Stop now"], ["turn", "Let them finish their turn first"]] as const} now={when} choose={setWhen} />}<p className="dg-says">{theirs.length > 0 && `${theirs.length === 1 ? "One of them works" : `${theirs.length} of them work`} for a chat in another workspace, which then waits. `}{waiting > 0 && `${ids.length - waiting} work, and ${waiting} ${waiting === 1 ? "waits" : "wait"} on them. `}Browsers they opened close too. Nothing starts again by itself: "Let chats start", at the foot of the window, only lets them.</p><ByPlace ids={ids} whom />{here === "ws" && wouldStop(s, true).length > ids.length && <p className="dg-says"><button type="button" className="n-link" onClick={() => pressStop(true)}>Stop all {wouldStop(s, true).length} chats in {PROJECTS[s.project]}…</button></p>}</div>
    </Dialog>
  );
}
export function pressStop(here: boolean | "ws" = false) {
  const s = get(), ids = s.stopped === null ? wouldStop(s, here) : [];
  // Always asked, as for one project: a press at the foot of the window stops many at once (160 S4, 170).
  if (ids.length > 0) askFor({ is: "stopping", ids, here });
  else stopAll(here);
}
/** A workspace is not deleted while a chat runs in it, as today: who works there is named, those that work for others first. */
const atWorkIn = (ws: string) => { const s = get(); return Object.values(s.chats).filter((one) => one.project === s.project && one.ws === ws && LIVE.includes(one.state) && !one.id.startsWith("page:")).sort((a, b) => Number(!!askerOf(s, b)) - Number(!!askerOf(s, a))).map((one) => one.id); };
function InTheWay({ ws }: { ws: string }) {
  const ids = atWorkIn(ws), chats = ids.length === 1 ? "1 chat" : `${ids.length} chats`;
  const s = useAll(), others = ids.filter((one) => askerOf(s, s.chats[one])).length;
  const inside = useRef<HTMLDivElement>(null), seen = useEnd(inside);
  return (
    <AlertDialog title={`Stop ${chats} to delete ${ws}?`} onClose={close} summary={seen ? undefined : `${chats}. ${TO_END}`}
      description={<p>A workspace cannot be deleted while a chat is at work in it.{others > 0 && ` ${others === 1 ? "One works" : `${others} work`} for a chat in another workspace.`} Each gets one short turn to write what it did, then ends. What is in the workspace is asked about next.</p>}
      main={{ children: "Stop them first", variant: "danger", unavailable: !seen, onPress: () => { if (seen) stopTree(ids[0], ids); } }}>
      <div ref={inside} hidden /><ByPlace ids={ids} whom />
    </AlertDialog>
  );
}

/** Closing takes work out of sight that is nowhere else: named first, and it stays where it is. */
export const leaves = (id: string) => { const t = truthOf(get(), id); return t.loose.length > 0 || t.comments > 0 || t.words || get().themes[id] !== undefined; };
/** A theme it drafted goes with the chat unless it is kept: answered before anything ends. */
const withTheme = (id: string, to: string) => { const s = get(), name = s.themes[id]; if (name === undefined) return; set({ themes: Object.fromEntries(Object.entries(s.themes).filter(([one]) => one !== id)) }); say(to === "keep" ? `Kept the theme ${name}. It is in Settings, Appearance` : `Reverted the theme draft ${name}`); };
const Theme = ({ name, value, to }: { name: string; value: string; to: (value: string) => void }) => (
  <RadioGroup aria-label="Its theme draft" value={value} onChange={to} className="dg-radios dg-theirs">
    <span className="dg-label" aria-hidden="true">It drafted the theme {name}. Say what becomes of it</span>
    <Radio value="keep" description="It stays as a theme of yours.">Keep it</Radio>
    <Radio value="revert" description="The draft is deleted. There is no undo.">Revert it</Radio>
  </RadioGroup>
);
export function closeNow(id: string) {
  const s = get(), before = { order: s.order, tabs: s.tabs };
  if (frontOf(s) === id) closePane(id);
  set((now) => ({ order: now.order.filter((one) => one !== id) }));
  say(`Closed: ${s.chats[id].name}`, before);
}
function Leave({ id }: { id: string }) {
  const [theme, setTheme] = useState(""), draft = useAll().themes[id];
  const s = useAll(), t = truthOf(s, id), unsent = [t.comments ? `${t.comments} ${t.comments === 1 ? "comment" : "comments"}` : "", t.words ? "words you wrote" : ""].filter(Boolean).join(" and ");
  return <AlertDialog title={`Close ${t.name}?`} onClose={close} description={<p>{unsent && `${unsent[0].toUpperCase()}${unsent.slice(1)} ${t.comments === 1 && !t.words ? "is" : "are"} not sent. `}{t.loose.length > 0 && `${looseSays(t, "stays in its folder")} `}{t.branch && `Repos still shows its branch, ${t.branch}.`}</p>} main={{ children: "Close", unavailable: draft !== undefined && !theme, onPress: () => { if (draft !== undefined && !theme) return; close(); closeNow(id); if (draft !== undefined) withTheme(id, theme); rowSoon(); } }}>{draft !== undefined && <Theme name={draft} value={theme} to={setTheme} />}</AlertDialog>;
}
function End({ id }: { id: string }) {
  const s = useAll();
  const chat = s.chats[id];
  // One list by workspace and one count, as Stop has it: the choice is for all of them, wherever they work (146).
  const others = under(s, id).filter((one) => LIVE.includes(s.chats[one].state));
  const [theirs, setTheirs] = useState("keep"), [theme, setTheme] = useState(""), draft = s.themes[id], lacks = draft !== undefined && !theme;
  // Finished tasks it asked for have nobody left to read them: they close with it, by name.
  const rest = under(s, id).filter((one) => s.order.includes(one) && s.chats[one].state === "ended");
  const open = q().asks.filter((one) => one.chat === id && one.kind !== "stopped"), half = open.some((one) => q().drafts[one.id]?.trim());
  const typed = [lines.get(id), s.words[id], s.fin[id]?.words].some((one) => one?.trim()), notes = s.fin[id]?.comments.length ?? 0;
  const end = (smart = false) => {
    if (lacks) return;
    close();
    if (draft !== undefined) withTheme(id, theme);
    stopTree(id, theirs === "stop" ? [id, ...others] : [id]);
    if (tabOf(get()) && panesOf(tabOf(get())!.tree).includes(id)) closePane(id);
    set((now) => ({ order: now.order.filter((one) => one !== id && !rest.includes(one)), chats: { ...now.chats, [id]: { ...now.chats[id], state: "ended", doing: "Ended by you" } } }));
    say(smart ? `${chat.name} wrote its record and ended` : `Ended: ${chat.name}`);
    rowSoon();
  };
  return (
    <AlertDialog title={`End chat ${chat.name}?`} onClose={close}
      description={<>
        {open.length > 0 && <p className="dg-open">It asks: {open[0].q.replaceAll("`", "")}{open.length > 1 ? ` And ${open.length - 1} more.` : ""} {half ? "Your answer is not sent." : "Nobody has answered."}</p>}
        {(typed || notes > 0) && <p className="dg-open">{[typed && "Words you wrote to it", notes > 0 && `${notes} ${notes === 1 ? "comment" : "comments"}`].filter(Boolean).join(" and ")} {typed || notes > 1 ? "are" : "is"} not sent.</p>}
        <p>Ends the program it runs. There is no undo. Saving a record first lets the chat write what it did.</p>
        {rest.length > 0 && <p>{rest.length === 1 ? "A finished task closes" : `${rest.length} finished tasks close`} with it: {rest.slice(0, 3).map((one) => s.chats[one].name).join(", ")}{rest.length > 3 && ` and ${rest.length - 3} more`}.{rest.some((one) => truthOf(s, one).loose.length > 0) && " Files not committed stay in their folders."}</p>}
      </>}
      alternative={{ children: "End now", variant: "danger", unavailable: lacks, onPress: () => end() }}
      main={{ children: "Save a record, then end", unavailable: lacks, onPress: () => end(true) }}>
      {draft !== undefined && <Theme name={draft} value={theme} to={setTheme} />}
      {others.length > 0 && <>
        <RadioGroup aria-label="Chats it started" value={theirs} onChange={setTheirs} className="dg-radios dg-theirs">
          <span className="dg-label" aria-hidden="true">{others.length === 1 ? "1 chat it started is still at work" : `${others.length} chats it started are still at work`}</span>
          <Radio value="keep" description="They go on working. A task's report goes to this chat's workspace, where the next chat to start reads it.">Keep them running</Radio>
          <Radio value="stop" description="All of them are stopped now, in every workspace: each gets one short turn to write what it did, then ends. There is no undo.">Stop them</Radio>
        </RadioGroup>
        <div className="dg-places" tabIndex={others.length > 6 ? 0 : undefined} role="group" aria-label="Chats it started"><ByPlace ids={others} /></div>
      </>}
    </AlertDialog>
  );
}

/** A chat works in the folder: it is said before the change goes, not after (53). */
function DiscardThere({ id, at, file }: { id: string; at: string; file: string }) {
  const { chats, discarded } = useAll();
  return <AlertDialog title={`Discard this change while ${chats[id].name} works?`} onClose={close} description={<p>Discarding now changes {file} in the folder it works in. The change is gone then. There is no undo.</p>}
    main={{ children: "Discard anyway", variant: "danger", onPress: () => { close(); set({ discarded: [...discarded, at] }); say(`Discarded a change in ${file.split("/").at(-1)}`); } }} />;
}

function NewWorkspace({ from }: { from?: string }) {
  const s = useAll();
  const name = useDraft("workspace");
  const to = folderOf(name.value);
  const no = !name.value.trim() ? "Give it a name." : !to ? "Its folder needs a letter or a digit, a to z or 0 to 9." : workspacesOf(s).includes(to) ? `There is a workspace ${to} already.` : undefined;
  const make = () => {
    if (no) return;
    name.done();
    close();
    if (from) forkWs(to!); else makeWs(to!);
    say(`Made the workspace ${to}, only on this Mac`, undefined, "foot");
  };
  return (
    <Dialog title={from ? `Fork ${from}` : "New workspace"} subtitle={from ? "A new workspace with the same repos and the same words on what it is for. Its chats stay where they are." : "Chats with their own copies of your repos."} onClose={close} summary={no} main={{ children: "Make it", unavailable: no !== undefined, onPress: make }}>
      <div className="dg-form">
        <TextField label="Name" value={name.value} help={folderSays(name.value) ?? "Any name. Its folder is made from it."} spellCheck={false} onChange={name.set} />
      </div>
    </Dialog>
  );
}

/** From what the project's forges have, as today. A folder of this Mac comes in by opening it. */
function AddRepo() {
  const find = useDraft("repo");
  const shown = REPOS.filter((one) => one.includes(find.value.trim().toLowerCase()));
  const [one, choose] = useState("");
  const picked = shown.includes(one) ? one : shown.length === 1 ? shown[0] : "";
  const add = () => { if (!picked) return; find.done(); close(); addRepo(picked); };
  return (
    <Dialog title="Add a repo" subtitle={`To ${wsOf(get())}`} onClose={close} initialFocus="field"
      summary={picked ? undefined : <span className="dg-why" id="dg-why">{shown.length ? "Choose one." : "GitHub has no repo of that name."}</span>}
      main={{ children: picked ? `Add ${picked}` : "Add", unavailable: !picked, "aria-describedby": picked ? undefined : "dg-why", onPress: add }}>
      <div className="dg-form">
        <TextField label="Find a repo" value={find.value} spellCheck={false} onChange={find.set} help="Those your GitHub account can see" />
        <RadioGroup aria-label="Repo" value={picked || null} onChange={choose} className="dg-radios">{shown.map((repo) => <Radio key={repo} value={repo}>{repo}</Radio>)}</RadioGroup>
        <p className="wi-quiet">It is cloned into this workspace. A repo that is a folder on this Mac: open that folder.</p>
      </div>
    </Dialog>
  );
}

const LATER = "Decide later";
export function Dialogs() {
  const { dialog, leaving, chats, it } = useAll();
  if (leaving) {
    const { ids, go } = leaving;
    return <LeaveQuestion names={ids.map((id) => chats[id].name)} moved={ids.includes(KEEP) && it.changed} busy={false} onKeep={() => set({ leaving: null })} onDiscard={() => { set({ leaving: null }); discard(ids); go(); }} onSave={() => { set({ leaving: null }); ids.forEach(save); go(); }} />;
  }
  if (dialog === null) return null;
  if (dialog.is === "discard") return <DiscardThere {...dialog} />;
  if (dialog.is === "modal") {
    if (dialog.row === 67 && atWorkIn(dialog.name ?? "search-rewrite").length > 0) return <InTheWay ws={dialog.name ?? "search-rewrite"} />;
    const plain = modalOf(dialog.row, dialog.name), read = plain && real(plain, dialog), { row, chat, ask, at = 1, of: total = 1 } = dialog;
    // Opened from its ask: leaving it answers nothing, and the ask stays in the hand.
    // Nobody accepted anything before: purlis's own rules hold (152 M1).
    const of = read && row === 14 && !ask ? { ...read, lines: ["You have not given these. purlis's strict rules hold until you do."] } : read && ask ? { ...read, subtitle: total > 1 ? `${at} of ${total} projects whose policy changed` : read.subtitle, startsOn: "the title", escape: LATER, answers: read.answers.map((each) => (each.kind === "way out" ? { ...each, words: LATER } : each)) } : read;
    return of ? <Shaped key={`${row}${ask ?? ""}`} about={`${row} ${of.title} ${chat ?? dialog.name ?? ""}`} of={of} onDone={(answer) => {
      close();
      if (answer === of.escape || of.answers[0].words === answer) return;
      const next = nextOf(row, answer);
      if (next) { setTimeout(() => way.go(next, { name: dialog.name, chat }), 250); return; }
      if (row === 50 && dialog.name) { const { name } = dialog; setTimeout(() => naming.file(name), 250); return; }
      if (row === 2) return set({ way: "reopen" });
      if (row === 14 && ask && answer === "Loosen 3 rules") {
        finish(ask, "3 rules are loosened");
        putSettings({ loosened: true });
        const next = policies()[0];
        if (next && at < total) setTimeout(() => readPolicy(next.id, at + 1, total), 200);
        return;
      }
      if (row === 67) { const ws = dialog.name ?? "search-rewrite"; deleteWs(ws); return say(`Deleted the workspace ${ws}`, undefined, "foot"); }
      if (row === 70) { const it = Object.values(get().chats).find((one) => branchOf(one)?.name === dialog.name); if (it && !mergeOf(it.id)) return undefined; const says = `Merged \`${dialog.name ?? "its branch"}\` into \`main\``; receipt(says, it?.id ?? frontOf(get()) ?? null); return undefined; }
      if (row === 71) { const it = Object.values(get().chats).find((one) => branchOf(one)?.name === dialog.name); if (it && isFive(it.id)) { discardOf(it.id); return say(`Discarded the folder of ${dialog.name}`); } }
      if (row === 73 && dialog.name === "main") { mainWent(); receipt("Pushed `main`", chat ?? frontOf(get()) ?? null); return undefined; }
      if (row === 73) { const it = Object.values(get().chats).find((one) => branchOf(one)?.name === dialog.name); if (it) putFin(it.id, { out: true }); }
      if (row === 73 || row === 74) { const says = row === 73 ? `Pushed \`${dialog.name ?? "its branch"}\`. Its pull request is open` : `Merged the pull request of \`${dialog.name ?? "its branch"}\` into \`main\``; receipt(says, chat ?? frontOf(get()) ?? null); return undefined; }
      // The project's state, and no word about a chat.
      if (row === 16) { set({ published: { ...going }, local: false }); return say(`${PROJECTS[get().project]} is ${going.open ? "public" : "private"} on ${going.on} now, at ${going.at}`, undefined, "foot"); }
      // What came of it stands at the foot, whole: a tab cuts it.
      if (row === 76 && get().first) return say(savedSays(standOf(get()), "3 files"), undefined, "foot");
      if (row === 14) putSettings({ loosened: true });
      if (row === 42 && chat) set((s) => ({ chats: { ...s.chats, [chat]: { ...s.chats[chat], open: true, state: "idle", doing: "Restarted without the sandbox" } } }));
      say(row === 76 ? "Saved 3, pushed 2" : row === 66 ? `Published ${dialog.name ?? "checkout-flow"}. Whoever can read the repo can read it` : row === 14 ? `3 rules are loosened in ${PROJECTS[get().project]}. New chats follow it; a chat already running follows it once you restart it.` : `${answer}: pressed. Nothing goes here, it is a prototype`);
    }} /> : null;
  }
  return dialog.is === "help" ? <Help close={close} /> : dialog.is === "versions" ? <Versions close={close} drop={dialog.drop} /> : dialog.is === "hand" ? <HandTo id={dialog.id} close={close} /> : dialog.is === "start" ? <Start program={dialog.harness} at={dialog.at} picked={dialog.picked} /> : dialog.is === "end" ? <End id={dialog.id} /> : dialog.is === "leave" ? <Leave id={dialog.id} /> : dialog.is === "stopping" ? <Stopping {...dialog} /> : dialog.is === "stop" ? <StopThese key={dialog.ids.join()} {...dialog} /> : dialog.is === "repo" ? <AddRepo /> : <NewWorkspace from={"from" in dialog ? dialog.from : undefined} />;
}
/** Asked only where something would stop: else closing a chat is a press with Undo. */
export const endAsks = (id: string) => [id, ...under(get(), id)].some((one) => ["working", "needs", "stuck"].includes(get().chats[one].state));
