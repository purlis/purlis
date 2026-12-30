// PROTOTYPE (#10909), throwaway: never merged. "Every modal" (137): all of them by group, one at a time, with a field to find,
// next and previous. It is no part of purlis, so it is drawn as the yellow bar is; the dialog in it is.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { set } from "../whole/store";
import { MODALS, MENDED } from "./mends";
import { Shaped } from "./shapes";
import { goHome, HOMES } from "./homes";

let shown: number | null = null;
const heard = new Set<() => void>();
export const showEvery = (row: number | null) => { shown = row; heard.forEach((one) => one()); };
const listen = (one: () => void) => { heard.add(one); return () => { heard.delete(one); }; };
const DECIDED = { keep: "Kept", merge: "Merged", better: "Better elsewhere" };

export function Every() {
  const row = useSyncExternalStore(listen, () => shown);
  const [words, setWords] = useState("");
  const [as, setAs] = useState<"first" | "second" | "refused" | "busy">("first");
  const [said, setSaid] = useState(""), [turn, setTurn] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => { setAs("first"); setSaid(""); setTurn(0); list.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" }); }, [row]);
  if (row === null) return null;
  const asked = words.trim().toLowerCase().split(/\s+/);
  const found = MODALS.filter((one) => { const text = `${one.row} ${one.title} ${one.group} ${one.shape} ${one.lines.join(" ")} ${one.answers.map((one) => one.words).join(" ")}`.toLowerCase(); return asked.every((word) => text.includes(word)); });
  const one = MODALS.find((one) => one.row === row) ?? MODALS[0], at = found.indexOf(one);
  const step = (by: number) => { if (found.length > 0) showEvery(found[at < 0 ? 0 : (at + by + found.length) % found.length].row); };
  const groups = [...new Set(found.map((one) => one.group))];
  const ways = [["first", "As it opens"], one.secondStep && ["second", "Its second step"], one.refusal && ["refused", "Refused"], one.answers.some((one) => one.busy) && ["busy", "At work"]].filter(Boolean) as [typeof as, string][];
  return createPortal(
    <div className="one-every" role="region" aria-label="Every modal" onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); showEvery(null); } }}>
      <div className="one-every-list" ref={list}>
        <header><h2>Every modal</h2><button type="button" onClick={() => showEvery(null)}>Close</button></header>
        <input type="search" aria-label="Find a modal" placeholder="Find: a word, a number, a shape" value={words} autoFocus onChange={(event) => setWords(event.target.value)} onKeyDown={(event) => { if (event.key === "ArrowDown" || event.key === "Enter") { event.preventDefault(); step(1); } if (event.key === "ArrowUp") { event.preventDefault(); step(-1); } }} />
        <p>{found.length} of {MODALS.length}</p>
        <div className="one-every-rows" tabIndex={-1}>{groups.map((group) => <section key={group}><h3>{group}</h3>{found.filter((one) => one.group === group).map((each) => <button key={each.row} type="button" aria-current={each === one} onClick={() => showEvery(each.row)}><b>{each.row}</b><span>{each.title}</span></button>)}</section>)}</div>
      </div>
      <div className="one-every-page">
        <header>
          <div><button type="button" onClick={() => step(-1)}>Previous</button><button type="button" onClick={() => step(1)}>Next</button><span>{one.row}. {one.shape}. {DECIDED[one.decision.what]}{one.decision.into ? ` into ${one.decision.into}` : ""}{MENDED.has(one.row) ? ". Changed after attack 10" : ""}</span></div>
          <div>{ways.map(([is, says]) => <button key={is} type="button" aria-pressed={as === is} onClick={() => { setAs(is); setTurn(turn + 1); }}>{says}</button>)}{HOMES[one.row] && <button type="button" className="one-home" onClick={() => { showEvery(null); goHome(one.row); }}>Show it where it belongs</button>}<button type="button" onClick={() => { showEvery(null); set({ dialog: { is: "modal", row: one.row } }); }}>Open it over the window</button></div>
        </header>
        <div className="one-every-stage" tabIndex={0} role="group" aria-label="The modal">
          <Shaped key={`${one.row}/${as}/${turn}`} of={one} place step={as === "second" ? 1 : 0} refused={as === "refused"} busy={as === "busy"} onDone={(answer) => { setSaid(answer); setTurn(turn + 1); }} />
          {said && <p role="status">Answered: {said}</p>}
        </div>
        <footer>
          <p><b>When</b> {one.comes}</p>
          <p><b>Keyboard</b> Starts on {one.startsOn}. Escape: {one.escape}.</p>
          {HOMES[one.row] && <p><b>Belongs</b> {HOMES[one.row].where}</p>}
          {one.decision.what !== "keep" && <p><b>What I would do</b> {one.decision.says}</p>}
          {one.also && <details><summary>{one.also.length} other {one.also.length === 1 ? "wording" : "wordings"}</summary><ul>{one.also.map((one) => <li key={one.when + one.words}><b>{one.when}</b> {one.words}</li>)}</ul></details>}
        </footer>
      </div>
    </div>,
    document.body,
  );
}
