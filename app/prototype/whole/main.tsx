// PROTOTYPE (#10905), throwaway: never merged. The whole window, calm, in versions A, B and C.
// `window.html?v=a`; `versions.ts` says what each one chooses, README.md what to look at.
import "../../src/styles.css";
import "../calm/calm.css";
import "./whole.css";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { drawIn, facesLoaded, fetchFacesWith } from "../../src/theme/theme";
import { lookOf, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { SCENES } from "../scenes";
import { begin, get, set } from "./store";
import { SwitchBar } from "./SwitchBar";
import { Shell } from "./Shell";
import { Look } from "./ui";
import { choicesOf, versionOf, type Choices, type V } from "./versions";

fetchFacesWith(async (asset) => {
  const { default: faces } = await import("virtual:purlis-faces");
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
const scene = SCENES[asked.get("scene") ?? "busy"] ?? SCENES.busy;
begin(scene.size);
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
  // The column is a choice of the version, and the window's own state after that.
  useEffect(() => {
    const two = choices.column === "two";
    set((s) => ({
      left: { top: s.left.top ?? "chats", low: two ? (s.left.low ?? "repos") : null },
      right: { top: s.right.top ?? "asks", low: two ? (s.right.low ?? "memory") : null },
      wide: { left: 0, right: 0 },
    }));
  }, [choices.column, v]);
  const to = (key: string, value: string | null) => {
    const at = new URL(location.href);
    if (value === null) at.searchParams.delete(key);
    else at.searchParams.set(key, value);
    history.replaceState(null, "", at);
  };
  return (
    <Look.Provider value={{ theme: themeOf(look), choices }}>
      <Shell />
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
Object.assign(window, { whole: { get, set } });
