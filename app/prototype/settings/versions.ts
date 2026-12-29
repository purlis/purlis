// PROTOTYPE (#10906), throwaway: never merged. The versions, and what each chooses. Any one choice
// can be changed on the striped bar, and is then a part of the address.
export type V = "today" | "a" | "b" | "c";
export const CHOICES = {
  selects: { says: "Selects", options: [["plain", "no edge (#10900)"], ["edge", "with an edge"]] },
  cells: { says: "Numbers in a table", options: [["hover", "edge on hover"], ["edge", "always an edge"]] },
  limits: { says: "Limits", options: [["levels", "a table, by level"], ["limit", "rows, by limit"]] },
  lines: { says: "Between rows", options: [["thin", "a thin line"], ["none", "no line (#10900)"]] },
  list: { says: "List of pages", options: [["level", "one level at a time"], ["all", "all 43 in one list"]] },
} as const;
export type Choices = { [K in keyof typeof CHOICES]: (typeof CHOICES)[K]["options"][number][0] };
/** The choices each version has a use for, on the striped bar. */
export const OFFERS: Record<V, readonly (keyof Choices)[]> = { today: [], a: ["selects", "cells", "limits", "list"], b: ["selects", "cells", "limits", "list"], c: ["lines", "selects", "list"] };
const OF: Record<"a" | "b" | "c", Choices> = {
  c: { selects: "plain", cells: "edge", limits: "limit", lines: "thin", list: "level" },
  a: { selects: "plain", cells: "hover", limits: "levels", lines: "none", list: "level" },
  b: { selects: "plain", cells: "edge", limits: "limit", lines: "thin", list: "all" },
};
export const versionOf = (asked = new URLSearchParams(location.search)): V => {
  const v = asked.get("v");
  return v === "today" || v === "a" || v === "b" ? v : "c";
};
export function choicesOf(v: V, asked = new URLSearchParams(location.search)): Choices {
  const base = OF[v === "today" ? "c" : v];
  return Object.fromEntries(Object.entries(CHOICES).map(([key, { options }]) => {
    const own = asked.get(key);
    return [key, options.some(([value]) => value === own) ? own : base[key as keyof Choices]];
  })) as Choices;
}
