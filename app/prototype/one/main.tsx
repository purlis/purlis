// PROTOTYPE (#10909), throwaway: never merged. The one page: the window's mix (#10905), the asks, notices
// and busy buttons (#10907) and Settings C (#10906), as one window. README.md says what was double.
// `one.html?theme=light&scene=busy&settings=project.sandbox&bar=off`.
import "../../.storybook/handed";
import "../../src/styles.css";
import "../calm/calm.css";
import "../whole/whole.css";
import "../whole/two.css";
import "../whole/pick.css";
import "../whole/tips.css";
import "../whole/joints.css";
import "../whole/tabs.css";
import "../calm/working.css";
import "../calm/letters.css";
import "../notices/notices.css";
import "../notices/ask.css";
import "../settings/settings.css";
import "../settings/places.css";
import "../settings/two/two.css";
import "./one.css";
import "./values.css";
import { oneElsewhere } from "./elsewhere";
import { fiveFinished, seenOf, truthOf } from "../whole/finished";
import { askFor } from "../whole/dialogs";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import faces from "virtual:purlis-faces";
import { Settings as Gear } from "lucide-react";
import { drawIn, drawPerson, facesLoaded, fetchFacesWith, NO_PERSON } from "../../src/theme/theme";
import { Button } from "../../src/ui/button/Button";
import { lookOf, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { SCENES } from "../scenes";
import { get, openChat, panesOf, say, set, showEnd, stopChat, tabOf } from "../whole/store";
import { comeBack } from "./leaders";
import { bridgeTips } from "../whole/tips";
import { Shell } from "../whole/Shell";
import { Work } from "../whole/Work";
import { Icon, Look, Slot, useAll } from "../whole/ui";
import { choicesOf, type Choices } from "../whole/versions";
import { TheHand, openAsks, inWalk } from "../notices/Hand";
import { Announcer, Asks } from "../notices/Inbox";
import { Pane } from "../notices/Panes";
import { Changes } from "../notices/Card";
import { goBack, keyTo } from "../notices/place";
import { keepTipsClear } from "./tips";
import { add, fill, finish, listen, make, marked, no as answerNo, put, q, remind, takeBack, useQ, withdraw, yes as answerYes } from "../notices/queue";
import { furnish } from "../whole/Tabs";
import { Settled } from "./settled";
import { ByKeys } from "./bykeys";
import { savedSays, saveSays, standOf } from "./stands";
import { GoldLine } from "./gold";
import { Broke, restAs, resume } from "../whole/rests";
import { openPage } from "../whole/pages";
import { churn, heavy } from "./heavy";
import { Dialogs } from "../whole/dialogs";
import { harness, nameThem, OnlyHere, WayIn, wayTo, type Way } from "../whole/first";
import { switches } from "../notices/switches";
import { terms, type Program } from "../notices/Term";
import { Drawn as DrawnAs } from "../settings/parts";
import { Round } from "../settings/two/Round";
import { now, put as putSettings, useSettings } from "../settings/state";
import { factsOf, GRANTS, ownWs, ROWS } from "../settings/data";
import { choicesOf as settingsChoices } from "../settings/versions";
import { drawLook, joined, look as lookNow, openSettings, start, turnSettings } from "./joint";
import { Bar } from "./Bar";
import { bench, program } from "./bench";
import { forgetWorlds, redraw } from "./worlds";
import { isFolder } from "../whole/folder";
import { reduceMotionInPurlis } from "../../src/theme/motion";

fetchFacesWith(async (asset) => {
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
Object.assign(window, { purlisPrototype: { asked: [], unknown: new Set() } });
Object.assign(document.documentElement.dataset, { gold: "", quieter: "", fewEdges: "", question: "line", second: "true", ground: "lifted", round: "two", press: switches.press });
Object.assign(globalThis, { purlisTipClose: 16, purlisTipDelay: 800 });
switches.count = "nine";
if (asked.get("motion") === "reduced") switches.motion = "reduced";
bridgeTips();
start(SCENES[asked.get("scene") ?? "busy"]?.size);
oneElsewhere(); fiveFinished();
if (asked.get("bar") === "off") document.documentElement.style.setProperty("--bar", "0px");
joined();
furnish(asked);
if (asked.has("heavy")) heavy(Number(asked.get("heavy")) || 500);
if (asked.has("settings")) openSettings(asked.get("settings")!);

function lay(look: Drawn) {
  delete document.documentElement.dataset.contrast;
  document.documentElement.dataset.look = look;
  reduceMotionInPurlis(switches.motion === "reduced");
  drawIn(themeOf(look));
  setCalm(true, look);
  drawPerson({ ...NO_PERSON, density: "comfortable" });
}
drawLook(lookOf(asked.get("theme")));
lay(lookNow());
const forScripts = bench();

/** Not saved is an ask, so the hand counts it: these words are its way there. */
function Saved() {
  const s = useAll();
  const stuck = useQ().asks.find((one) => one.kind === "save" && one.project === s.project);
  // A folder without a repo is saved nowhere either: the same words as for a new project (the first hour, S4).
  // Once it went out the title bar says where, and a press shows it: never Publish again (the first hour, fourth time, 1).
  const stands = standOf(s);
  if (stands.at && s.first) return <Button variant="ghost" onPress={() => askFor({ is: "modal", row: 16 })}>{stands.title}</Button>;
  if (s.local || isFolder(s)) return <OnlyHere />;
  if (stuck) {
    const go = () => { put((was) => ({ turned: { ...was.turned, [stuck.id]: true } })); openAsks("project"); keyTo(() => document.querySelector<HTMLElement>('.n-asks [data-kind="save"] .w-answers button')); };
    return <Button variant="ghost" onPress={go}><span className="w-unsaved" data-quiet="">Project not saved</span></Button>;
  }
  if (s.toSave.length) {
    const n = s.toSave.length, files = `${n} ${n === 1 ? "file" : "files"}`;
    return <Button variant="ghost" tooltip={`${files} to save. They are ${saveSays(stands)}`} onPress={() => { set({ toSave: [] }); say(savedSays(stands, files), undefined, "foot"); }}><span className="w-unsaved" data-quiet="">Save and push</span></Button>;
  }
  return <Button variant="ghost" tooltip="Saved" onPress={() => askFor({ is: "modal", row: 16 })}>{stands.title}</Button>;
}
const GearButton = () => { const { open } = useSettings(); return <Icon aria-label="Settings" tooltip="⌘," aria-pressed={open} icon={<Gear aria-hidden="true" />} onPress={turnSettings} />; };

/** Each pane keeps the program it opened with. */
const opened = new Map<string, Program>();
const PROGRAMS: Program[] = ["talk", "talk", "talk", "shell"];
const paneIn = (id: string) => {
  if (!opened.has(id)) opened.set(id, program ? program : id.includes("new") ? "fresh" : q().asks.some((one) => one.chat === id && one.inTerminal) ? "prompt" : (["idle", "ended"].includes(get().chats[id]?.state) ? PROGRAMS[Number(id.split(":")[1]) % 4] : "talk"));
  return <Pane key={id} id={id} program={opened.get(id)!} />;
};
/** The work, and over it the changes of a push. The terminals stay where they are under them. */
function Main() {
  const all = useQ();
  const { open } = useSettings();
  const showing = all.shows && all.asks.find((one) => one.id === all.shows!.ask);
  const shown = showing != null;
  const read = useRef("");
  if (showing) read.current = showing.id;
  useEffect(() => {
    if (!shown) return undefined;
    return () => { setTimeout(() => {
      if (document.activeElement !== document.body) return;
      // Over while it was read: the word that says how it ended, so an Enter answers nothing else.
      const over = q().ended.find((one) => one.ask.id === read.current);
      const word = over && over.how !== "answered" ? document.querySelector<HTMLElement>(`[data-view="asks"] [data-ghost="${read.current}"]`) : null;
      if (word) return keyTo(() => word);
      const next = document.querySelector<HTMLElement>('[data-view="asks"] .n-asks [data-ask]');
      // The next ask itself, never one of its answers.
      if (next) keyTo(() => next); else goBack(true, true);
    }, 60); };
  }, [shown]);
  // The window under Settings takes no press and no key; its title bar and rail go on.
  useEffect(() => {
    const under = [...document.querySelectorAll<HTMLElement>(".w-body > :not(.w-joined)")];
    for (const one of under) one.inert = open;
  });
  return (
    <div className="n-stage">
      <div className="n-under" inert={shown}><Work /></div>
      {showing && <div className="n-over-work"><Changes key={showing.id} ask={showing} /></div>}
    </div>
  );
}
/** Whether a list goes on under its edge. */
setInterval(() => { for (const one of document.querySelectorAll<HTMLElement>('.w-window .w-scroll, .w-project-panel > [role="listbox"], .w-palette > [role="listbox"]')) one.toggleAttribute("data-more", one.scrollHeight - one.clientHeight - one.scrollTop > 4); for (const one of document.querySelectorAll<HTMLElement>(".pg-hunk:not(.fw-hunk)")) one.toggleAttribute("data-wide", one.scrollWidth - one.clientWidth - one.scrollLeft > 4); }, 250);
const SETTINGS = { v: "c" as const, choices: settingsChoices("c", new URLSearchParams()) };
const Over = () => { const { open } = useSettings(); return open ? <DrawnAs.Provider value={SETTINGS}><Round /></DrawnAs.Provider> : null; };

/** Resume in an ask starts the pane that stopped. */
const resumed = new Set<string>(), went = new Set<string>();
listen(() => { for (const one of q().ended) if (one.ask.kind === "stopped" && one.how === "answered" && one.ask.chat && one.says === one.ask.yes?.done && !went.has(one.ask.id)) { went.add(one.ask.id); resume(one.ask.chat); } });
/** And a pane whose ask says that it stopped rests, wherever the ask came from. */
listen(() => { setTimeout(() => { for (const one of q().asks) if (one.kind === "stopped" && one.chat && get().chats[one.chat] && !get().rest[one.chat] && !resumed.has(one.id)) { resumed.add(one.id); set((s) => ({ rest: { ...s.rest, [one.chat!]: "host-turn" } })); marked(one.chat); } }); });
function App() {
  useSettings();
  const { broke } = useAll();
  const look = lookNow();
  useLayoutEffect(() => lay(look), [look]);
  const theme = useMemo(() => themeOf(look), [look]);
  const [choices] = useState<Choices>(() => choicesOf("m"));
  const [run, setRun] = useState(0);
  redraw.it = () => { opened.clear(); setRun((n) => n + 1); };
  return (
    <Look.Provider value={{ theme, choices, two: true }}>
      <Slot.Provider value={{ hand: <TheHand />, gear: <GearButton />, saved: <Saved />, main: <Main />, over: <Over />, asks: (groups) => <Asks groups={groups} />, pane: paneIn, showAsks: inWalk }}>
        {broke === "window" ? <div className="w-window w-window-broke"><Broke what="window" /></div> : <Shell key={run} />}
        <Announcer /><Settled /><ByKeys /><GoldLine /><Dialogs /><WayIn begin={() => { opened.clear(); start(SCENES.empty.size); setRun(run + 1); }} />
      </Slot.Provider>
      {asked.get("bar") !== "off" && (
        <Bar
          look={look} onLook={drawLook}
          onScene={(size) => { forgetWorlds(); nameThem(); ownWs.is = null; factsOf.is = null; putSettings({ rows: ROWS, limits: ROWS, grants: GRANTS }); opened.clear(); start(size); oneElsewhere(); fiveFinished(); setRun(run + 1); }}
        />
      )}
    </Look.Provider>
  );
}
// `way=welcome|create|clone|signin|trust|empty`, and `local=1` for a project that is only here.
if (asked.has("way")) wayTo(asked.get("way") as Way);
if (asked.has("local")) set({ local: true });
await facesLoaded().catch(() => undefined);
createRoot(document.getElementById("root")!).render(<App />);
keepTipsClear();
/** For the page's own scripts. */
Object.assign(window, { whole: { get, set, truth: (id: string) => truthOf(get(), id), seen: (id: string) => seenOf(id), ask: askFor, open: openChat, page: openPage, stopChat, showEnd, comeBack, harness: (is: typeof harness.is) => { harness.is = is; }, stops: () => { const id = panesOf(tabOf(get())!.tree).at(-1)!; const ask = make("stopped", id); add(ask); restAs(id, "host-turn"); return [id, ask.id]; } }, notices: { get, set, q, put, add, make, fill, withdraw, yes: answerYes, no: answerNo, finish, takeBack, remind, terms, say, ...forScripts }, settings: { now, put: putSettings }, one: { start, openSettings, openPage, heavy, churn } });
