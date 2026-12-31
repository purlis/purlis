// PROTOTYPE (#10906), throwaway: never merged. What the search finds: every row of every kind on the pages
// drawn here, and on the others what the app's own search finds, by the app's own list and rule
// (`src/settings/search.ts`). So it never finds less than today's.
import { PROJECTS, WORKSPACES } from "../../world";
import { everySetting, found as today } from "../../../src/settings/search";
import { LISTED, type Level } from "../data";
import type { S } from "../state";
import { DRAWN, everyPlace, type Place } from "./pages";

export type Named = { label: string; help: string };
export type Other = { id: string; label: string; level: Level; rows: Named[]; help: string };
const all = () => everySetting({ plane: PROJECTS[0], workspace: WORKSPACES[0] });
const text = (one: unknown) => (typeof one === "string" ? one : "");
const listed = (groups: ReturnType<typeof all>): Other[] =>
  groups.flatMap(({ level, groups: some }) => some.map((one) => ({ id: one.id, label: one.label, level: level as Level, help: text(one.help), rows: one.settings.map((each) => ({ label: text((each as Named).label), help: text((each as Named).help) })).filter((each) => each.label !== "") })));
const isDrawn = (id: string) => DRAWN.some((one) => one.id === id);
/** A page that is not drawn here: what it holds, by name. */
export const otherOf = (id: string) => listed(all()).find((one) => one.id === id);

export type Found = { places: (Place & { ids: string[] })[]; others: Other[]; n: number };
const holds = (words: string, ...texts: string[]) => texts.some((one) => one.toLocaleLowerCase().includes(words));
export function find(s: S): Found {
  const words = s.words.trim().toLocaleLowerCase();
  const pages = listed(all());
  // What the app's own search finds on a page: its settings are sheets here, by the same name.
  const theirs = words === "" || s.setHere ? [] : listed(today(all(), words));
  const places = everyPlace(s).flatMap((place) => {
    // The filter is about the one whose settings are shown.
    if (s.setHere && place.page.level !== s.level) return [];
    const listing = LISTED.find((one) => one.id === place.page.id);
    // A page looked for by its name shows whole, as today; so does a group.
    const whole = words !== "" && !s.setHere && holds(words, place.page.label, place.sheet.title, place.sheet.says ?? "", place.under?.pool ?? "", pages.find((one) => one.id === place.page.id)?.help ?? "", ...(listing?.also ?? [])) || (words !== "" && !s.setHere && theirs.some((one) => one.id === place.page.id && one.rows.some((row) => row.label === place.sheet.title)));
    const ids = place.sheet.rows.filter((one) => (!s.setHere || one.set?.(s) === true) && (words === "" || whole || holds(words, one.words))).map((one) => one.id);
    return ids.length > 0 ? [{ ...place, ids }] : [];
  });
  const others = theirs.filter((one) => !isDrawn(one.id) || !places.some((place) => place.page.id === one.id));
  return { places, others, n: places.reduce((sum, one) => sum + one.ids.length, 0) + others.reduce((sum, one) => sum + Math.max(1, one.rows.length), 0) };
}
/** The pages today's search finds that this one does not: none, for any word. */
export function missing(s: S, words: string): string[] {
  const mine = find({ ...s, words, setHere: false });
  const has = new Set([...mine.places.map((one) => one.page.id), ...mine.others.map((one) => one.id)]);
  return listed(today(all(), words)).map((one) => one.id).filter((one) => !has.has(one));
}
/** How many today's search finds, for the check that this one finds no fewer. */
export const todayFinds = (words: string) => listed(today(all(), words)).reduce((sum, one) => sum + Math.max(1, one.rows.length), 0);
