// PROTOTYPE (#10888), throwaway: never merged.
import type { Size } from "./world";

/** A named state of the window, by URL: `?scene=busy&theme=light`. */
export type Scene = {
  says: string;
  size: Size;
  /** The left and right views in front, by region (`regions.ts`). */
  views?: Partial<Record<"navigation" | "aside" | "panel-left" | "panel-right", string>>;
  /** The Settings page opened, by its address. */
  settings?: string;
  /** Chats move by themselves, a few a second. */
  live?: boolean;
  /** The chats' sub-chats all unfolded. */
  unfolded?: boolean;
};

const BUSY: Size = { projects: 7, workspaces: 8, roots: 5, deep: true, noise: true, panes: 3 };
const CALM: Size = { projects: 2, workspaces: 2, roots: 2, deep: false, noise: false, panes: 1 };

export const SCENES: Record<string, Scene> = {
  busy: { says: "Seven projects, 100+ chats three levels deep, asks, updates, notices, three panes", size: BUSY },
  unfolded: { says: "Busy, with every sub-chat unfolded", size: BUSY, unfolded: true },
  live: { says: "Busy, with chats moving by themselves", size: BUSY, live: true },
  calm: { says: "Two projects, a handful of chats, one ask, one pane", size: CALM },
  one: { says: "One project, one workspace, one chat", size: { ...CALM, projects: 1, workspaces: 1, roots: 1 } },
  empty: { says: "One project with no chat open", size: { ...CALM, projects: 1, workspaces: 1, roots: 0 } },
  welcome: { says: "No project open", size: { ...CALM, projects: 0 } },
};
for (const view of ["chats", "explorer", "search", "skills"])
  SCENES[`left-${view}`] = { says: `Busy, ${view} in the left sidebar`, size: BUSY, views: { navigation: view } };
for (const view of ["asks", "updates", "personas", "vaults"])
  SCENES[`right-${view}`] = { says: `Busy, ${view} in the right sidebar`, size: BUSY, views: { aside: view } };
for (const view of ["repos", "changes"])
  SCENES[`panel-${view}`] = { says: `Busy, ${view} in the Panel's left half`, size: BUSY, views: { "panel-left": view } };
for (const view of ["notices", "memory", "todos", "sessions"])
  SCENES[`panel-${view}`] = { says: `Busy, ${view} in the Panel's right half`, size: BUSY, views: { "panel-right": view } };
