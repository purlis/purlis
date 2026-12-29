// PROTOTYPE (#10888), throwaway: never merged. The real window (`src/main.tsx`), on an invented
// core. `?scene=<name>&theme=dark|light&settings=<address>`; `scenes.ts` lists the scenes.
import "../.storybook/handed";
import { themes } from "virtual:purlis-handed";
import { invent } from "./core";
import { chatsOf, rootOf, WORKSPACES } from "./world";
import { SCENES } from "./scenes";

const asked = new URLSearchParams(location.search);
const scene = SCENES[asked.get("scene") ?? "busy"] ?? SCENES.busy;
const light = asked.get("theme") === "light";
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
        theme: themes.purlis[light ? "light" : "dark"],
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
invent(scene, light);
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
