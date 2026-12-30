// PROTOTYPE (#10909), throwaway: never merged. The page's one bar: the open questions and nothing else,
// what is decided with the way to each, things to try, and which build this is.
import { useEffect, useRef, useState } from "react";
import type { Look } from "../calm/themes";
import { SCENES } from "../scenes";
import type { Size } from "../world";
import { frontOf, get, panesOf, set, showEnd, tabOf, wsOf } from "../whole/store";
import { CHOICES, type Choices } from "../whole/versions";
import { add, make, put as putAsks } from "../notices/queue";
import { switches } from "../notices/switches";
import { put as putSettings, useSettings, type Speed } from "../settings/state";
import { openPage } from "../whole/pages";
import { eightBack, restAs } from "../whole/rests";
import { CASES, type How } from "../whole/cases";
import { KEEP, putIt } from "../whole/things";
import { churn, heavy } from "./heavy";
import { askFor } from "../whole/dialogs";
import { wayTo } from "../whole/first";
import { findInPane } from "../notices/Term";
import { comeBack } from "./leaders";
import { DECIDED } from "./decided";

declare const __ONE_BUILD__: { n: number; at: string };

/** Asked of the maintainer, with what there is to look at. An answer has a letter; the first is the one I
 *  recommend. Until its versions come from the chat that draws them, a question says so. */
const QUESTIONS: { key: string; asks: string }[] = [
  { key: "work", asks: "Which sign says a chat is working?" },
  { key: "tabs", asks: "How does a tab join its content?" },
  { key: "shape", asks: "Which shape has the ask card?" },
  { key: "foot", asks: "Has a project a colour of its own?" },
  { key: "persona", asks: "What does a persona's own tab begin with?" },
];
const answersTo = (key: string): [string, string][] => {
  if (key === "shape") return [["a", "A four lines, always the same"], ["b", "B the place on a row of its own"], ["c", "C who asks comes first"]];
  const known = (CHOICES as Record<string, { options: Record<string, string> }>)[key];
  return known ? Object.entries(known.options).filter(([, says]) => /^[ABC] /.test(says)) : [];
};

type Props = {
  look: Look; onLook: (to: Look) => void; choices: Choices; onChoice: (key: keyof Choices, to: string) => void; onScene: (size: Size) => void;
};
export function Bar(props: Props) {
  const [open, setOpen] = useState<"decided" | "try" | null>(null);
  const [small, setSmall] = useState<[number, number] | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (open === null) return undefined;
    const press = (event: PointerEvent) => { if (!box.current?.contains(event.target as Node)) setOpen(null); };
    addEventListener("pointerdown", press, true);
    return () => removeEventListener("pointerdown", press, true);
  }, [open]);
  const turn = (one: "decided" | "try") => setOpen(open === one ? null : one);
  return (
    <aside ref={box} className="one-bar" aria-label="Prototype: not part of purlis" onKeyDown={(event) => { if (event.key === "Escape" && open) { event.stopPropagation(); box.current?.querySelector<HTMLElement>("[aria-expanded=true]")?.focus(); setOpen(null); } }}>
      <Questions {...props} />
      <span className="one-gap" />
      <button type="button" aria-expanded={open === "decided"} onClick={() => turn("decided")}>What is decided</button>
      <button type="button" aria-expanded={open === "try"} onClick={() => turn("try")}>Try</button>
      <span className="one-build">Build {__ONE_BUILD__.n}, {__ONE_BUILD__.at}</span>
      {open === "decided" && (
        <div className="one-panel one-decided" role="region" aria-label="What is decided" tabIndex={0}>
          <p>Nothing here is a switch any more. Where the page differs from a line, the line is right.</p>
          {DECIDED.map((group) => (
            <section key={group.title}>
              <h2>{group.title}</h2>
              <ul>{group.lines.map((one) => <li key={one.says}><span>{one.says}</span>{one.show && <button type="button" aria-label={`Show me: ${one.says}`} onClick={() => { setOpen(null); one.show!(); }}>Show me</button>}</li>)}</ul>
            </section>
          ))}
        </div>
      )}
      {open === "try" && <Try {...props} done={() => setOpen(null)} onSmall={setSmall} />}
      {small && (
        <div className="one-small" role="dialog" aria-label="A small window">
          <div><button type="button" autoFocus onClick={() => setSmall(null)}>Close the small window</button></div>
          <iframe title="The same page in a small window" width={small[0]} height={small[1]} src={`${location.href.split("?")[0]}?bar=off&theme=${props.look}`} />
        </div>
      )}
    </aside>
  );
}
function Questions({ choices, onChoice }: Props) {
  const [at, setAt] = useState(0);
  const [, again] = useState(0);
  const open = QUESTIONS.filter((one) => answersTo(one.key).length > 0);
  if (open.length === 0) return <span>No question is open.</span>;
  const { key, asks } = open[at % open.length];
  const answers = answersTo(key);
  return (
    <>
      {open.length > 1 ? <button type="button" title="The next question" onClick={() => setAt((at + 1) % open.length)}>Question {(at % open.length) + 1} of {open.length} ›</button> : <span>To decide:</span>}
      <span><b>{asks}</b></span>
      {answers.map(([value, says]) => (
        <button key={value} type="button" aria-pressed={(key === "shape" ? switches.look : choices[key as keyof Choices]) === value} onClick={() => { if (key !== "shape") return onChoice(key as keyof Choices, value); switches.look = value; putAsks({}); again((n) => n + 1); }}>{says}</button>
      ))}
    </>
  );
}

const LOOKS: [Look, string][] = [["dark", "Dark"], ["light", "Light"], ["dark-high-contrast", "Dark, high contrast"], ["light-high-contrast", "Light, high contrast"], ["custom", "A theme of one's own"]];
const SPEEDS: [Speed, string][] = [["now", "at once"], ["slow", "in 1.5 s"], ["long", "in 14 s"], ["refused", "the next one is refused"]];
/** A chat that is not in view, so what it asks is seen in Asks and in the hand alone. */
const hidden = () => Object.values(get().chats).find((one) => one.project === get().project && one.ws !== wsOf(get()))?.id ?? frontOf(get())!;
function Try({ look, onLook, onScene, done, onSmall }: Props & { done: () => void; onSmall: (to: [number, number]) => void }) {
  const { speed } = useSettings();
  // The menu goes first, so what comes is seen.
  const after = (act: () => void) => () => { done(); setTimeout(act, 250); };
  const come = (card: string, to?: string) => after(() => { const id = to ?? frontOf(get()); if (id) add(make(card, id)); });
  const fails = after(() => {
    const tab = tabOf(get());
    if (!tab) return;
    const id = panesOf(tab.tree).at(-1)!;
    add(make("stopped", id));
    set((s) => ({ chats: { ...s.chats, [id]: { ...s.chats[id], doing: "Its session host went away" } } }));
  });
  return (
    <div className="one-panel one-try" role="group" aria-label="Try">
      <h2>A pane that is no chat</h2>
      <div>{([["file", "A file", "src/basket/keep.ts"], ["diff", "Changes", "basket-survives-a-reload"], ["note", "A memory", "Baskets are kept for 30 days"], ["persona", "A persona", "steward"], ["table", "Dispatches", "all"], ["vault", "A vault", "Lantern staging"], ["browser", "A browser", "Your basket"], ["shell", "A shell", "web-shop"]] as const).map(([kind, says, key]) => <button key={kind} type="button" onClick={after(() => openPage(kind, key, undefined, !!frontOf(get())))}>{says}</button>)}<button type="button" onClick={after(() => { openPage("file", "src/basket/keep.ts"); set((s) => ({ it: { ...s.it, text: s.it.saved.replace("VERSION = 3", "VERSION = 4") }, unsaved: [...new Set([...s.unsaved, KEEP])] })); })}>A file, not saved</button><button type="button" onClick={after(() => { openPage("file", "src/basket/keep.ts"); set((s) => ({ it: { ...s.it, changed: true, text: s.it.saved.replace("VERSION = 3", "VERSION = 4") }, result: null, unsaved: [...new Set([...s.unsaved, KEEP])] })); })}>A file that changed on disk</button><button type="button" onClick={after(() => { openPage("shell", "web-shop"); putIt({ byHand: true }); })}>An agent started by hand in a shell</button></div>
      <h2>The way in</h2>
      <div>{([["launch", "Launch"], ["welcome", "Welcome"], ["create", "New project"], ["clone", "Clone"], ["signin", "Sign in"], ["trust", "Open this project?"], ["empty", "No workspace yet"]] as const).map(([way, says]) => <button key={way} type="button" onClick={after(() => wayTo(way))}>{says}</button>)}<button type="button" onClick={after(() => set((s) => ({ way: null, local: !s.local })))}>Only on this Mac, or not</button></div>
      <h2>A list with a page</h2>
      <div><button type="button" onClick={after(() => openPage("saving", "all"))}>Saving, with a conflict</button><button type="button" onClick={after(() => openPage("skills", "all"))}>Skill studio</button></div>
      <h2>A dialog</h2>
      <div><button type="button" onClick={after(() => askFor({ is: "start" }))}>Start a chat</button><button type="button" onClick={after(() => { const id = frontOf(get()); if (id && !id.startsWith("page:")) askFor({ is: "end", id }); })}>End the chat in front</button><button type="button" onClick={after(() => askFor({ is: "workspace" }))}>New workspace</button><button type="button" onClick={after(() => add(make("secret", frontOf(get()) ?? null)))}>A chat asks for a secret</button><button type="button" onClick={after(findInPane)}>Find in the pane</button></div>
      <h2>A chat that cannot take your words</h2>
      <div>{(Object.keys(CASES) as How[]).map((how) => <button key={how} type="button" onClick={after(() => { const id = frontOf(get()); if (id && !id.startsWith("page:")) restAs(id, how); })}>{CASES[how].bench}</button>)}</div>
      <div>
        <button type="button" onClick={after(eightBack)}>Eight come back after a launch</button>
        <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id || id.startsWith("page:")) return; set((s) => ({ toMove: id, chats: { ...s.chats, [id]: { ...s.chats[id], state: "working", doing: "Working, moves to build-box at its next pause" } } })); })}>Moves at its next pause</button>
        <button type="button" onClick={after(() => set({ broke: "split" }))}>The split broke</button><button type="button" onClick={after(() => set({ broke: "window" }))}>The window broke</button>
        <button type="button" onClick={after(() => set((s) => { const ids = s.order.filter((id) => s.chats[id].project === s.project && s.chats[id].ws === wsOf(s) && s.chats[id].from === undefined); return { second: Object.keys(s.second).length ? {} : { [ids[0]]: { says: "2 browsers, one is yours" }, [ids[1]]: { says: "Restarts once its turn ends" }, [ids[2]]: { says: "At its limit of 3 tasks", act: "Limits" }, [ids[3]]: { says: "Did not restart: its folder is gone", grave: true } } }; }))}>Second lines in Chats, or not</button>
      </div>
      <h2>Memory, Repos and an open page</h2>
      <div>{([["reading", "Are read"], ["slow", "Are read for 10 s"], ["empty", "Are empty"], ["failed", "Failed"], ["offline", "No network"]] as const).map(([how, says]) => <button key={how} type="button" onClick={after(() => set({ bad: { how: how === "slow" ? "reading" : how, at: Date.now() - (how === "slow" ? 9000 : 0) } }))}>{says}</button>)}<button type="button" onClick={after(() => set({ bad: null }))}>As usual</button></div>
      <h2>Too much</h2>
      <div><button type="button" onClick={after(() => heavy())}>500 chats, 120 asks, 30 tabs</button><button type="button" onClick={after(() => churn(20))}>40 chats change each second, for 20 s</button></div>
      <h2>Something happens</h2>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id || id.startsWith("page:")) return; const all: [string, string][] = [["Is a basket kept after a sign-out?", "The ticket says nothing about it."], ["Does a price of a kept basket stay?", "The shop may have a new one by then."], ["May a guest have two baskets?", "Two tabs would make two."]]; all.forEach(([q, words], at) => add({ ...make("question", id), q, short: q, words: `Question ${at + 1} of 3. ${words}`, choices: ["Yes", "No"] })); })}>A task asks three questions</button>
      <button type="button" onClick={come("question")}>An ask arrives, in the pane in front</button>
      <button type="button" onClick={after(() => add(make("reach", hidden())))}>An ask arrives elsewhere, with 60 seconds</button>
      <button type="button" onClick={come("ci6")}>A push of six CI files</button>
      <button type="button" onClick={come("slow")}>A slow push, 20 seconds</button>
      <button type="button" onClick={after(() => { const ids = [frontOf(get())!, hidden()]; for (let at = 0; at < 10; at++) add(make(["question", "reach", "permission", "login", "question"][at % 5], ids[at % 2])); })}>Ten asks at once</button>
      <button type="button" onClick={fails}>A chat fails</button>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id) return; const past = [1, 2, 3].map((at) => ({ ask: make("permission", id), says: "Allowed once", how: "answered" as const, at: Date.now() - at * 600_000, result: { says: "It finished 9 s later", wrong: false } })); putAsks((was) => ({ ended: [...was.ended, ...past] })); add(make("permission", id)); })}>The same command, a fourth time</button>
      <button type="button" onClick={after(() => {
        const id = hidden();
        for (const [command, short] of [["npm run test", "Run npm run test"], ["npm run deploy", "Run npm run deploy"], ["echo `rm -rf ~/work`", "Run echo `rm -rf ~/work`"], ["npm test\nrm -rf ~/work", "Run npm test ⏎ rm -rf ~/work"]]) add({ ...make("permission", id), command, short });
        for (const host of ["api.example.com", "api.examp1e.com"]) add({ ...make("reach", id), q: `Reach \`${host}\`?`, short: `Reach ${host}` });
      })}>Asks that look alike</button>
      <button type="button" onClick={after(() => { comeBack(); showEnd("right", "updates"); })}>Back after 40 minutes</button>
      <h2>How much there is</h2>
      <div>
        <button type="button" onClick={after(() => onScene({ ...SCENES.busy.size, roots: 12, projects: 15 }))}>Many chats</button>
        <button type="button" onClick={after(() => onScene(SCENES.busy.size))}>As at first</button>
        <button type="button" onClick={after(() => onScene(SCENES.calm.size))}>A few</button>
        <button type="button" onClick={after(() => onScene(SCENES.empty.size))}>None</button>
      </div>
      <h2>The window</h2>
      <div>
        <button type="button" onClick={() => { done(); onSmall([1024, 640]); }}>Small, 1024 × 640</button>
        <button type="button" onClick={() => { done(); onSmall([760, 560]); }}>Very small, 760 × 560</button>
      </div>
      <div>{LOOKS.map(([one, says]) => <button key={one} type="button" aria-pressed={look === one} onClick={() => onLook(one)}>{says}</button>)}</div>
      <h2>A save in Settings is done</h2>
      <div>{SPEEDS.map(([one, says]) => <button key={one} type="button" aria-pressed={speed === one} onClick={() => putSettings({ speed: one })}>{says}</button>)}</div>
    </div>
  );
}
