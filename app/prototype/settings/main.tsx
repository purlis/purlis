// PROTOTYPE (#10906), throwaway: never merged. Settings, in the whole window (#10905).
// `settings.html?v=c|today|a|b&page=project.general&theme=dark&speed=now|slow|long|refused&bar=off`,
// and any choice of `versions.ts`. README.md says what to look at.
import "../../.storybook/handed";
import "../../src/styles.css";
import "../calm/calm.css";
import "../whole/whole.css";
import "../whole/two.css";
import "./settings.css";
import "./places.css";
import "./two/two.css";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import faces from "virtual:purlis-faces";
import { drawIn, facesLoaded, fetchFacesWith } from "../../src/theme/theme";
import { Button } from "../../src/ui/button/Button";
import { LOOK_SWITCH } from "../calm/bar";
import { lookOf, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { Shape } from "../calm/Shape";
import { SCENES } from "../scenes";
import { begin, get, second, set } from "../whole/store";
import { bridgeTips } from "../whole/tips";
import { Shell } from "../whole/Shell";
import { Look } from "../whole/ui";
import { choicesOf as windowChoices } from "../whole/versions";
import { PAGES } from "./data";
import { ExpectedLines, EXPECTS_SAYS } from "./blocks";
import { CHOICES, choicesOf, OFFERS, versionOf, type Choices, type V } from "./versions";
import { Drawn as DrawnAs } from "./parts";
import { Settings } from "./Settings";
import { Round } from "./two/Round";
import { find, missing, todayFinds } from "./two/find";
import { allowDevops, DEVOPS_SAYS } from "./two/pages";
import { VIEWS } from "../whole/views";
import { allowExpected, goTo, now, onChange, put, restart, useSettings, type Speed } from "./state";

fetchFacesWith(async (asset) => {
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
begin((SCENES[asked.get("scene") ?? "busy"] ?? SCENES.busy).size);
// The window of the second round (#10905, version D): its asks, its tooltips, its lifted ground.
second(true);
bridgeTips();
Object.assign(document.documentElement.dataset, { second: "true", ground: "lifted" });
Object.assign(globalThis, { purlisTipClose: 16 });
Object.assign(window, { purlisPrototype: { asked: [], unknown: new Set() }, settings: { now, put, finds: (words: string) => find({ ...now(), words, setHere: false }).n, todayFinds, missing: (words: string) => missing(now(), words) }, whole: { get, set } });
// Again, now that every page has said what it sets on arrival.
restart();
put({ view: asked.get("for") ?? "project", pool: asked.get("pool") ?? "build-box", tab: asked.get("tab") ?? "overview", inPool: asked.has("pool"), setHere: asked.has("set") });
put({ page: asked.get("page") ?? "project.general", speed: (asked.get("speed") ?? "now") as Speed, words: asked.get("words") ?? "" });

function lay(look: Drawn) {
  delete document.documentElement.dataset.contrast;
  drawIn(themeOf(look));
  setCalm(true, look);
}
lay(lookOf(asked.get("theme")));

// ---- The same warning, in the hand -------------------------------------------------------------------
/** Its card in Asks: what is asked and the same answers, and the way to its row in Settings. */
function ExpectsCard() {
  return (
    <article className="w-ask" aria-label="This project expects two things of this machine">
      <div className="w-asker"><span className="w-from"><span className="w-icon"><Shape state="needs" alone /></span><span>Settings, Sandbox</span></span><span className="w-fact">4m</span></div>
      <h3>This project expects two things of this machine</h3>
      <p>{EXPECTS_SAYS}</p>
      <ExpectedLines />
      <div className="w-answers">
        <Button variant="grants" onPress={() => void allowExpected()}>Allow on this machine</Button>
        <Button onPress={() => put({ expects: "not-now" })}>Not now</Button>
        <Button variant="ghost" onPress={() => goTo("project.sandbox", "expects")}>Show in Settings</Button>
      </div>
    </article>
  );
}
const EXPECTS = { id: "expects", project: 0, chat: "", kind: "permission" as const, asks: "This project expects two things of this machine", from: "Settings, Sandbox", age: "4m", draw: () => <ExpectsCard /> };
/** Round two: a persona's changed hosts block its chats, so they are in the hand as well. */
const DEVOPS = {
  id: "devops-hosts", project: 0, chat: "", kind: "permission" as const, asks: "Allow devops's hosts again?", from: "Settings, Sandbox", age: "12m",
  draw: () => (
    <article className="w-ask" aria-label="Allow devops's hosts again?">
      <div className="w-asker"><span className="w-from"><span className="w-icon"><Shape state="needs" alone /></span><span>Settings, Sandbox</span></span><span className="w-fact">12m</span></div>
      <h3>Allow devops's hosts again?</h3>
      <p>{DEVOPS_SAYS}</p>
      <p className="sf-target"><code>status.example.com</code></p>
      <div className="w-answers">
        <Button variant="grants" onPress={() => void allowDevops()}>Allow again</Button>
        <Button onPress={() => put({ devops: "refused" })}>Not now</Button>
        <Button variant="ghost" onPress={() => goTo("project.sandbox", "devops")}>Show in Settings</Button>
      </div>
    </article>
  ),
};
let drawnNow: V = versionOf();
/** One warning, one place it is kept: its row and its ask come and go together. */
function keepAsk() {
  const devops = drawnNow === "c" && now().devops === "waits";
  if (devops !== get().asks.some((one) => one.id === "devops-hosts")) set((s) => {
    const asks = devops ? [...s.asks.filter((one) => one.id === "expects"), DEVOPS, ...s.asks.filter((one) => one.id !== "expects")] : s.asks.filter((one) => one.id !== "devops-hosts");
    return { asks, openAsk: devops ? s.openAsk : asks.some((one) => one.id === "expects") ? "expects" : null };
  });
  const waits = now().expects === "waits";
  const there = get().asks.some((one) => one.id === "expects");
  if (waits !== there) set((s) => ({ asks: waits ? [EXPECTS, ...s.asks] : s.asks.filter((one) => one.id !== "expects"), openAsk: waits ? "expects" : null }));
}
keepAsk();
onChange(keepAsk);

// Enter on an option picks it, and the focus is back on the Select's button before the browser is done
// with the key: it then presses that button, and the list opens again. So the key ends here.
let picking = false;
addEventListener("keydown", (event) => { picking = event.key === "Enter" && (event.target as Element).closest?.('[role="option"]') != null; }, true);
addEventListener("keypress", (event) => { if (picking && event.key === "Enter") event.preventDefault(); }, true);
addEventListener("keyup", () => { picking = false; }, true);

/** The window under Settings takes no press and no key; its title bar and rail go on. */
function useUnder(open: boolean) {
  useEffect(() => {
    const under = [...document.querySelectorAll<HTMLElement>(".w-body > :not(.w-joined)")];
    for (const one of under) one.inert = open;
    return () => under.forEach((one) => (one.inert = false));
  }, [open]);
  useEffect(() => {
    // The hand is the way out to Asks: Settings goes first, then Asks opens.
    let was: ReturnType<typeof get>["left"] | null = null;
    const begins = (event: Event) => { 
      // Covered, the rail lights nothing, so its state says whether the view was open.
      const icon = (event.target as Element).closest?.(".w-joined .w-view-icon");
      const id = VIEWS.find((one) => one.name === icon?.querySelector("button")?.getAttribute("aria-label"))?.id;
      was = icon && (icon.hasAttribute("data-on") || (id !== undefined && [get().left.top, get().left.low].includes(id))) ? get().left : null;
    };
    const press = (event: Event) => {
      const at = event.target as Element;
      if (!now().open || at.closest?.(".sf-settings")) return;
      if (at.closest?.(".w-hand, .w-title button:has(.w-unsaved), .w-status > button")) put({ open: false });
      // A view of the rail: it is there again, and one that was already open is not put away.
      if (at.closest?.(".w-joined .w-view-icon")) { put({ open: false }); const left = was; if (left) setTimeout(() => set({ left })); }
    };
    const key = (event: KeyboardEvent) => {
      const mod = event.metaKey || event.ctrlKey;
      if (mod && event.shiftKey && event.key.toLowerCase() === "i") put({ open: false });
      if (mod && event.key === ",") { event.preventDefault(); put({ open: !now().open }); }
    };
    addEventListener("click", press, true);
    addEventListener("pointerdown", begins, true);
    addEventListener("keydown", begins, true);
    addEventListener("keydown", key, true);
    return () => { removeEventListener("click", press, true); removeEventListener("pointerdown", begins, true); removeEventListener("keydown", begins, true); removeEventListener("keydown", key, true); };
  }, []);
}

const VERSIONS = [["c", "C Round two"], ["today", "Today"], ["a", "A Column"], ["b", "B Sheets and margin"]] as const;
const BAR = [...PAGES, { id: "you.machine.pools", label: "Pools" }];
const SPEEDS: [Speed, string][] = [["now", "at once"], ["slow", "1.5 s"], ["long", "14 s"], ["refused", "next one refused"]];
function App() {
  const s = useSettings();
  const [v, setV] = useState<V>(versionOf);
  const [look, setLook] = useState<Drawn>(() => lookOf(asked.get("theme")));
  const [choices, setChoices] = useState<Choices>(() => choicesOf(versionOf()));
  const [hidden, setHidden] = useState(false);
  useUnder(s.open && v !== "today");
  useEffect(() => {
    drawnNow = v;
    keepAsk();
    set({ covered: v === "c" && s.open });
    if (v === "c") document.documentElement.dataset.round = "two"; else delete document.documentElement.dataset.round;
  }, [v, s.open]);
  const to = (key: string, value: string | null) => {
    const at = new URL(location.href);
    if (value === null) at.searchParams.delete(key); else at.searchParams.set(key, value);
    // A page opened from its file may not write its address.
    try { history.replaceState(null, "", at); } catch { /* it goes on without */ }
  };
  const version = (next: V) => {
    for (const key of Object.keys(CHOICES)) to(key, null);
    to("v", next);
    setV(next);
    setChoices(choicesOf(next, new URLSearchParams()));
    if (!now().open) put({ open: true });
  };
  useEffect(() => {
    const down = (event: KeyboardEvent) => {
      if (!event.altKey || event.metaKey || event.ctrlKey) return;
      const at = ["Digit1", "Digit2", "Digit3", "Digit4"].indexOf(event.code);
      if (at >= 0) { event.preventDefault(); version(VERSIONS[at][0]); }
      if (event.code === "Digit0") { event.preventDefault(); setHidden((was) => !was); }
    };
    addEventListener("keydown", down);
    return () => removeEventListener("keydown", down);
  }, []);
  const pick = (says: string, value: string, options: readonly (readonly [string, string])[], change: (to: string) => void) => (
    <label key={says}>{says}<select value={value} onChange={(event) => change(event.target.value)}>{options.map(([one, name]) => <option key={one} value={one}>{name}</option>)}</select></label>
  );
  return (
    <Look.Provider value={{ theme: themeOf(look), choices: windowChoices("d", new URLSearchParams()), two: true }}>
      <DrawnAs.Provider value={{ v, choices }}>
        {v === "today"
          ? <iframe className="sf-today" title="Today's Settings" src={`./today.html?look=today&bar=off&settings=${s.page}&theme=${look}`} />
          : <><Shell />{s.open && (v === "c" ? <Round /> : <Settings key={v} />)}</>}
      </DrawnAs.Provider>
      {asked.get("bar") !== "off" && !hidden && (
        <aside className="proto-bar" aria-label="Prototype switches">
          <div>
            <b>PROTOTYPE</b>
            {VERSIONS.map(([one, says], at) => <button key={one} type="button" aria-pressed={v === one} onClick={() => version(one)} title={`⌥${at + 1}`}>{says}</button>)}
            {pick("Page", BAR.some((one) => one.id === s.page) ? s.page : "", [["", "another"], ...BAR.map((one) => [one.id, one.label] as const)], (page) => { if (page) { to("page", page); goTo(page); } })}
            {pick("Theme", look, LOOK_SWITCH.options, (next) => { to("theme", next); lay(next as Drawn); setLook(next as Drawn); })}
            {pick("A save takes", s.speed, SPEEDS, (speed) => put({ speed: speed as Speed }))}
          </div>
          <div>
            {v !== "today" && Object.entries(CHOICES).filter(([key]) => OFFERS[v].includes(key as keyof Choices)).map(([key, { says, options }]) => pick(says, choices[key as keyof Choices], options, (value) => { to(key, value); setChoices({ ...choices, [key]: value } as Choices); }))}
            {!s.open && v !== "today" && <button type="button" onClick={() => put({ open: true })}>Open Settings (⌘,)</button>}
            <button type="button" onClick={() => restart()}>Start again</button>
            <button type="button" onClick={() => setHidden(true)} title="⌥0 brings it back">Hide (⌥0)</button>
          </div>
        </aside>
      )}
    </Look.Provider>
  );
}
await facesLoaded().catch(() => undefined);
createRoot(document.getElementById("root")!).render(<App />);
