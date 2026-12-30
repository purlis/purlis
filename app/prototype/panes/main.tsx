// PROTOTYPE (#10909), throwaway: never merged. Panes that hold no chat, and panes on a bad day, in the one page's
// own frame. `panes.html?see=ended&theme=light&bar=off`; `Bar.tsx` has the names `see` knows.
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
import "../one/one.css";
import "./panes.css";
import { useEffect, useLayoutEffect, useMemo } from "react";
import { createRoot } from "react-dom/client";
import faces from "virtual:purlis-faces";
import { Settings as Gear } from "lucide-react";
import { drawIn, drawPerson, facesLoaded, fetchFacesWith, NO_PERSON } from "../../src/theme/theme";
import { lookOf, setCalm, themeOf, type Look as Drawn } from "../calm/themes";
import { get, set, say } from "../whole/store";
import { bridgeTips } from "../whole/tips";
import { Shell } from "../whole/Shell";
import { Icon, Look, Slot } from "../whole/ui";
import { choicesOf } from "../whole/versions";
import { TheHand, turnAsks } from "../notices/Hand";
import { Announcer, Asks } from "../notices/Inbox";
import { switches } from "../notices/switches";
import { useSettings } from "../settings/state";
import { drawLook, joined, look as lookNow, start } from "../one/joint";
import { Bar, SEE } from "./Bar";
import { Work } from "./Frame";
import { Broke } from "./Rest";
import { useSecondLines } from "./Rows";
import { my, put, useMine } from "./world";

fetchFacesWith(async (asset) => {
  const text = (faces as Record<string, string | undefined>)[asset];
  return text === undefined ? undefined : Uint8Array.from(atob(text), (one) => one.charCodeAt(0)).buffer;
});
const asked = new URLSearchParams(location.search);
Object.assign(window, { purlisPrototype: { asked: [], unknown: new Set() } });
Object.assign(document.documentElement.dataset, { second: "true", ground: "lifted", round: "two", press: switches.press });
Object.assign(globalThis, { purlisTipClose: 16, purlisTipDelay: 800 });
switches.count = "nine";
bridgeTips();
start();
joined();
const first = asked.get("see") ?? "mixed";
if (asked.get("persona") === "b") put({ persona: "b" });
(SEE[first] ?? SEE.mixed)();

function lay(look: Drawn) {
  delete document.documentElement.dataset.contrast;
  drawIn(themeOf(look));
  setCalm(true, look);
  drawPerson({ ...NO_PERSON, density: "comfortable" });
}
drawLook(lookOf(asked.get("theme")));
lay(lookNow());

/** F6 into the editor lands on the pane's own controls, not in what it holds (`regionCycle.ts`). */
addEventListener("keydown", (event) => {
  if (event.key !== "F6") return;
  setTimeout(() => {
    const at = document.activeElement?.closest(".w-pane[data-front]");
    if (at && !document.activeElement!.closest(".w-pane-head")) at.querySelector<HTMLElement>(".w-pane-head button:not([tabindex='-1'])")?.focus();
  });
});

const choices = choicesOf("m");
function App() {
  useSettings();
  useSecondLines();
  const { broke } = useMine();
  const look = lookNow();
  useLayoutEffect(() => lay(look), [look]);
  const theme = useMemo(() => themeOf(look), [look]);
  useEffect(() => { document.title = "PROTOTYPE purlis, panes"; }, []);
  return (
    <Look.Provider value={{ theme, choices, two: true }}>
      <Slot.Provider value={{ hand: <TheHand />, gear: <Icon aria-label="Settings" icon={<Gear aria-hidden="true" />} onPress={() => say("Settings is in the one page, not in this one")} />, saved: <span className="w-saved">Saved</span>, main: <Work />, asks: (groups) => <Asks groups={groups} />, showAsks: turnAsks }}>
        {broke === "window" ? <div className="w-window p-window"><Broke what="window" /></div> : <Shell />}
        <Announcer />
      </Slot.Provider>
      {asked.get("bar") !== "off" && <Bar look={look} onLook={drawLook} first={first} />}
    </Look.Provider>
  );
}
await facesLoaded().catch(() => undefined);
createRoot(document.getElementById("root")!).render(<App />);
/** For the page's own scripts. */
Object.assign(window, { panes: { get, set, my, put, see: SEE } });
