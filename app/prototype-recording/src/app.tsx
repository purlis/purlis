// PROTOTYPE for #10723. The real window on a stand-in core, recording itself to a local file.
import "../../.storybook/handed";
import "../../src/styles.css";
import { drawFaces } from "./faces";
import { createRoot } from "react-dom/client";
import App from "../../src/App";
import { MenuShortcuts } from "../../src/ui/menu/Menu";
import { menuRowKey } from "../../src/keys/registry";
import { drawIn, DEFAULT_THEME } from "../../src/theme/theme";
import { drawWith } from "../../src/renderer";
import { asked, core, say, write } from "./core";
import { save, start, type Arm } from "./recorders";
import { find, log, press, wait } from "./drive";
import { journeys } from "./journeys";
import { cost } from "./cost";

const ask = new URLSearchParams(location.search);
const arm = (ask.get("arm") ?? "ours") as Arm;
const journey = ask.get("journey") ?? "none";
const webgl = ask.get("renderer") === "webgl";

drawFaces();
if (webgl) drawWith("webgl");
core({
  scene: journey === "setup" || ask.get("scene") === "setup" ? "setup" : "project",
  chats: Number(ask.get("chats") ?? 6),
});
drawIn(DEFAULT_THEME);
createRoot(document.getElementById("root") as HTMLElement).render(
  <MenuShortcuts.Provider value={menuRowKey}>
    <App />
  </MenuShortcuts.Provider>,
);
Object.assign(window, { proto: { start, save, write, asked, say, log, wait, press, find } });

const names = (among: string) =>
  [...document.querySelectorAll(among)].map(
    (one) =>
      `${one.getAttribute("aria-label") ?? one.textContent}${one.closest("[data-fixed]") ? " #" : ""}`,
  );

async function go() {
  await wait(2500);
  if (journey === "none") return;
  if (journey === "cost") return cost(arm, ask.get("busy") === "1");
  const recording = await start(arm);
  await wait(500);
  try {
    await journeys[journey]();
  } catch (err) {
    log.push(`FAILED ${String(err)}`);
  }
  await wait(700);
  recording.stop();
  const name = `${journey}-${arm}${webgl ? "-webgl" : ""}`;
  if (recording.raw.length > 0) await save(`${name}-raw`, recording.raw);
  if (recording.hidden.length > 0) await save(`${name}-hidden`, recording.hidden);
  await save(`${name}-log`, {
    log,
    asked: [...new Set(asked)],
    canvases: document.querySelectorAll(".xterm canvas").length,
    buttons: names("button"),
    headings: names("h1,h2,h3"),
  });
  document.documentElement.setAttribute("data-done", "");
}
void go();
