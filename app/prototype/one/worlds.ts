// PROTOTYPE (#10909), throwaway: never merged. A project that was opened stands beside the one that comes: its chats, versions, asks
// and settings are kept whole, and come back when it is pressed (the first hour, third time, point 2). In memory, as all of it.
import { get, lately, replaceAll, say, set, toTerminal, type S } from "../whole/store";
import { goesOn } from "../notices/told";
import { put as putQ, q } from "../notices/queue";
import { now as settings, put as putSettings } from "../settings/state";
import { factsOf, ownWs, type Facts } from "../settings/data";
import { PROJECTS, WORKSPACES } from "../world";
import { mineNow, mineWas } from "./joint";

type World = { key: string; colour: number; names: string[]; ws: string; own: string | null; facts: Facts | null; state: S; queue: ReturnType<typeof q>; settings: ReturnType<typeof settings>; mine: ReturnType<typeof mineNow> };
/** The last one first. */
let kept: World[] = [];
let front = { key: "", colour: 0 }, colours = 0;
/** Drawn anew: main.tsx gives it. */
export const redraw = { it: () => {} };
/** The colour of the first project in front: each keeps its own wherever it stands. */
export const colourNow = () => front.colour;
export const isOpen = (key: string) => key !== "" && (front.key === key || kept.some((one) => one.key === key));
const park = () => {
  const state = get();
  kept.unshift({ ...front, names: PROJECTS.slice(0, state.size.projects), ws: WORKSPACES[0], own: ownWs.is, facts: factsOf.is, state: { ...state, way: null, dialog: null, palette: false, among: null, result: null }, queue: q(), settings: { ...settings(), open: false }, mine: mineNow() });
};
/** A project comes to the front that was not open. `beside`: from the window, so that what is there stays. */
export function arrives(key: string, beside: boolean) {
  if (beside) park(); else { kept = []; colours = 0; }
  colours += beside ? kept[0].names.length : 0;
  front = { key, colour: colours };
  lately.length = 0; lately.unshift(-1);
}
export function forgetWorlds() { kept = []; colours = 0; front = { key: "", colour: 0 }; }
function back(world: World, project: number) {
  park();
  kept = kept.filter((one) => one !== world);
  front = { key: world.key, colour: world.colour };
  PROJECTS[0] = world.names[0]; WORKSPACES[0] = world.ws; ownWs.is = world.own; factsOf.is = world.facts;
  mineWas(world.mine);
  putSettings(world.settings);
  replaceAll(world.state);
  putQ(world.queue);
  lately.length = 0; lately.unshift(-1);
  set({ project, openAsk: null, way: null });
  redraw.it();
  // What was at work goes on where it was.
  for (const chat of Object.values(get().chats)) if (chat.state === "working") goesOn(chat.id);
  setTimeout(toTerminal, 60);
}
export type Kept = { name: string; waits: number; colour: number; go: () => void };
export const keptProjects = (): Kept[] => kept.flatMap((world) => world.names.map((name, at) => ({ name, waits: world.queue.asks.filter((one) => one.project === at).length, colour: world.colour + at, go: () => back(world, at) })));
/** To one that is open already, by its folder. */
export function goOpen(key: string) {
  const world = kept.find((one) => one.key === key);
  if (world) back(world, world.state.project); else set({ way: null });
  say(`${PROJECTS[get().project]} is open already`);
}
