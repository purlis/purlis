// PROTOTYPE (#10905), throwaway: never merged. The whole window, calm, in versions A, B, C and D, the
// second round. `window.html?v=d`; `versions.ts` says what each one chooses, README.md what to look at.
import "../../src/styles.css";
import "../calm/calm.css";
import "./whole.css";
import "./two.css";
import "./pick.css";
import "./tips.css";
import "./joints.css";
import "./tabs.css";
import { furnish } from "./Tabs";
import "../calm/working.css";
import "../calm/letters.css";
import { useEffect, useLayoutEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { drawIn, drawPerson, facesLoaded, fetchFacesWith, NO_PERSON, tintVariables, WORKSPACE_COLOURS } from "../../src/theme/theme";
import { lookOf, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { SCENES } from "../scenes";
import { begin, ends, get, second, set } from "./store";
import { bridgeTips } from "./tips";
import { SwitchBar } from "./SwitchBar";
import { Shell } from "./Shell";
import { Sheet, Signs } from "./Sheet";
import { WorkingSheet } from "./WorkingSheet";
import { signs } from "./views";
import { Look } from "./ui";
import { choicesOf, versionOf, type Choices, type V } from "./versions";

fetchFacesWith(async (asset) => {
  const { default: faces } = await import("virtual:purlis-faces");
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
const scene = SCENES[asked.get("scene") ?? "busy"] ?? SCENES.busy;
/** `projects=15`: more or fewer projects in the rail. */
begin({ ...scene.size, projects: Number(asked.get("projects")) || scene.size.projects });
second(choicesOf(versionOf()).acts === "two");
furnish(asked);
bridgeTips();
/** What the shooting script waits on, as it does for today's window. */
Object.assign(window, { purlisPrototype: { asked: [], unknown: new Set() } });

function lay(look: Drawn) {
  delete document.documentElement.dataset.contrast;
  drawIn(themeOf(look));
  setCalm(true, look);
}
lay(lookOf(asked.get("theme")));

function App() {
  const [v, setV] = useState<V>(versionOf);
  const [look, setLook] = useState<Drawn>(() => lookOf(asked.get("theme")));
  const [choices, setChoices] = useState<Choices>(() => choicesOf(versionOf()));
  const two = choices.acts === "two";
  // Icons at both ends of the rail, or the lower part's in its title: only with two parts.
  ends.on = choices.column === "two" && choices.low !== "as";
  signs(choices.signs !== "was", choices.signs === "tried");
  // The column is a choice of the version, and the window's own state after that.
  useEffect(() => {
    const two = choices.column === "two";
    set((s) => ({
      left: { top: s.left.top ?? "chats", low: two ? (s.left.low ?? s.lows.left[0] ?? null) : null },
      right: { top: s.right.top ?? "asks", low: two ? (s.right.low ?? s.lows.right[0] ?? null) : null },
      wide: { left: 0, right: 0 }, shut: { left: false, right: false }, byHand: { left: null, right: null },
    }));
  }, [choices.column, v]);
  // What only the second round has: the refused save among the asks, and tooltips that go at once:
  // one frame, since at 0 the tooltip is gone before the pointer can come onto it.
  useLayoutEffect(() => {
    second(two);
    document.documentElement.dataset.second = String(two);
    (globalThis as { purlisTipClose?: number }).purlisTipClose = two ? 16 : undefined;
    (globalThis as { purlisTipDelay?: number }).purlisTipDelay = two ? 800 : undefined;
  }, [two]);
  useLayoutEffect(() => { document.documentElement.dataset.ground = two || choices.frame === "lifted" || choices.frame === "shared" ? "lifted" : "first"; }, [two, choices.frame]);
  useLayoutEffect(() => drawPerson({ ...NO_PERSON, density: choices.tight === "yes" ? "compact" : "comfortable" }), [choices.tight]);
  const to = (key: string, value: string | null) => {
    const at = new URL(location.href);
    if (value === null) at.searchParams.delete(key);
    else at.searchParams.set(key, value);
    history.replaceState(null, "", at);
  };
  return (
    <Look.Provider value={{ theme: themeOf(look), choices, two }}>
      {asked.get("sheet") === "working" ? <WorkingSheet /> : asked.get("sheet") === "signs" ? <Signs /> : asked.has("sheet") ? <Sheet /> : <Shell />}
      {asked.get("bar") !== "off" && (
        <SwitchBar
          v={v} look={look} choices={choices} scene={asked.get("scene") ?? "busy"}
          onVersion={(next) => {
            for (const key of Object.keys(choices)) to(key, null);
            to("v", next);
            setV(next);
            setChoices(choicesOf(next, new URLSearchParams()));
          }}
          onLook={(next) => { to("theme", next); lay(next); setLook(next); }}
          onChoice={(key, value) => { to(key, value); setChoices({ ...choices, [key]: value } as Choices); }}
        />
      )}
    </Look.Provider>
  );
}
await facesLoaded().catch(() => undefined);
createRoot(document.getElementById("root")!).render(<App />);
/** For the colour audit: what the window's accent becomes in each colour a workspace can have. */
const ACCENTS = ["accent.base", "accent.fill", "accent.fill-text", "focus.ring", "list.selected", "list.selected-edge"] as const;
const tints = () => Object.fromEntries([null, ...WORKSPACE_COLOURS].map((colour) => [colour ?? "none", { ...tintVariables(themeOf(lookOf(new URLSearchParams(location.search).get("theme"))), colour, ACCENTS) }]));
Object.assign(window, { whole: { get, set, tints } });
