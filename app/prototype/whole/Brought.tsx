// PROTOTYPE (#10909), throwaway: never merged. Finished work in the chat's own pane: one honest sentence, the change, one main button.
import { flushSync } from "react-dom";
import { noRemote } from "./folder";
import { NEXT, SEEN, SIGHT } from "../one/times";
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Act, wait } from "../notices/Act";
import { Check, ChevronRight, MessageSquare, Minus, TriangleAlert } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { askFor, startWith } from "./dialogs";
import { saidDone, WAITS_SAYS } from "../one/waiting";
import { openAsks } from "../notices/Hand";
import { put as putQ, useQ } from "../notices/queue";
import { sized } from "../one/still";
import { useRead } from "../notices/sight";
import { aheadOf, at, backTo, branchName, cannotMerge, changesOf, cutSays, secretSays, shutFirst, undrawn, doneWith, elsewhere, finOf, goBackTo, goNext, hasBoth, isFinished, keepComment, keySends, reopens, waitsOf, leftHalf, readyOf, keepWriting, nextAfter, notMerged, putFin, isLock, seenOf, send, unreadSays, showsChanges, truthOf, type Changed, type Comment, type Hunk } from "./finished";
import { HardLine, Pictures, Table } from "./Hard";
import { changedIn } from "./pages";
import { get, openChat, say, set, stopChat, toTerminal, type S } from "./store";
import { More, Parts, useAll } from "./ui";

const count = (all: Changed[], sign: string) => all.flatMap((one) => one.hunks).flatMap((one) => one.lines).filter((one) => one.startsWith(sign)).length;
const some = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
/** What was in sight, what is folded and how far it was read, by chat: Undo and coming back find it so. */
const kept = new Map<string, { top: number; shut: string[] }>();
const keptOf = (id: string) => { const had = kept.get(id) ?? { top: 0, shut: shutFirst(id) }; kept.set(id, had); return had; };
const changedFor = (id: string) => { const s = get(); return changesOf(s, s.chats[id], (name) => changedIn(name, s.discarded)); };
/** The next piece is another page, and its button stands at the same place. So a press counts by when the hand made it, not by when a busy
 *  page came to it: none that was made before the next piece had stood there for half a second. A key that is held down is one press. */
const press = { made: 0, shown: 0, on: "" };
const makes = (event: Event) => { if (!(event as unknown as KeyboardEvent).repeat) press.made = event.timeStamp; };
for (const one of ["pointerdown", "keydown", "click"]) addEventListener(one, makes, true);
function onePress(act: () => void) {
  if (press.made < press.shown + NEXT) return;
  press.shown = Infinity;
  act();
  requestAnimationFrame(() => requestAnimationFrame(() => { press.shown = performance.now(); }));
}
/** After a press nothing that does something else stands where it was pressed: where a button says another thing now, that takes no press
 *  before it has stood there for 1.5 s. */
const sameSpot = (says: string) => { if (press.on !== "" && press.on !== says && press.made < press.shown + SIGHT) return false; press.on = says; return true; };
/** ⌘⇧D, wherever the keyboard is: a failed test stops it, and what is not sent does. */
let said: ((says: string) => void) | null = null;
export function doneByKey(id: string) { onePress(() => { const no = doneWith(id, true); if (no) setTimeout(() => said?.(no), 60); }); }

/** A folder somebody works in is not thrown away: first it stops, as for a merge. */
const STOPS = "It works. Stop it first.";
/** Changes | Terminal, in the pane's head. */
export function Both({ id }: { id: string }) {
  const s = useAll();
  if (!hasBoth(s, id)) return null;
  return <Parts className="fw-both" label="What this pane shows" parts={[["changes", "Changes"], ["terminal", "Terminal"]] as const} now={showsChanges(s, id) ? "changes" : "terminal"} choose={(on) => { putFin(id, { on, ...(on === "changes" && !s.fin[id]?.seen ? { seen: new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) } : {}) }); if (on === "terminal") toTerminal(); }} />;
}

export function FinishedWork({ id }: { id: string }) {
  const s = useAll();
  const chat = s.chats[id], fin = finOf(s, id), branch = branchName(chat);
  const t = truthOf(s, id, changedFor(id)), piece = t.piece, sendIt = () => send(id, changedFor(id));
  // It already asks to push or to merge: the one next press is that ask.
  const wants = useQ().asks.find((one) => one.chat === id && ["push", "merge", "tag", "release"].includes(one.kind));
  const works = chat.state === "working" || (chat.state === "needs" && !wants), fresh = isFinished(chat) || (wants !== undefined && !works);
  const back = fin.since !== undefined, since = back && !fin.all;
  // After it came back, its lines stand as they are now.
  const now = !back ? piece.files : piece.files.map((one) => ({ ...one, hunks: one.hunks.map((each) => ({ ...each, lines: each.lines.flatMap((line) => { const by = fin.sent.find((two) => two.is === "changed" && two.file === one.file && two.hunk === each.id && two.line === line); return by ? [...(line[0] === "+" ? [] : [`- ${line.slice(2)}`]), `+ ${line.slice(2)} // ${by.says.slice(0, 48)}`] : [line]; }) })) }));
  // Files never in sight before it was sent back stand in "Since you looked" too: sending is not looking.
  const listed = since ? [...fin.since!, ...now.filter((one) => fin.left?.includes(one.file) && !fin.since!.some((two) => two.file === one.file))] : now;
  const mine = keptOf(id);
  const box = useRef<HTMLDivElement>(null);
  const [shut, setShut] = useState(mine.shut), [rest, setRest] = useState(false), [made_, setMade] = useState(0), [whole, setWhole] = useState(false);
  const [seen, setSeen] = useState(0), [note, setNote] = useState("");
  const [field, setField] = useState<{ file: string; hunk: string; line: string; from: number; to: number; had?: Comment } | null>(null);
  // While a field is open the list stands as it stood when it was opened: the box, its words and its cursor stay, whatever the turn does (61.2).
  const stood = useRef(listed), caret = useRef(0), closed = useRef(0);
  const has = field && listed.find((one) => one.file === field.file)?.hunks.some((one) => one.id.replace(/s$/, "") === field.hunk), full = field && now.find((one) => one.file === field.file);
  if (!field) stood.current = listed; else if (!stood.current.some((one) => one.file === field.file) && full) stood.current = has ? listed : [...listed.filter((one) => one.file !== field.file), full];
  const files = field && t.plant !== "moves" ? stood.current : listed;
  const [marked, setMarked] = useState<{ hunk: string; from: number; to: number } | null>(null);
  Object.assign(mine, { shut });
  useEffect(() => { said = setNote; return () => { said = null; }; }, []);
  useLayoutEffect(() => { box.current!.scrollTop = mine.top; }, [mine]);
  // What was read, by the one reader of "in view": a file counts once every line of it could be read.
  useRead(box, (name) => seenOf(id).has(name), (names) => { for (const one of names) seenOf(id).add(one); setSeen((n) => n + 1); });
  const fold = (file: string) => setShut((was) => (was.includes(file) ? was.filter((one) => one !== file) : [...was, file]));
  const open = (file: string, hunk: Hunk, from: number, to = from, had?: Comment) => { caret.current = 0; const on = { file, hunk: hunk.id.replace(/s$/, ""), line: hunk.lines[Math.min(from, to)], from: Math.min(from, to), to: Math.max(from, to) }; putFin(id, { writing: { ...on, id: had?.id, says: had?.says ?? "" } }); setField({ ...on, had }); };
  // Its words went on, by a key or as it was sent: the field is over. And a page that goes keeps what stands in its field.
  useEffect(() => { if (field && !fin.writing) setField(null); }, [field, fin.writing]);
  useEffect(() => () => { const open_ = finOf(get(), id).writing, all_ = finOf(get(), id).comments, left = open_ ?? (/* The press that left the page closed it. */ performance.now() - closed.current < 1000 ? all_.filter((one) => one.half).at(-1) : undefined), at_ = caret.current; setTimeout(() => { keepWriting(id); const all = finOf(get(), id).comments, one = left ? all.find((two) => two.id === left.id) ?? all.at(-1) : undefined; if (one?.half) reopens.set(id, { id: one.id, caret: at_ }); }); }, [id]);
  // Come back to: the field that was open is open.
  useEffect(() => {
    const was = reopens.get(id), had = was && finOf(get(), id).comments.find((one) => one.id === was.id); reopens.delete(id);
    if (!was || !had?.half) return;
    const one = now.find((two) => two.file === had.file), hunk = one?.hunks.find((two) => two.id === had.hunk), at_ = hunk?.lines.findIndex((line) => line === had.line || line.startsWith(`+ ${had.line.slice(2)} // `)) ?? -1;
    if (!one || !hunk || at_ < 0) return;
    open(one.file, hunk, at_ - (had.to - had.from), at_, had); caret.current = was.caret;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  // Under 560 px what is not the next press goes into the menu.
  const [tight, setTight] = useState(false), whole_ = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => { const el = whole_.current!, look = () => setTight(el.clientWidth < 560); look(); const seen_ = sized(look); seen_.observe(el); return () => seen_.disconnect(); }, []);
  const openAsk = () => { putQ((now_) => ({ turned: { ...now_.turned, [wants!.id]: true } })); openAsks("project"); setTimeout(() => { const card = document.querySelector<HTMLElement>(`[data-view="asks"] [data-ask="${wants!.id}"]`); card?.scrollIntoView({ block: "nearest" }); card?.focus({ preventScroll: true }); }, 200); };

  // ---- The sentence, and the one next press
  const failed = piece.proof.is === "failed", why = cannotMerge(t), refused = fin.clash && why?.sure && !t.gone ? why : undefined;
  const words = fin.words?.trim() ?? "", n = fin.comments.length, ready = readyOf(fin).length;
  const unsent = ready > 0 || words !== "";
  const waits_ = waitsOf(fin);
  const state = fin.held ? "held" : works ? "works" : wants && fresh ? "asks" : fin.gone ? "gone" : !fresh ? "read" : failed ? "failed" : "new";
  const next = nextAfter(s, id), other = elsewhere(s), from = backTo(s);
  const done_ = "Read";
  const againNow = useRef(() => {});
  const again = () => startWith([`Go on from the record of "${chat.name}".`, ...fin.comments.map((one) => `${one.file}: ${one.says}`), ...(words ? [words] : [])].join("\n"), chat.name);
  useEffect(() => { againNow.current = again; });
  const fix = (words_: string) => { putFin(id, { words: words_ }); setTimeout(() => box.current?.parentElement?.querySelector<HTMLElement>(".fw-foot textarea")?.focus(), 30); };
  const main: [string, () => void | Promise<void>] = t.plant === "turning" && unsent ? ["Send", sendIt] : state === "held" ? ["Take back", () => putFin(id, { held: false, waits: undefined })]
    : state === "asks" ? ["Open the ask", openAsk]
        // Never "Done, next" under the finger that opened the failure: that stands beside it, all the time.
        : state === "failed" && t.plant !== "turns" ? (fin.shown ? ["Ask it to fix", () => fix("npm test fails. Make it pass, and say what was wrong.")] : ["Show what failed", () => putFin(id, { shown: true })])
        : state === "failed" && !fin.shown ? ["Show what failed", () => putFin(id, { shown: true })]
          : state === "works" || state === "read" ? (next ? ["Next", () => void goNext(id)] : from ? [`Back to "${from.name.length > 24 ? `${from.name.slice(0, 23)}…` : from.name}"`, goBackTo] : ["Next", () => setNote("Nothing more to read here")])
            : [next ? `${done_}, next` : done_, () => setNote(doneWith(id) ?? "")];
  // Beside the field, and never in the place of another button: what goes on never turns into what sends (47.7).
  const sends: [string, () => void | Promise<void>] = fin.gone || t.discarded ? ["Start from this record", () => void again()] : ["Send", /* The words are taken at the press: what is typed after it, or a Stop, finds them gone or waiting (61.1, 61.4). Only the look of it takes its time. */ t.plant === "late" ? () => wait(SEEN).then(sendIt) : () => { sendIt(); return wait(SEEN); }];
  // A second press within a double press goes nowhere: the button says something else by then.
  const go = (act: () => void | Promise<void>, says = "") => { let made = undefined as void | Promise<void>; if (says !== "" && !sameSpot(says)) setNote("Not counted. It came just now. Press again."); else onePress(() => { setNote(""); if (says === "") press.on = ""; made = act(); }); return made; };
  const hands = since ? files.length : t.many, unread = unreadSays(t), waits = notMerged(s);
  const last = !next && state !== "new" && state !== "failed" && state !== "asks";
  const under = note || (refused && !unsent ? `Not merged: ${refused.says}.` : state === "held" ? WAITS_SAYS[waits_!] : state === "asks" ? `It waits for your answer: ${wants!.short.replaceAll("`", "")}.` : last ? `Nothing more to read here.${other ? ` ${other} in other workspaces.` : ""}` : [next && `Next: ${s.chats[next].name}.`, fresh && unread && `${unread}.`].filter(Boolean).join(" "));
  void seen;
  // A line about the last press goes with what it spoke of.
  const had = useRef(unsent);
  useEffect(() => { if (had.current && !unsent) setNote(""); had.current = unsent; }, [unsent]);
  // It has ended: the line that told to wait for that goes too.
  useEffect(() => { if (!works) setNote((was) => (/^It works\./.test(was) ? "" : was)); }, [works]);

  // ---- Keys: a line, several, the file before and after
  const key = (event: KeyboardEvent) => {
    const on = event.target as HTMLElement;
    if (event.metaKey && event.key === "Enter") { event.preventDefault(); const is = finOf(get(), id); if (readyOf(is).length === 0 && !is.words?.trim()) return; if (on.matches("textarea")) saidDone(on); if (is.gone || t.discarded) setTimeout(() => againNow.current()); else sendIt(); return; }
    if (on.closest("textarea")) return;
    const lines = [...box.current!.querySelectorAll<HTMLElement>("[data-line]")], here = on.closest<HTMLElement>("[data-line]"), by = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (by !== 0 && !event.metaKey && !event.ctrlKey) {
      event.preventDefault(); event.stopPropagation();
      if (event.altKey) { const heads = [...new Set(lines.map((one) => one.dataset.file))], file = heads[Math.max(0, Math.min(heads.length - 1, (here ? heads.indexOf(here.dataset.file) : by > 0 ? -1 : 0) + by))]; const to = lines.find((one) => one.dataset.file === file); to?.focus({ preventScroll: true }); to?.closest(".pg-file")?.scrollIntoView({ block: "start" }); setMarked(null); return; }
      const to = here ? lines[lines.indexOf(here) + by] : lines[0];
      if (!to) return;
      if (event.shiftKey && here && to.dataset.hunk === here.dataset.hunk) setMarked((was) => ({ hunk: here.dataset.hunk!, from: was && was.hunk === here.dataset.hunk ? was.from : Number(here.dataset.line), to: Number(to.dataset.line) })); else setMarked(null);
      to.focus({ preventScroll: true }); to.scrollIntoView({ block: "nearest" });
    } else if (event.key === "Enter" && here === on && here) {
      event.preventDefault(); const file = files.find((one) => one.file === here.dataset.file)!, hunk = file.hunks.find((one) => one.id === here.dataset.hunk)!, line = Number(here.dataset.line), had = finOf(get(), id).comments.find((one) => one.file === file.file && one.hunk === hunk.id.replace(/s$/, "") && line >= one.from && line <= one.to);
      // By keys too a remark can be changed and taken away.
      if (had && !marked) { open(file.file, hunk, had.from, had.to, had); return; }
      open(file.file, hunk, marked?.hunk === hunk.id ? marked.from : line, marked?.hunk === hunk.id ? marked.to : line);
    }
  };
  const drag = useRef<{ hunk: string; from: number } | null>(null);
  const down = (file: string, hunk: Hunk, line: number) => (event: PointerEvent) => {
    if (event.button !== 0 || (event.target as Element).closest("button, textarea")) return;
    // A field is open above: this press closes and keeps it, and the lines move up under the finger. So the line is the one it began on (attack 42).
    if (field) {
      const { clientX: x, clientY: y } = event;
      window.addEventListener("pointerup", (end) => {
        const on = Math.hypot(end.clientX - x, end.clientY - y) > 6 ? document.elementFromPoint(end.clientX, end.clientY)?.closest<HTMLElement>("[data-line]") : null;
        setTimeout(() => open(file, hunk, line, on?.dataset.hunk === hunk.id ? Number(on.dataset.line) : line));
      }, { once: true });
      return;
    }
    drag.current = { hunk: hunk.id, from: line }; setMarked({ hunk: hunk.id, from: line, to: line });
  };
  const over = (hunk: Hunk, line: number) => () => { if (drag.current?.hunk === hunk.id) setMarked({ hunk: hunk.id, from: drag.current.from, to: line }); };
  const up = (file: string, hunk: Hunk, line: number) => (event: PointerEvent) => { const start = drag.current; drag.current = null; if (!start || start.hunk !== hunk.id || (event.target as Element).closest("button, textarea")) return; open(file, hunk, start.from, line); };
  /** Everything sent since the person last said "Read", each with what became of it, as far as purlis saw it. */
  // A run that was asked for and the title over it read one source: the last run (252.1).
  const RUN = { passed: "Run, passed", failed: "Run, failed", skipped: "Run, passed, one test skipped", unknown: "Run" }[piece.proof.is as string] ?? "Not run again";
  const BECAME = { sent: "Nothing seen yet", changed: "Changed", same: "Not changed", gone: "Its line is gone" };
  const asked = [...(fin.asks ?? []).map((one, at_) => ({ id: `a${at_}`, says: one.says, is: /npm test/.test(one.says) && !one.stopped ? (one.done ? RUN : "Not run again yet") : one.stopped ? "Stopped before its end" : one.done ? "Answered" : "Nothing seen yet", show: false, went: one.went })), ...fin.sent.map((one) => ({ id: one.id, says: `${one.file.split("/").at(-1)}: ${one.says}`, is: BECAME[one.is ?? "sent"], show: one.is === "changed" && back, went: one.went ?? 0 }))].sort((a, b) => a.went - b.went);
  const isMarked = (hunk: Hunk, line: number) => (marked?.hunk === hunk.id && line >= Math.min(marked.from, marked.to) && line <= Math.max(marked.from, marked.to)) || (field?.hunk === hunk.id && line >= field.from && line <= field.to);
  const same = fin.sent.filter((one) => one.is === "same").length;
  // It stands in every view while something is not in main. What would surely be refused is said here, before any question.
  const canMerge = piece.files.length > 0 && t.merged !== "all" && !piece.bare && branch !== undefined && !wants && !t.gone;
  const merge = () => (why?.sure ? (putFin(id, { clash: true }), setNote("")) : why ? setNote(why.says) : askFor({ is: "modal", row: 70, name: branch, chat: id }));
  // Beside the verdict, never in its place: every line of these is one fact more.
  const facts: { says: string; warn?: boolean }[] = [
    ...(t.proof.more && !works ? [{ says: t.proof.more }] : []),
    ...(works ? [{ says: `It works again. ${fin.seen ? `You see the files as of ${fin.seen}` : "You see what was there"}.` }] : []),
    ...(!works && !fresh && t.read ? [{ says: `You read this at ${t.read}${unread ? `, ${unread}` : ""}.` }] : []),
    ...(t.gone === "pushed" ? [{ says: `Its runner is gone. You see the files as of ${fin.seen ?? "14:22"}, when it pushed.`, warn: true }] : t.gone === "only" ? [{ says: "Its runner is gone. What it changed was only there.", warn: true }] : []),
    ...t.secret.map((one) => ({ says: `${secretSays(one)}.`, warn: true })),
    ...(!fin.gone ? t.cut.map((one) => ({ says: `${cutSays(one)}.`, warn: true })) : []),
    ...(t.merged === "all" ? [{ says: `Merged into main of ${t.repo} at ${fin.mergedAt ?? "14:22"}${fin.pushed ? " and pushed" : ", on this Mac"}.` }] : t.merged === "some" ? [{ says: `${some(t.later.length, "change")} not in main. It was merged at ${fin.mergedAt ?? "14:22"}, before ${t.later.length === 1 ? "it" : "them"}.`, warn: true }] : []),
  ];
  // The tick says that nothing is doubtful, and that what is read was in sight.
  const well = !t.proof.warn && !["nothing", "no file", "unknown"].includes(piece.proof.is) && !works && !t.undone && !t.discarded && !((back || !fresh) && unread !== "");
  const hide = t.plant === "read" && !fresh && t.read, head = hide ? { says: `You read this at ${t.read}`, warn: false } : t.proof;
  const leaves = main[0].startsWith(done_);
  const more = [
    ...(canMerge && (tight || state === "failed") ? [{ id: "merge", says: "Merge…", act: merge }] : []),
    ...(fin.gone && !unsent ? [{ id: "again", says: "Start from this record", act: again }] : []),
    ...(piece.files.length > 0 && t.merged !== "all" && !piece.bare && branch && !fin.gone ? [{ id: "discard", says: "Discard…", act: () => (works ? setNote(STOPS) : askFor({ is: "modal", row: 71, name: branch, chat: id })) }] : []),
  ];

  return (
    <div className="fw" ref={whole_} role="region" tabIndex={-1} aria-label={`What ${chat.name} brought`} onKeyDown={key}>
      <div className="fw-body w-scroll" ref={box} onScroll={(event) => { mine.top = event.currentTarget.scrollTop; }}>
        <header className="fw-top">
          <h2 className="fw-proof" data-warn={head.warn || undefined}>
            {head.warn ? <TriangleAlert aria-hidden="true" /> : well || hide ? <Check aria-hidden="true" /> : <Minus aria-hidden="true" />}
            {piece.output ? <button type="button" aria-expanded={fin.shown === true} onClick={() => putFin(id, { shown: !fin.shown })}>{head.says}<ChevronRight aria-hidden="true" /></button> : <span>{head.says}</span>}
          </h2>
          {facts.length > 0 && <ul className="fw-now" role="status">{facts.map((one) => <li key={one.says} data-warn={one.warn || undefined}>{/^A (test lost|line looks)/.test(one.says) && <TriangleAlert aria-hidden="true" />}{one.says}</li>)}
            {/* What comes after a merge stays on the page: your own folder has none of it before main is pushed (S3 of the first hour). */}
            {t.merged === "all" && !fin.pushed && !noRemote(s) && <li className="fw-ahead">main is ahead by {aheadOf(s)}. <Button size="sm" onPress={() => askFor({ is: "modal", row: 73, name: "main", chat: id })}>Push</Button></li>}</ul>}
          {fin.shown && piece.output && <pre className="fw-out" aria-label="What npm test wrote">{piece.output.map((line, n) => <span key={n} data-bad={/^✗|failed$|expected/.test(line.trim()) && !/ 0 failed/.test(line) || undefined}>{line}{"\n"}</span>)}</pre>}
          <dl className="fw-facts">
            {(asked.length > 0 || piece.asked) && <><dt>You asked</dt><dd>{asked.length === 0 ? piece.asked : <ul className="fw-asked">{asked.map((one) => <li key={one.id}><span dir="auto">{one.says}</span> <small>{one.is}</small>{one.show && <Button size="sm" variant="ghost" onPress={() => { const to = box.current?.querySelector<HTMLElement>(`[data-comment="${one.id}"]`); to?.scrollIntoView({ block: "center" }); to?.closest<HTMLElement>("[data-line]")?.focus({ preventScroll: true }); }}>Show</Button>}</li>)}</ul>}</dd></>}
            {(fin.says ?? piece.says) && <><dt>{t.undone ? "It said" : "It says"}</dt><dd><Says text={`${t.undone ? "Before you went back: " : ""}${fin.says ?? piece.says}`} whole={whole} turn={() => setWhole(!whole)} /></dd></>}
          </dl>
          <p className="fw-where">
            {[piece.bare ? "In the project's folder" : branch, !piece.bare && !t.gone && !t.discarded && piece.files.length > 0 && (t.merged === "all" ? "merged into main" : t.merged === "some" ? `${some(t.later.length, "change")} not in main` : "not merged"), t.behind > 0 && t.merged !== "all" && `main has ${some(t.behind, "newer commit")}`, t.loose.length > 0 && `${some(t.loose.length, "file")} not committed`, back && same > 0 && `${same} of ${some(fin.sent.length, "commented line")} not changed`].filter(Boolean).join(" · ")}
            {piece.by && <> · <More label={`Made by ${piece.by.length + 1} chats`} className="fw-by" icon={<span>made by {piece.by.length + 1} chats</span>} groups={[{ rows: piece.by.map((says) => ({ id: says, says, act: () => { const it = Object.values(get().chats).find((one) => one.name === says); if (it) openChat(it.id); else setNote(`${says} ended. What it made is in this branch.`); } })) }]} /></>}
          </p>
        </header>
        {files.length > 0 || (back && !t.lost.length && !t.undone && !t.discarded) ? (
          <div className="fw-bar">
            {works && fin.newer && <span className="fw-newer" role="status">{some(fin.newer.length, "file")} changed since. <Button size="sm" variant="ghost" onPress={() => putFin(id, { since: fin.newer, newer: undefined, all: false })}>Show</Button></span>}
            {back && <Parts label="Which changes" parts={[["since", "Since you looked"], ["all", "Everything"]] as const} now={since ? "since" : "all"} choose={(to) => putFin(id, { all: to === "all" })} />}
            {files.length > 0 ? <More label={`${some(hands, "file")}, go to one`} className="fw-files" icon={<><span>{some(hands, "file")}{piece.bare && !/while this chat worked/.test(t.proof.says) ? " changed while this chat worked" : ""}</span><span className="fw-n">+{(count(files, "+") + undrawn(files, 0) + (since ? 0 : piece.restLines?.[0] ?? 0)).toLocaleString("en")} −{(count(files, "-") + undrawn(files, 1) + (since ? 0 : piece.restLines?.[1] ?? 0)).toLocaleString("en")}</span></>} groups={[{ rows: files.map((one) => ({ id: one.file, says: one.file, act: () => { setShut((was) => was.filter((two) => two !== one.file)); setTimeout(() => { const to = [...box.current!.querySelectorAll<HTMLElement>(".pg-file")].find((two) => two.dataset.of === one.file); to?.scrollIntoView({ block: "start" }); to?.querySelector<HTMLElement>("[data-line]")?.focus({ preventScroll: true }); }, 200); } })) }]} /> : null}
            {since && fin.since!.length === 0 && <span className="fw-n">{files.length > 0 ? `${some(files.length, "file")} you have not seen. Nothing else changed.` : "No file changed since you looked"}</span>}
          </div>
        ) : t.lost.length > 0 ? <p className="fw-none">It had changed {t.lost.slice(0, 3).join(", ")}{t.lost.length > 3 && ` and ${t.lost.length - 3} more`}. purlis has no copy of them.</p>
          : t.undone ? <p className="fw-none">{t.proof.says.includes(" at ") ? "These changes are no longer in your folder. Versions has them." : "What it wrote is not in the folder now. Versions has it."}</p> : t.discarded ? <p className="fw-none">Its folder is gone. The branch and its commits stay.</p>
          : <p className="fw-none">What it found is in the terminal. <Button size="sm" variant="ghost" onPress={() => { putFin(id, { on: "terminal" }); toTerminal(); }}>Show the terminal</Button></p>}
        {t.discarded && n > 0 && <ul className="fw-wrote" aria-label="What you wrote">{fin.comments.map((one) => <li key={one.id}><span>{one.file}</span> {one.says}</li>)}</ul>}
        {files.map((one) => {
          const is = !shut.includes(one.file);
          return (
            <section key={one.file} className="pg-file" data-of={one.file} aria-label={one.file}>
              <h3><button type="button" disabled={one.hard?.is === "none"} aria-expanded={one.hard?.is === "none" ? undefined : is} onClick={() => fold(one.file)}><ChevronRight aria-hidden="true" /><span>{one.file}</span>{one.note && !(piece.proof.is !== "after" && /^Edited after/.test(one.note)) && !(since && fin.since!.includes(one)) && <em>{one.note}</em>}{one.hard?.is !== "none" && <small>+{(count([one], "+") + undrawn([one], 0)).toLocaleString("en")} −{(count([one], "-") + undrawn([one], 1)).toLocaleString("en")}</small>}</button></h3>
              {one.hard && <HardLine id={id} one={one} open={() => { seenOf(id).add(one.file); setSeen((n) => n + 1); setNote(`${one.file.split("/").at(-1)} opens in its own app.`); }} />}
              {is && one.hard?.is === "picture" && <Pictures file={one.file} />}{is && one.hard?.rows && <Table file={one.file} rows={one.hard.rows} />}
              {is && one.hunks.map((hunk) => {
                let line = hunk.from;
                return (
                  <div key={hunk.id} className="pg-hunk fw-hunk">
                    {hunk.at && <div><span>{hunk.at}</span>{since && fin.sent.filter((two) => two.is === "gone" && two.file === one.file && two.hunk === hunk.id.replace(/s$/, "")).map((two) => <span key={two.id} className="fw-chip" data-is="gone"><MessageSquare aria-hidden="true" /><b>The line is gone</b> {two.says}</span>)}</div>}
                    <ol className="pg-code" data-read-part={one.file} data-read-key={`${one.file}\n${hunk.id}\n${hunk.lines.length}`}>{hunk.lines.map((text, at_) => {
                      const sign = text[0] === "+" ? "new" : text[0] === "-" ? "gone" : undefined, no = sign === "gone" ? "" : line++;
                      const here = [...at(fin.comments, one.file, hunk, text), ...at(fin.sent, one.file, hunk, text)];
                      const writing = field && field.hunk === hunk.id.replace(/s$/, "") && field.file === one.file && field.to === at_;
                      return (
                        <li key={at_} data-is={sign} data-line={at_} data-file={one.file} data-hunk={hunk.id} data-marked={isMarked(hunk, at_) || undefined} tabIndex={one === files[0] && hunk === one.hunks[0] && at_ === 0 ? 0 : -1} aria-label={`${no ? `Line ${no}` : "Removed line"}${sign === "new" ? ", added" : ""}: ${text.slice(2) || "empty"}${here.length ? `. ${some(here.length, "comment")}` : ""}. Return writes a comment`} role="button"
                          onPointerDown={down(one.file, hunk, at_)} onPointerEnter={over(hunk, at_)} onPointerUp={up(one.file, hunk, at_)}>
                          <i>{no}</i><b aria-hidden="true">{sign === "new" ? "+" : sign === "gone" ? "-" : " "}</b><code>{text.slice(2) || " "}</code>
                          {here.map((each) => <button key={each.id} type="button" className="fw-chip" tabIndex={-1} data-comment={each.id} data-is={each.is} aria-label={`Your comment${each.half && !each.is ? ", not finished" : ""}${each.is ? `, ${each.is === "sent" ? "sent" : each.is === "changed" ? "changed since" : each.is === "gone" ? "its line is gone" : "not changed since"}` : ""}: ${each.says}`} onClick={() => !each.is && open(one.file, hunk, each.from, each.to, each)}><MessageSquare aria-hidden="true" />{each.half && !each.is && <b>Not finished</b>}{each.is && <b>{each.is === "sent" ? "Sent" : each.is === "changed" ? "Changed since" : each.is === "gone" ? "The line is gone" : "Not changed since"}</b>}<span>{each.says}</span></button>)}
                          {writing && <Write key={`${hunk.id}${at_}`} was={field.had?.says ?? ""} caret={caret} lines={field.to - field.from + 1} taken={() => { const had = field.had!; return { get fin() { const now_ = get(), is = finOf(now_, id); return { ...now_.fin, [id]: { ...is, comments: [...is.comments.filter((two) => two.id !== had.id), had] } }; } }; }} live={(says) => putFin(id, { writing: { id: field.had?.id, file: one.file, hunk: field.hunk, from: field.from, to: field.to, line: field.line, says } })} done={(says, back_) => { /* Kept already, by what sent it. */ if (finOf(get(), id).writing) keepComment(id, { id: field.had?.id, file: one.file, hunk: hunk.id.replace(/s$/, ""), from: field.from, to: field.to, line: field.line, says, ...(back_ === "half" ? leftHalf(id, { id: field.had?.id, file: one.file, hunk: field.hunk, from: field.from, to: field.to, line: field.line, says }) : { half: undefined }) }); if (back_ === "half") closed.current = performance.now(); const f = field; flushSync(() => { setField(null); setMarked(null); }); /* In the same moment: by a timer it came after the keyboard had been sent elsewhere. */ if (back_ !== "half" || document.activeElement === document.body) [...box.current?.querySelectorAll<HTMLElement>("[data-line]") ?? []].find((two) => two.dataset.hunk === hunk.id && Number(two.dataset.line) === f.to)?.focus({ preventScroll: true }); }} />}
                        </li>
                      );
                    })}</ol>
                  </div>
                );
              })}
              
            </section>
          );
        })}
        {piece.rest && !since && piece.rest.filter(isLock).map((file) => <Made key={file} file={file} />)}
        {piece.rest && !since && (
          <section className="pg-file" aria-label="Generated files">
            <h3><button type="button" aria-expanded={rest} onClick={() => setRest(!rest)}><ChevronRight aria-hidden="true" /><span className="fw-gen">{some(piece.rest.filter((one) => !isLock(one)).length, "generated file")}</span></button>{rest && <Button size="sm" variant="ghost" onPress={() => setMade((n) => n + 1)}>Open all</Button>}</h3>
            {rest && <div className="fw-rest">{piece.rest.filter((one) => !isLock(one)).map((file) => <Made key={`${file}${made_}`} file={file} on={made_ > 0} />)}</div>}
          </section>
        )}
      </div>
      <footer className="fw-foot">
        <textarea rows={1} aria-label="Say what is not right, or what comes next" placeholder="Say what is not right, or what comes next" value={fin.words ?? ""} spellCheck={false} onChange={(event) => putFin(id, { words: event.target.value })}
          onKeyDown={(event) => { if (event.key !== "Enter" || event.shiftKey || event.metaKey || event.nativeEvent.isComposing) return; /* Words to a chat: Return sends, Shift-Return makes a line (60.6). */ event.preventDefault(); event.stopPropagation(); if (!words) return; saidDone(event.currentTarget); void go(sends[1]); }} />
        {unsent && (!fin.held || waits_ === "stopped") && <Act variant="primary" data-send="" counts={false} says={sends[0]} working={fin.gone || t.discarded ? sends[0] : "Sending"} icon={undefined} work={() => go(sends[1], sends[0])} />}
        <span className="fw-acts" data-tips="below">
          {state === "read" && fin.read && !t.discarded && <Button variant="ghost" onPress={() => { set((now_) => ({ chats: { ...now_.chats, [id]: { ...now_.chats[id], news: true } }, result: null })); putFin(id, { read: undefined }); }}>Not read</Button>}
          {state === "failed" ? null : piece.bare ? <Button variant="ghost" onPress={() => askFor({ is: "versions" })}>Versions</Button>
              : canMerge && !tight && <Button variant="ghost" onPress={merge}>Merge…</Button>}
          {more.length > 0 && <More label="More for this work" groups={[{ rows: more }]} />}
          <Act variant={(leaves && t.doubt) || unsent ? "secondary" : "primary"} data-main="" counts={false} says={main[0]} working={main[0]} work={() => go(main[1], main[0])} />
          {/* At the right edge for every piece: going on is never where a chat is sent back to work. */}
          {state === "failed" && <Button variant="ghost" data-done="" onPress={() => void go(() => setNote(doneWith(id) ?? ""))}>{next ? `${done_}, next` : done_}</Button>}
        </span>
        <p role="status">{under}{note === STOPS && works && <> <button type="button" className="n-link" onClick={() => { stopChat(id); setNote(""); }}>Stop</button></>}{refused && !unsent && !note && refused.fix && <> <button type="button" className="n-link" onClick={() => fix(refused.fix!)}>Ask it to fix</button></>}{!note && last && !next && waits.length > 0 && <> <button type="button" className="n-link" onClick={() => set((now_) => ({ find: { ids: waits, says: "Finished, not merged" }, left: { ...now_.left, top: "chats" }, shut: { ...now_.shut, left: false } }))}>{waits.length} not merged</button></>}</p>
      </footer>
    </div>
  );
}
/** A file a program wrote: folded, and not read until it was opened. */
function Made({ file, on = false }: { file: string; on?: boolean }) {
  const [open, turn] = useState(on), lines = isLock(file) ? ["    \"node_modules/money\": {", "-     \"version\": \"2.4.0\",", "+     \"version\": \"2.4.1\",", "      \"license\": \"MIT\""] : ["  // Written by the schema. Do not edit.", `- export type Customer = { id: string };`, `+ export type Buyer = { id: string };`];
  return (
    <section className="pg-file" aria-label={file}>
      <h3><button type="button" aria-expanded={open} onClick={() => turn(!open)}><ChevronRight aria-hidden="true" /><span>{file}</span><small>+1 −1</small></button></h3>
      {open && <div className="pg-hunk fw-hunk"><ol className="pg-code" data-read-part={file} data-read-key={file}>{lines.map((text, n) => <li key={n} data-is={text[0] === "+" ? "new" : text[0] === "-" ? "gone" : undefined}><i /><b aria-hidden="true">{text[0]}</b><code>{text.slice(2)}</code></li>)}</ol></div>}
    </section>
  );
}
/** The agent's own words: two lines, and all of them when asked for. */
function Says({ text, whole, turn }: { text: string; whole: boolean; turn: () => void }) {
  const box = useRef<HTMLSpanElement>(null), [cut, setCut] = useState(false);
  useLayoutEffect(() => { const el = box.current!; if (!whole) setCut(el.scrollHeight > el.clientHeight + 2); }, [text, whole]);
  return <><span ref={box} className="fw-says" data-whole={whole || undefined}>{text}</span>{(cut || whole) && <button type="button" className="n-link" aria-expanded={whole} onClick={turn}>{whole ? "Show less" : "Show all"}</button>}</>;
}
/** In the margin, over what is there: no line moves. Closing keeps the words; empty words are no comment. */
function Write({ was, caret, lines, live, taken, done }: { was: string; caret: { current: number }; lines: number; live: (says: string) => void; /** What its Undo puts back. */ taken: () => Partial<S>; done: (says: string, back: boolean | "half") => void }) {
  const [says, setSays] = useState(was), field = useRef<HTMLTextAreaElement>(null), over = useRef(false);
  // It goes back to its line only after Return, Keep or Escape: a press elsewhere has the keyboard already.
  const end = (words: string, back: boolean | "half" = true) => { if (over.current) return; over.current = true; done(words, back); };
  useEffect(() => { field.current?.focus({ preventScroll: true }); const at_ = caret.current > 0 && caret.current < was.length ? caret.current : was.length; field.current?.setSelectionRange(at_, at_); /* One writes on, never before what stands there. */ field.current?.closest(".fw-write")?.scrollIntoView({ block: "nearest" }); }, []);
  return (
    <div className="fw-write" onPointerDown={(event) => event.stopPropagation()} onPointerUp={(event) => event.stopPropagation()} onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) end(says, "half"); }}>
      <textarea ref={field} rows={2} aria-label={lines > 1 ? `Comment on ${lines} lines` : "Comment on this line"} placeholder={lines > 1 ? `About these ${lines} lines` : "About this line"} value={says} onSelect={(event) => { caret.current = event.currentTarget.selectionStart; }} onChange={(event) => { setSays(event.target.value); live(event.target.value); }}
        onKeyDown={(event) => { /* Its own keys keep it. They send nothing, also not what else is ready (60.2). */ if (event.metaKey && event.key === "Enter") { event.preventDefault(); if (!keySends()) event.stopPropagation(); end(says); return; } if (event.metaKey) return; if (was && says === "" && (event.key === "Backspace" || event.key === "Delete")) { event.preventDefault(); event.stopPropagation(); end(""); say("Your comment is gone", taken()); return; } if ((event.key === "Enter" && !event.shiftKey) || event.key === "Escape") { event.preventDefault(); event.stopPropagation(); end(says); } }} />
      <span>{was && <Button size="sm" variant="ghost" onPress={() => end("")}>Remove</Button>}<Button size="sm" onPress={() => end(says)}>Keep<kbd aria-hidden="true">↩</kbd></Button></span>
    </div>
  );
}
