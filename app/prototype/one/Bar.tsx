// PROTOTYPE (#10909), throwaway: never merged. The page's one bar: what is decided with the
// way to each, things to try, and which build this is. No question is open.
import { hardToRead, openFinished, putFin } from "../whole/finished";
import { pickChat } from "../whole/store";
import { EVENTS, leftBy } from "./ways";
import { useEffect, useRef, useState } from "react";
import type { Look } from "../calm/themes";
import { SCENES } from "../scenes";
import type { Size } from "../world";
import { frontOf, get, panesOf, say, set, showEnd, tabOf, wsOf } from "../whole/store";
import { add, finish, make, put as putAsks } from "../notices/queue";
import { put as putSettings, useSettings, type Speed } from "../settings/state";
import { openPage } from "../whole/pages";
import { eightBack, restAs } from "../whole/rests";
import { CASES, type How } from "../whole/cases";
import { KEEP, putIt } from "../whole/things";
import { churn, heavy } from "./heavy";
import { askFor, comeByItself } from "../whole/dialogs";
import { harness, wayTo } from "../whole/first";
import { findInPane } from "../notices/Term";
import { comeBack } from "./leaders";
import { DECIDED } from "./decided";
import { holdCommand, notifyAway } from "./shown";
import { answer } from "../notices/told";
import { MORE_ELSEWHERE, SCENES_ELSEWHERE } from "./elsewhere";
import { Every, showEvery } from "./every";

/** Its own folder, with the sandbox on: the edit is written, the terminal says so, and nothing asks. */
const ownEdits = () => {
  const id = frontOf(get());
  if (!id || id.startsWith("page:")) return;
  ["src/basket/keep.ts", "src/basket/keep.test.ts"].forEach((file, at) => setTimeout(() => answer(id, `● Edited ${file}\r\n  In its own folder, sandbox on: no question`), 500 + at * 1200));
};
declare const __ONE_BUILD__: { n: number; at: string };

type Props = {
  look: Look; onLook: (to: Look) => void; onScene: (size: Size) => void;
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
      <span className="one-gap" />
      <button type="button" aria-expanded={open === "decided"} onClick={() => turn("decided")}>What is decided</button>
      <button type="button" aria-expanded={open === "try"} onClick={() => turn("try")}>Try</button>
      <span className="one-build">Build {__ONE_BUILD__.n}, {__ONE_BUILD__.at}</span>
      {open === "decided" && (
        <div className="one-panel one-decided" role="region" aria-label="What is decided" tabIndex={0}>
          <p>Every line of the list of decisions, in its order. Where the page differs from a line, the line is right, and the line says that it is not built.</p>
          {DECIDED.map((group) => (
            <section key={group.title}>
              <h2>{group.title}</h2>
              <ul>{group.lines.map((one) => <li key={one.says} data-not={one.not ? "" : undefined}><span>{one.says}{one.not && <b> {one.not}</b>}</span>{one.show && <button type="button" aria-label={`Show me: ${one.says}`} onClick={() => { setOpen(null); one.show!(); }}>Show me</button>}</li>)}</ul>
            </section>
          ))}
        </div>
      )}
      <Every />
      {open === "try" && <Try {...props} done={() => setOpen(null)} onSmall={setSmall} />}
      {small && (
        <div className="one-small" role="dialog" aria-label="A small window">
          <div><button type="button" autoFocus onClick={() => setSmall(null)}>Close the small window</button></div>
          <iframe title="The same page in a small window" width={small[0]} height={small[1]} src={`${location.href.split("?")[0]}?framed=1&bar=off&theme=${props.look}`} />
        </div>
      )}
    </aside>
  );
}
const LOOKS: [Look, string][] = [["dark", "Dark"], ["light", "Light"], ["dark-high-contrast", "Dark, high contrast"], ["light-high-contrast", "Light, high contrast"], ["custom", "A theme of one's own"]];
const SPEEDS: [Speed, string][] = [["now", "at once"], ["slow", "in 1.5 s"], ["long", "in 14 s"], ["refused", "the next one is refused"]];
/** A chat that is not in view, so what it asks is seen in Asks and in the hand alone. */
const hidden = () => Object.values(get().chats).find((one) => one.project === get().project && one.ws !== wsOf(get()))?.id ?? frontOf(get())!;
function Try({ look, onLook, onScene, done, onSmall }: Props & { done: () => void; onSmall: (to: [number, number]) => void }) {
  const { speed } = useSettings();
  // The menu goes first, so what comes is seen.
  // Whatever was shown before goes too: a page of the way in does not stay over what comes.
  const after = (act: () => void) => () => { done(); set({ way: null, dialog: null, palette: false }); setTimeout(act, 250); };
  const come = (card: string, to?: string) => after(() => { const id = to ?? frontOf(get()); if (id) add(make(card, id)); });
  const fails = after(() => {
    const tab = tabOf(get());
    if (!tab) return;
    const id = panesOf(tab.tree).at(-1)!;
    add(make("stopped", id));
    restAs(id, "host-turn");
  });
  return (
    <div className="one-panel one-try" role="group" aria-label="Try">
      <h2>A chat that works in another workspace</h2>
      <div>{SCENES_ELSEWHERE.map(([says, go]) => <button key={says} type="button" onClick={after(go)}>{says}</button>)}</div>
      <div>{MORE_ELSEWHERE.map(([says, go]) => <button key={says} type="button" onClick={after(go)}>{says}</button>)}</div>
      <h2>Decided, and only to be tried here</h2>
      <div><button type="button" onClick={after(() => { say(holdCommand() ? "Hold ⌘ to see the keys" : "⌘ shows no keys now"); })}>Hold Command shows the keys, on and off</button>
        <button type="button" onClick={after(notifyAway)}>The one notification of an absence, numbers only</button>
        <button type="button" onClick={after(ownEdits)}>A chat edits its own folder and does not ask</button></div>
      <h2>The finish</h2>
      <div>{([["data-sheet", "Settings on the sheet"], ["data-gold", "Gold in light"], ["data-answers", "The line that answers"], ["data-turns", "Stop asks: now, or after their turn"], ["data-oldhouse", "The house with the project's name"]] as const).map(([name, says]) => <button key={name} type="button" onClick={after(() => document.documentElement.toggleAttribute(name))}>{says}, on and off</button>)}</div>
      <h2>What would be lost</h2>
      <div>{([["sample", "As it is"], ["everything", "Everything a folder can hold"], ["unread", "Part of it can't be read"], ["nothing", "Nothing"]] as const).map(([holds, says]) => <button key={holds} type="button" onClick={after(() => set({ holds }))}>{says}</button>)}
        <button type="button" onClick={after(() => set({ toSave: ["purlis.toml", "personas/builder/persona.md"] }))}>Two files of the project are not saved</button>
        <button type="button" onClick={after(() => { const id = frontOf(get()); if (id) set((s) => ({ themes: { ...s.themes, [id]: "Warm paper" } })); })}>The chat in front drafted a theme</button></div>
      <h2>Finished work</h2>
      <div>
        <button type="button" onClick={after(() => { openFinished("0:9101"); pickChat("0:9101"); })}>The first of the five</button>
        <button type="button" onClick={after(hardToRead)}>Hard to read: a secret, a huge file, a picture, a table and more</button>
        <button type="button" onClick={after(() => { openFinished("0:9101"); pickChat("0:9101"); add(make("slow", "0:9101")); })}>It asks to push</button>
        <button type="button" onClick={after(() => { openFinished("0:9102"); putFin("0:9102", { gone: "pushed", seen: "14:22" }); pickChat("0:9102"); })}>Its runner is gone, it had pushed</button>
        <button type="button" onClick={after(() => { openFinished("0:9101"); putFin("0:9101", { proof: { is: "unknown", why: "inside" }, output: ["> npm test 2>&1 | tail -3", "12 passed, 0 failed", "Done in 4.1 s"] }); pickChat("0:9101"); })}>Its tests ran inside another command</button>
        <button type="button" onClick={after(() => { openFinished("0:9101"); set((s) => ({ chats: { ...s.chats, "0:9101": { ...s.chats["0:9101"], harness: "Codex" } } })); pickChat("0:9101"); })}>Its tests ran under Codex</button>
        <button type="button" onClick={after(() => { openFinished("0:9102"); putFin("0:9102", { gone: "only" }); pickChat("0:9102"); })}>Its runner is gone, it had not</button>
      </div>
      <h2>A pane that is no chat</h2>
      <div>{([["file", "A file", "src/basket/keep.ts"], ["diff", "Changes", "basket-survives-a-reload"], ["note", "A memory", "Baskets are kept for 30 days"], ["persona", "A persona", "steward"], ["table", "Dispatches", "all"], ["vault", "A vault", "staging-databases"], ["browser", "A browser", "Your basket"], ["shell", "A shell", "web-shop"]] as const).map(([kind, says, key]) => <button key={kind} type="button" onClick={after(() => openPage(kind, key, undefined, !!frontOf(get())))}>{says}</button>)}<button type="button" onClick={after(() => { openPage("file", "src/basket/keep.ts"); set((s) => ({ it: { ...s.it, text: s.it.saved.replace("VERSION = 3", "VERSION = 4") }, unsaved: [...new Set([...s.unsaved, KEEP])] })); })}>A file, not saved</button><button type="button" onClick={after(() => { openPage("file", "src/basket/keep.ts"); set((s) => ({ it: { ...s.it, changed: true, text: s.it.saved.replace("VERSION = 3", "VERSION = 4") }, result: null, unsaved: [...new Set([...s.unsaved, KEEP])] })); })}>A file that changed on disk</button><button type="button" onClick={after(() => { openPage("shell", "web-shop"); putIt({ byHand: true }); })}>An agent started by hand in a shell</button></div>
      <h2>The way in</h2>
      <div>{([["launch", "Launch"], ["reopen", "Reopen your sessions?"], ["welcome", "Welcome"], ["create", "New project"], ["clone", "Clone"], ["signin", "Sign in"], ["pick", "Open a folder"], ["trust", "Open this project?"]] as const).map(([way, says]) => <button key={way} type="button" onClick={after(() => { harness.is = "ready"; wayTo(way); })}>{says}</button>)}<button type="button" onClick={after(() => { harness.is = "missing"; wayTo("pick"); })}>Claude Code is not installed</button><button type="button" onClick={after(() => { harness.is = "out"; wayTo("pick"); })}>Claude Code is signed out</button><button type="button" onClick={after(() => set((s) => ({ way: null, local: !s.local })))}>Only on this Mac, or not</button></div>
      <h2>The first ten minutes, in their order, never two at once</h2>
      <div>{([
        ["1. Reopen, before anything runs", () => wayTo("reopen")],
        ["2. Trust, when a project comes to the front", () => { harness.is = "ready"; wayTo("trust"); }],
        ["3. Its command, inside Start a chat", () => askFor({ is: "start", harness: "Codex" })],
        ["4. Its policy, in the hand, once a chat has answered", () => comeByItself({ is: "modal", row: 14, name: "lantern" })],
        ["Three projects changed their policy", () => { for (const name of ["lantern", "tidepool", "marmalade"]) comeByItself({ is: "modal", row: 14, name }); }],
        ["5. Reports, a quiet card in Notices", () => { comeByItself({ is: "modal", row: 18 }); showEnd("right", "notices"); }],
        ["Two come at once, and you quit", () => { comeByItself({ is: "modal", row: 14, name: "lantern" }); comeByItself({ is: "modal", row: 18 }); setTimeout(() => askFor({ is: "modal", row: 2 }), 3500); }],
      ] as [string, () => void][]).map(([says, go]) => <button key={says} type="button" onClick={after(go)}>{says}</button>)}</div>
      <h2>Something came by itself</h2>
      <div>{EVENTS.map((one) => <button key={one.row} type="button" onClick={after(() => { if (!one.subject) return comeByItself({ is: "modal", row: one.row }); leftBy.put([one.row, ...leftBy.get().filter((row) => row !== one.row)]); showEnd("right", "notices"); })}>{one.says}</button>)}</div>
      <h2>A list with a page</h2>
      <div><button type="button" onClick={after(() => openPage("saving", "all"))}>Saving, with a conflict</button><button type="button" onClick={after(() => openPage("skills", "all"))}>Skill studio</button></div>
      <h2>A dialog</h2>
      <div><button type="button" onClick={after(() => showEvery(1))}>Every modal</button><button type="button" onClick={after(() => askFor({ is: "start" }))}>Start a chat</button><button type="button" onClick={after(() => { const id = frontOf(get()); if (id && !id.startsWith("page:")) askFor({ is: "end", id }); })}>End the chat in front</button><button type="button" onClick={after(() => askFor({ is: "workspace" }))}>New workspace</button><button type="button" onClick={after(() => askFor({ is: "repo" }))}>Add a repo</button><button type="button" onClick={after(() => add(make("secret", frontOf(get()) ?? null)))}>A chat asks for a secret</button><button type="button" onClick={after(findInPane)}>Find in the pane</button></div>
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
      <h2>Projects</h2>
      <div><button type="button" onClick={after(() => onScene({ ...SCENES.busy.size, projects: 15 }))}>Fifteen projects</button><button type="button" onClick={after(() => { const s = get(), at = (s.project + 1) % s.size.projects, one = Object.values(s.chats).find((chat) => chat.project === at); if (one) add(make("question", one.id, at)); })}>A chat of another project asks</button></div>
      <h2>Too much</h2>
      <div><button type="button" onClick={after(() => heavy())}>500 chats, 120 asks, 30 tabs</button><button type="button" onClick={after(() => churn(20))}>40 chats change each second, for 20 s</button></div>
      <h2>Something happens</h2>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id || id.startsWith("page:")) return; const all: [string, string][] = [["Is a basket kept after a sign-out?", "The ticket says nothing about it."], ["Does a price of a kept basket stay?", "The shop may have a new one by then."], ["May a guest have two baskets?", "Two tabs would make two."]]; all.forEach(([q, words], at) => add({ ...make("question", id), q, short: q, words: `Question ${at + 1} of 3. ${words}`, choices: ["Yes", "No"] })); })}>A task asks three questions</button>
      <button type="button" onClick={come("question")}>An ask arrives, in the pane in front</button>
      <button type="button" onClick={after(() => get().chats["0:8001"] && add(make("question", "0:8001")))}>An ask arrives at the project root</button>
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
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id) return; const ask = make("permission", id); add(ask); setTimeout(() => finish(ask.id, "Allowed once on your phone", "gone"), 6000); })}>An ask, answered on your phone after 6 s</button>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (id) add({ ...make("permission", id), short: "Run a script of 40 lines", command: Array.from({ length: 40 }, (_, at) => (at === 31 ? "npm publish --access public" : `cp src/part-${at + 1}.ts build/part-${at + 1}.ts`)).join("\n") }); })}>A command of 40 lines</button>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (id) add({ ...make("question", id), short: "Which way to keep a basket?", q: `${"The basket can be kept on the device, in the account, or in both, and each way loses something else when a person signs out, comes back after a week, or opens the shop in a second window. ".repeat(6).trim()} Which way do you want?` }); })}>A question of 200 words</button>
      <button type="button" onClick={after(() => { const id = frontOf(get()); if (!id) return; const ask = make("permission", id); add(ask); setTimeout(() => putAsks((was) => ({ asks: was.asks.map((one) => (one.id === ask.id ? { ...one, command: "npm test -- --coverage --update-snapshots", short: "Run npm test -- --coverage --update-snapshots" } : one)) })), 6000); })}>An ask that changes after 6 s</button>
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
