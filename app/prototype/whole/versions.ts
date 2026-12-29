// PROTOTYPE (#10905), throwaway: never merged. The versions of the whole window, and what each one
// chooses where the decisions leave room. Every choice is a switch of its own, so parts can be mixed.
export const CHOICES = {
  frame: { says: "Ground", options: { sheets: "sheets on a desk", flat: "one flat desk", stage: "only the front pane lit" } },
  rail: { says: "Rail", options: { tiles: "projects beside views", joined: "one bar for both", slim: "slim, names on hover" } },
  head: { says: "Head of Chats", options: { title: "title, field under it", field: "the field is the head", line: "one line, find on press" } },
  column: { says: "Side column", options: { one: "one view", two: "a second in the lower third" } },
  says: { says: "Pane head says", options: { name: "name", doing: "name and what it does", tab: "nothing the tab says" } },
  buttons: { says: "Pane buttons", options: { front: "front pane, others on hover", always: "always, every pane", hover: "on hover only", bar: "one set, beside the tabs" } },
  accent: { says: "Accent", options: { lavender: "lavender", workspace: "the workspace's colour" } },
  work: { says: "Working chats", options: { lit: "lit, no colour", colour: "lit and blue" } },
} as const;
export type Key = keyof typeof CHOICES;
export type Choices = { [K in Key]: keyof (typeof CHOICES)[K]["options"] };
const same = { accent: "lavender", work: "lit" } as const;
export type V = "a" | "b" | "c";
export const VERSIONS: Record<V, { name: string; choices: Choices }> = {
  a: { name: "A Sheets", choices: { ...same, frame: "sheets", rail: "tiles", head: "title", column: "one", says: "name", buttons: "front" } },
  b: { name: "B Two floors", choices: { ...same, frame: "flat", rail: "joined", head: "field", column: "two", says: "doing", buttons: "always" } },
  c: { name: "C Stage", choices: { ...same, frame: "stage", rail: "slim", head: "line", column: "one", says: "tab", buttons: "bar" } },
};
const asked = new URLSearchParams(location.search);
export const versionOf = (): V => (["a", "b", "c"] as const).find((one) => one === asked.get("v")) ?? "a";
/** The version's own choices, with those the address names laid over them. */
export function choicesOf(v: V, over = new URLSearchParams(location.search)): Choices {
  const made: Record<string, string> = { ...VERSIONS[v].choices };
  for (const [key, { options }] of Object.entries(CHOICES)) {
    const said = over.get(key);
    if (said !== null && said in options) made[key] = said;
  }
  return made as Choices;
}
