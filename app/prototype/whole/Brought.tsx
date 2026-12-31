// PROTOTYPE (#10909), throwaway: never merged. Finished work in the chat's own pane: one honest sentence, the change, one main button.
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { Check, ChevronRight, MessageSquare, Minus, TriangleAlert } from "lucide-react";
import { Button } from "../../src/ui/button/Button";
import { askFor } from "./dialogs";
import { at, backTo, branchName, doneWith, elsewhere, finOf, goBackTo, goNext, hasBoth, isFinished, keepComment, nextAfter, pieceOf, putFin, send, sentenceOf, showsChanges, type Changed, type Comment, type Hunk } from "./finished";
import { changedIn } from "./pages";
import { get, openChat, set, toTerminal } from "./store";
import { More, Parts, useAll } from "./ui";

const count = (all: Changed[], sign: string) => all.flatMap((one) => one.hunks).flatMap((one) => one.lines).filter((one) => one.startsWith(sign)).length;
const some = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
/** What was in sight, what is folded and how far it was read, by chat: Undo and coming back find it so. */
const kept = new Map<string, { top: number; seen: Set<string>; shut: string[]; viewed: string[] }>();
const keptOf = (id: string) => { const had = kept.get(id) ?? { top: 0, seen: new Set<string>(), shut: [], viewed: [] }; kept.set(id, had); return had; };
export const pieceFor = (id: string) => { const s = get(), chat = s.chats[id], branch = branchName(chat); return pieceOf(chat, branch ? changedIn(branch, s.discarded) : []); };
/** When a main button was last pressed: the next piece is another page, and its button stands at the same place. */
const pressed = { current: 0 };
/** ⌘⇧D, wherever the keyboard is: a failed test stops it, and what is not sent does. */
let said: ((says: string) => void) | null = null;
export function doneByKey(id: string) { const no = doneWith(id, pieceFor(id), true); if (no) setTimeout(() => said?.(no), 60); }

/** Changes | Terminal, in the pane's head. */
export function Both({ id }: { id: string }) {
  const s = useAll();
  if (!hasBoth(s, id)) return null;
  return <Parts className="fw-both" label="What this pane shows" parts={[["changes", "Changes"], ["terminal", "Terminal"]] as const} now={showsChanges(s, id) ? "changes" : "terminal"} choose={(on) => { putFin(id, { on, ...(on === "changes" && !s.fin[id]?.seen ? { seen: new Date().toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }) } : {}) }); if (on === "terminal") toTerminal(); }} />;
}

export function FinishedWork({ id }: { id: string }) {
  const s = useAll();
  const chat = s.chats[id], fin = finOf(s, id), branch = branchName(chat);
  const piece = pieceOf(chat, branch ? changedIn(branch, s.discarded) : []);
  const works = ["working", "needs"].includes(chat.state), fresh = isFinished(chat);
  const back = fin.since !== undefined, since = back && !fin.all;
  // After it came back, its lines stand as they are now.
  const now = !back ? piece.files : piece.files.map((one) => ({ ...one, hunks: one.hunks.map((each) => ({ ...each, lines: each.lines.flatMap((line) => { const by = fin.sent.find((two) => two.is === "changed" && two.file === one.file && two.hunk === each.id && two.line === line); return by ? [...(line[0] === "+" ? [] : [`- ${line.slice(2)}`]), `+ ${line.slice(2)} // ${by.says.slice(0, 48)}`] : [line]; }) })) }));
  const files = since ? fin.since! : now;
  const mine = keptOf(id);
  const box = useRef<HTMLDivElement>(null);
  const [shut, setShut] = useState(mine.shut), [viewed, setViewed] = useState(mine.viewed), [rest, setRest] = useState(false), [whole, setWhole] = useState(false);
  const [seen, setSeen] = useState(mine.seen.size), [note, setNote] = useState("");
  const [field, setField] = useState<{ file: string; hunk: string; line: string; from: number; to: number; had?: Comment } | null>(null);
  const [marked, setMarked] = useState<{ hunk: string; from: number; to: number } | null>(null);
  Object.assign(mine, { shut, viewed });
  useEffect(() => { said = setNote; return () => { said = null; }; }, []);
  useLayoutEffect(() => { box.current!.scrollTop = mine.top; }, [mine]);
  // What was in sight: a file counts once its last line was.
  useEffect(() => {
    const root = box.current!;
    const look = new IntersectionObserver((all) => { for (const one of all) if (one.isIntersecting) mine.seen.add((one.target as HTMLElement).dataset.end!); setSeen(mine.seen.size); }, { root });
    for (const one of root.querySelectorAll("[data-end]")) look.observe(one);
    return () => look.disconnect();
  }, [mine, files.length, rest]);
  const fold = (file: string) => setShut((was) => (was.includes(file) ? was.filter((one) => one !== file) : [...was, file]));
  const open = (file: string, hunk: Hunk, from: number, to = from, had?: Comment) => setField({ file, hunk: hunk.id.replace(/s$/, ""), line: hunk.lines[Math.min(from, to)], from: Math.min(from, to), to: Math.max(from, to), had });

  // ---- The sentence, and the one next press
  const proof = sentenceOf(piece), failed = piece.proof.is === "failed" && !back, lost = fin.clash && piece.loose ? `Not merged: ${some(piece.loose, "file")} ${piece.loose === 1 ? "is" : "are"} not committed` : "Not merged: main changed the same lines";
  const words = fin.words?.trim() ?? "", n = fin.comments.length;
  const unsent = n > 0 || words !== "";
  const state = fin.held ? "held" : unsent ? "send" : works ? "works" : fin.clash ? "clash" : fin.gone ? "gone" : !fresh ? "read" : failed && !fin.shown ? "failed" : "new";
  const top = works ? { says: `It works again. You see ${fin.seen ?? "what was there"}.`, warn: false, quiet: true }
    : fin.clash ? { says: lost, warn: true } : fin.gone === "pushed" ? { says: `Its runner is gone. You see what was pushed at ${fin.seen ?? "14:22"}.`, warn: true } : fin.gone === "only" ? { says: "Its runner is gone. What it changed was only there.", warn: true }
      : !fresh && fin.read ? { says: `You read this at ${fin.read}`, warn: false, quiet: true } : back ? { says: "npm test passed after the last edit", warn: false } : proof;
  const next = nextAfter(s, id), other = elsewhere(s), from = backTo(s);
  const main: [string, () => void] = state === "held" ? ["Take back", () => putFin(id, { held: false })]
    : state === "send" ? [n ? `Send ${some(n, "comment")}` : "Send", () => send(id, piece)]
      : state === "clash" ? ["Ask it to fix", () => { putFin(id, { words: piece.loose ? `Commit the ${piece.loose} files that are not committed yet.` : `Merge main into ${branch} and keep both sides where they meet.` }); setTimeout(() => box.current?.parentElement?.querySelector<HTMLElement>(".fw-foot textarea")?.focus(), 30); }]
        : state === "failed" ? ["Show what failed", () => putFin(id, { shown: true })]
          : state === "works" || state === "read" ? (next ? ["Next", () => void goNext(id)] : from ? [`Back to "${from.name.length > 24 ? `${from.name.slice(0, 23)}…` : from.name}"`, goBackTo] : ["Next", () => setNote("Nothing more to read here")])
            : [next ? "Done, next" : "Done", () => setNote(doneWith(id, piece) ?? "")];
  // A second press within a double press goes nowhere: the button says something else by then.
  const go = (act: () => void) => { if (performance.now() - pressed.current < 500) return; pressed.current = performance.now(); setNote(""); act(); };
  const hands = files.length, unseen = files.filter((one) => !mine.seen.has(one.file) && !shut.includes(one.file)).length;
  const last = !next && state !== "new" && state !== "failed";
  const under = note || (state === "held" ? "Goes when its turn ends." : last ? `Nothing more to read here.${other ? ` ${other} in other workspaces.` : ""}` : [next && `Next: ${s.chats[next].name}.`, fresh && unseen > 0 && `${unseen} of ${some(hands, "file")} not in sight yet.`].filter(Boolean).join(" "));
  void seen;
  // A line about the last press goes with what it spoke of.
  const had = useRef(state);
  useEffect(() => { if (had.current !== state && had.current === "send") setNote(""); had.current = state; }, [state]);

  // ---- Keys: a line, several, the file before and after
  const key = (event: KeyboardEvent) => {
    const on = event.target as HTMLElement;
    if (event.metaKey && event.key === "Enter") { event.preventDefault(); if (unsent) send(id, piece); return; }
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
      event.preventDefault(); const file = files.find((one) => one.file === here.dataset.file)!, hunk = file.hunks.find((one) => one.id === here.dataset.hunk)!, line = Number(here.dataset.line);
      open(file.file, hunk, marked?.hunk === hunk.id ? marked.from : line, marked?.hunk === hunk.id ? marked.to : line);
    }
  };
  const drag = useRef<{ hunk: string; from: number } | null>(null);
  const down = (hunk: Hunk, line: number) => (event: PointerEvent) => { if (event.button !== 0 || (event.target as Element).closest("button, textarea")) return; drag.current = { hunk: hunk.id, from: line }; setMarked({ hunk: hunk.id, from: line, to: line }); };
  const over = (hunk: Hunk, line: number) => () => { if (drag.current?.hunk === hunk.id) setMarked({ hunk: hunk.id, from: drag.current.from, to: line }); };
  const up = (file: string, hunk: Hunk, line: number) => (event: PointerEvent) => { const start = drag.current; drag.current = null; if (!start || start.hunk !== hunk.id || (event.target as Element).closest("button, textarea")) return; open(file, hunk, start.from, line); };
  const isMarked = (hunk: Hunk, line: number) => (marked?.hunk === hunk.id && line >= Math.min(marked.from, marked.to) && line <= Math.max(marked.from, marked.to)) || (field?.hunk === hunk.id && line >= field.from && line <= field.to);
  const same = fin.sent.filter((one) => one.is === "same").length;

  return (
    <div className="fw" role="region" tabIndex={-1} aria-label={`What ${chat.name} brought`} onKeyDown={key}>
      <div className="fw-body w-scroll" ref={box} onScroll={(event) => { mine.top = event.currentTarget.scrollTop; }}>
        <header className="fw-top">
          <h2 className="fw-proof" data-warn={top.warn || undefined} data-quiet={"quiet" in top || undefined}>
            {top.warn ? <TriangleAlert aria-hidden="true" /> : (proof.warn && !back) || piece.proof.is === "nothing" || piece.proof.is === "no file" || works ? <Minus aria-hidden="true" /> : <Check aria-hidden="true" />}
            {piece.output && !works && !fin.clash && !fin.gone && fresh ? <button type="button" aria-expanded={fin.shown === true} onClick={() => putFin(id, { shown: !fin.shown })}>{top.says}<ChevronRight aria-hidden="true" /></button> : <span>{top.says}</span>}
          </h2>
          {fin.shown && piece.output && <pre className="fw-out" aria-label="What npm test wrote">{piece.output.map((line, n) => <span key={n} data-bad={/^✗|failed$|expected/.test(line.trim()) && !/ 0 failed/.test(line) || undefined}>{line}{"\n"}</span>)}</pre>}
          <dl className="fw-facts">
            {(back || piece.asked) && <><dt>You asked</dt><dd>{back ? fin.asked : piece.asked}</dd></>}
            <dt>It says</dt><dd><Says text={fin.says ?? piece.says} whole={whole} turn={() => setWhole(!whole)} /></dd>
          </dl>
          <p className="fw-where">
            {[piece.bare ? "In the project's folder" : branch, !piece.bare && (fin.merged ? "merged into main" : files.length > 0 && "not merged"), piece.loose && !fin.merged && `${piece.loose} files not committed`, back && same > 0 && `${same} of ${some(fin.sent.length, "commented line")} not changed`].filter(Boolean).join(" · ")}
            {piece.by && <> · <More label={`Made by ${piece.by.length + 1} chats`} className="fw-by" icon={<span>made by {piece.by.length + 1} chats</span>} groups={[{ rows: piece.by.map((says) => ({ id: says, says, act: () => { const it = Object.values(get().chats).find((one) => one.name === says); if (it) openChat(it.id); else setNote(`${says} ended. What it made is in this branch.`); } })) }]} /></>}
          </p>
        </header>
        {files.length > 0 || back ? (
          <div className="fw-bar">
            {back && <Parts label="Which changes" parts={[["since", "Since you looked"], ["all", "Everything"]] as const} now={since ? "since" : "all"} choose={(to) => putFin(id, { all: to === "all" })} />}
            {files.length > 0 ? <More label={`${some(files.length, "file")}, go to one`} className="fw-files" icon={<><span>{some(files.length + (since ? 0 : piece.rest?.length ?? 0), "file")}</span>{!piece.bare && <span className="fw-n">+{count(files, "+")} −{count(files, "-")}</span>}</>} groups={[{ rows: files.map((one) => ({ id: one.file, says: one.file, act: () => { setShut((was) => was.filter((two) => two !== one.file)); setTimeout(() => { const to = [...box.current!.querySelectorAll<HTMLElement>(".pg-file")].find((two) => two.dataset.of === one.file); to?.scrollIntoView({ block: "start" }); to?.querySelector<HTMLElement>("[data-line]")?.focus({ preventScroll: true }); }, 200); } })) }]} /> : <span className="fw-n">No file changed since you looked</span>}
            {piece.bare && <span className="fw-n">No earlier version to compare with</span>}
          </div>
        ) : <p className="fw-none">What it found is in the terminal. <Button size="sm" variant="ghost" onPress={() => { putFin(id, { on: "terminal" }); toTerminal(); }}>Show the terminal</Button></p>}
        {files.map((one) => {
          const is = !shut.includes(one.file);
          return (
            <section key={one.file} className="pg-file" data-of={one.file} aria-label={one.file}>
              <h3><button type="button" aria-expanded={is} onClick={() => fold(one.file)}><ChevronRight aria-hidden="true" /><span>{one.file}</span>{one.note && !back && <em>{one.note}</em>}{!piece.bare && <small>+{count([one], "+")} −{count([one], "-")}</small>}</button>
                {s.ticks && <label className="fw-tick"><input type="checkbox" checked={viewed.includes(one.file)} onChange={(event) => { const on = event.target.checked; setViewed(on ? [...viewed, one.file] : viewed.filter((two) => two !== one.file)); if (on === is) fold(one.file); }} />Viewed</label>}</h3>
              {is && one.hunks.map((hunk) => {
                let line = hunk.from;
                return (
                  <div key={hunk.id} className="pg-hunk fw-hunk">
                    {hunk.at && <div><span>{hunk.at}</span></div>}
                    <ol className="pg-code">{hunk.lines.map((text, at_) => {
                      const sign = text[0] === "+" ? "new" : text[0] === "-" ? "gone" : undefined, no = sign === "gone" ? "" : line++;
                      const here = [...at(fin.comments, one.file, hunk, text), ...(back ? at(fin.sent, one.file, hunk, text) : [])];
                      const writing = field && field.hunk === hunk.id.replace(/s$/, "") && field.file === one.file && field.to === at_;
                      return (
                        <li key={at_} data-is={sign} data-line={at_} data-file={one.file} data-hunk={hunk.id} data-marked={isMarked(hunk, at_) || undefined} tabIndex={one === files[0] && hunk === one.hunks[0] && at_ === 0 ? 0 : -1} aria-label={`${no ? `Line ${no}` : "Removed line"}${sign === "new" ? ", added" : ""}: ${text.slice(2) || "empty"}${here.length ? `. ${some(here.length, "comment")}` : ""}. Return writes a comment`} role="button"
                          onPointerDown={down(hunk, at_)} onPointerEnter={over(hunk, at_)} onPointerUp={up(one.file, hunk, at_)}>
                          <i>{no}</i><b aria-hidden="true">{sign === "new" ? "+" : sign === "gone" ? "-" : " "}</b><code>{text.slice(2) || " "}</code>
                          {here.map((each) => <button key={each.id} type="button" className="fw-chip" tabIndex={-1} data-is={each.is} aria-label={`Your comment${each.is ? `, ${each.is === "changed" ? "changed since" : "not changed since"}` : ""}: ${each.says}`} onClick={() => !each.is && open(one.file, hunk, each.from, each.to, each)}><MessageSquare aria-hidden="true" />{each.is && <b>{each.is === "changed" ? "Changed since" : "Not changed since"}</b>}<span>{each.says}</span></button>)}
                          {writing && <Write key={`${hunk.id}${at_}`} was={field.had?.says ?? ""} lines={field.to - field.from + 1} done={(says) => { keepComment(id, { id: field.had?.id, file: one.file, hunk: hunk.id.replace(/s$/, ""), from: field.from, to: field.to, line: field.line, says }); const f = field; setField(null); setMarked(null); setTimeout(() => [...box.current?.querySelectorAll<HTMLElement>("[data-line]") ?? []].find((two) => two.dataset.hunk === hunk.id && Number(two.dataset.line) === f.to)?.focus({ preventScroll: true }), 20); }} />}
                        </li>
                      );
                    })}</ol>
                  </div>
                );
              })}
              <i data-end={one.file} aria-hidden="true" />
            </section>
          );
        })}
        {piece.rest && !since && (
          <section className="pg-file" aria-label="Generated and lock files">
            <h3><button type="button" aria-expanded={rest} onClick={() => setRest(!rest)}><ChevronRight aria-hidden="true" /><span className="fw-gen">{piece.rest.length} generated and lock files</span></button></h3>
            {rest && <ul className="fw-rest">{piece.rest.map((file) => <li key={file}>{file}</li>)}</ul>}
          </section>
        )}
      </div>
      <footer className="fw-foot">
        <textarea rows={1} aria-label="Say what is not right, or what comes next" placeholder="Say what is not right, or what comes next" value={fin.words ?? ""} spellCheck={false} onChange={(event) => putFin(id, { words: event.target.value })} />
        <span className="fw-acts">
          {state === "read" && fin.read && <Button variant="ghost" onPress={() => { set((now_) => ({ chats: { ...now_.chats, [id]: { ...now_.chats[id], news: true } }, result: null })); putFin(id, { read: undefined }); }}>Undo</Button>}
          {state === "failed" ? <Button variant="ghost" onPress={() => go(() => setNote(doneWith(id, piece) ?? ""))}>{next ? "Done, next" : "Done"}</Button>
            : piece.bare ? <Button variant="ghost" onPress={() => askFor({ is: "versions" })}>Keep versions</Button>
              : files.length > 0 && !fin.merged && branch && <Button variant="ghost" onPress={() => askFor({ is: "modal", row: 70, name: branch, chat: id })}>Merge…</Button>}
          <Button variant="primary" data-main="" onPress={() => go(main[1])}>{main[0]}</Button>
        </span>
        <p role="status">{under}</p>
      </footer>
    </div>
  );
}
/** The agent's own words: two lines, and all of them when asked for. */
function Says({ text, whole, turn }: { text: string; whole: boolean; turn: () => void }) {
  const box = useRef<HTMLSpanElement>(null), [cut, setCut] = useState(false);
  useLayoutEffect(() => { const el = box.current!; if (!whole) setCut(el.scrollHeight > el.clientHeight + 2); }, [text, whole]);
  return <><span ref={box} className="fw-says" data-whole={whole || undefined}>{text}</span>{(cut || whole) && <button type="button" className="n-link" aria-expanded={whole} onClick={turn}>{whole ? "Show less" : "Show all"}</button>}</>;
}
/** In the margin, over what is there: no line moves. Closing keeps the words; empty words are no comment. */
function Write({ was, lines, done }: { was: string; lines: number; done: (says: string) => void }) {
  const [says, setSays] = useState(was), field = useRef<HTMLTextAreaElement>(null), over = useRef(false);
  const end = (words: string) => { if (over.current) return; over.current = true; done(words); };
  useEffect(() => { field.current?.focus({ preventScroll: true }); field.current?.closest(".fw-write")?.scrollIntoView({ block: "nearest" }); }, []);
  return (
    <div className="fw-write" onPointerDown={(event) => event.stopPropagation()} onPointerUp={(event) => event.stopPropagation()} onBlur={(event) => { if (!event.currentTarget.contains(event.relatedTarget)) end(says); }}>
      <textarea ref={field} rows={2} aria-label={lines > 1 ? `Comment on ${lines} lines` : "Comment on this line"} placeholder={lines > 1 ? `About these ${lines} lines` : "About this line"} value={says} onChange={(event) => setSays(event.target.value)}
        onKeyDown={(event) => { if (event.metaKey) return; if ((event.key === "Enter" && !event.shiftKey) || event.key === "Escape") { event.preventDefault(); event.stopPropagation(); end(says); } }} />
      <span>{was && <Button size="sm" variant="ghost" onPress={() => end("")}>Remove</Button>}<Button size="sm" onPress={() => end(says)}>Keep</Button></span>
    </div>
  );
}
