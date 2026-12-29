// PROTOTYPE (#10888), throwaway: never merged. The real window (`src/main.tsx`), on an invented
// core. `?scene=<name>&theme=dark|light&settings=<address>`; `scenes.ts` lists the scenes.
import "../.storybook/handed";
import "./calm/calm.css";
import "./calm/window.css";
import { bar, LOOK_SWITCH } from "./calm/bar";
import { watchLines } from "./calm/lines";
import { isLight, lookOf, setCalm, themeOf } from "./calm/themes";
import { invent } from "./core";
import { chatsOf, rootOf, WORKSPACES } from "./world";
import { SCENES } from "./scenes";

const asked = new URLSearchParams(location.search);
const scene = SCENES[asked.get("scene") ?? "busy"] ?? SCENES.busy;
const look = lookOf(asked.get("theme"));
const light = isLight(look);
const settings = asked.get("settings") ?? scene.settings ?? null;

// The layout file the core would hand the window as it is created.
const sides = {
  navigation: "left",
  aside: "right",
  "panel-left": "left",
  "panel-right": "right",
} as const;
const regions = Object.entries(sides).map(([id, side]) => ({
  id,
  side,
  order: 0,
  collapsed: false,
  view: scene.views?.[id as keyof typeof sides],
}));
Object.assign((globalThis as Record<string, unknown>).__CHARTER_AT_CREATION__ as object, {
  layout: {
    path: "layout.json",
    found: true,
    trouble: null,
    document: {
      version: 2,
      regions,
      projects: {},
    },
  },
  first: {
    follows_system: false,
    contrast: "standard",
    frames: [
      {
        theme: themeOf(look),
        floors: null,
        mine: [],
        light,
        more: false,
        parts_later: null,
        stands_in: false,
      },
    ],
  },
});
sessionStorage.clear();
// As a reload of this window keeps them (`src/chatFolds.ts`): by session, false is unfolded.
if (scene.unfolded)
  sessionStorage.setItem(
    `purlis.chats.folds:${rootOf(0)}`,
    JSON.stringify(Object.fromEntries(chatsOf(0, scene.size).map((one) => [one.chat.session, false]))),
  );
invent(scene, look);
// The whole window in versions A, B, C and D (#10905): a page of its own on the same invented world.
// A bare address shows the second round first; a script, or any other question, today's window.
if (asked.get("v") || location.search === "") await import("./whole/main");
else await today();
async function today() {
setCalm(asked.get("look") === "calm", look);
watchLines();
bar([
  { key: "v", says: "Version", options: [["", "Today"], ["d", "Round two"], ["a", "A Sheets"], ["b", "B Two floors"], ["c", "C Stage"]] },
  { key: "look", says: "Look", options: [["today", "today"], ["calm", "calm"]], live: (one) => setCalm(one === "calm", look) },
  LOOK_SWITCH,
  { key: "scene", says: "Scene", options: Object.keys(SCENES).map((name) => [name, name] as const) },
]);
await import("../src/main");
if (settings !== null) {
  const { showSettingsLink } = await import("../src/settings/show");
  // The window hears it once its project is in front.
  setTimeout(
    () => showSettingsLink(
        (settings.startsWith("workspace.") ? { group: settings, workspace: WORKSPACES[0] } : { group: settings }) as Parameters<typeof showSettingsLink>[0],
        rootOf(0),
      ),
    1500,
  );
}
}
