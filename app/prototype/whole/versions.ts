// PROTOTYPE (#10905), throwaway: never merged. The versions of the whole window, and what each one
// chooses where the decisions leave room. D is the second round, and the first one shown. Every choice is a switch of its own, so parts can be mixed.
export const CHOICES = {
  frame: { says: "Ground", options: { sheets: "sheets on a desk", flat: "one flat desk", stage: "only the front pane lit", lifted: "a line round each pane, the front one lifted", shared: "one frame, one line between panes" } },
  rail: { says: "Rail", options: { tiles: "projects beside views", joined: "one bar for both", slim: "slim, names on hover" } },
  head: { says: "Head of Chats", options: { title: "title, field under it", field: "the field is the head", line: "one line, find on press" } },
  column: { says: "Side column", options: { one: "one view", two: "a second in the lower third" } },
  says: { says: "Pane head says", options: { name: "name", doing: "name and what it does", tab: "nothing the tab says" } },
  buttons: { says: "Pane buttons", options: { front: "front pane, others on hover", always: "always, every pane", hover: "on hover only", bar: "one set, beside the tabs", head: "in the front pane's head, others on hover" } },
  accent: { says: "Accent", options: { lavender: "lavender", workspace: "the workspace's colour" } },
  work: { says: "Working", options: { ring: "A an open ring that turns", light: "B a light round the square", line: "C a line under the square", quiet: "a quiet grey block", none: "no block, only the lit mark", lit: "a white block", colour: "a blue block" } },
  marks: { says: "State shapes", options: { out: "beside whole letters", in: "over the letters" } },
  pick: { says: "Selected", options: { c: "C the pane's own piece", a: "A hugs the item", b: "B name and ring", was: "as D was" } },
  pitch: { says: "Row space", options: { "34": "34 px", "36": "36 px", "30": "30 px, as D was" } },
  icons: { says: "Squares in lists", options: { "18": "18 px", "16": "16 px", "20": "20 px, as D was" } },
  tight: { says: "Density", options: { no: "comfortable", yes: "compact" } },
  card: { says: "A chat's details", options: { ask: "when asked for", hover: "on hover, as D was" } },
  low: { says: "Lower view's icons", options: { ends: "at the foot of the rail", title: "in the lower part's title", as: "all at the top, as D was" } },
  tabs: { says: "Tabs", options: { join: "A one shape with the frame", inside: "B the frame's first line", head: "C the tab is the pane's head", as: "as D was" } },
  line: { says: "The line round what you are on", options: { grey: "grey", accent: "the workspace's colour" } },
  signs: { says: "Memory and Skills", options: { tried: "brain and cap", one: "box and sparkle, as today", was: "every sign as D was" } },
  acts: { says: "Behaviour", options: { two: "round two's", one: "round one's" } },
  foot: { says: "A project's tile", options: { no: "A grey, as now", own: "B a line in the project's own colour" } },
  persona: { says: "A persona's tab begins with", options: { drawing: "A a drawing of a person", square: "B its lettered square" } },
  count: { says: "The hand says", options: { true: "the true number", nine: "9+" } },
} as const;
export type Key = keyof typeof CHOICES;
export type Choices = { [K in Key]: keyof (typeof CHOICES)[K]["options"] };
const was = { pick: "was", pitch: "30", icons: "20", tight: "no", low: "as", signs: "was", tabs: "as", line: "grey", foot: "no", persona: "drawing" } as const;
const same = { ...was, accent: "lavender", work: "lit", marks: "in", count: "nine", card: "ask", acts: "one" } as const;
export type V = "m" | "a" | "b" | "c" | "d";
export const VERSIONS: Record<V, { name: string; choices: Choices }> = {
  // The maintainer's own mix, put together on the bar, on the second round's behaviour.
  m: { name: "The mix", choices: {
    frame: "shared", rail: "joined", head: "line", column: "two", says: "doing", buttons: "head", accent: "workspace", work: "ring", marks: "out", count: "nine",
    pick: "c", pitch: "36", icons: "16", tight: "no", card: "ask", low: "ends", signs: "tried", tabs: "join", line: "grey", foot: "no", persona: "drawing", acts: "two",
  } },
  d: { name: "Round two", choices: { ...was, card: "hover", acts: "two", accent: "lavender", work: "none", marks: "out", count: "true", frame: "lifted", rail: "joined", head: "line", column: "one", says: "tab", buttons: "head" } },
  a: { name: "A Sheets", choices: { ...same, frame: "sheets", rail: "tiles", head: "title", column: "one", says: "name", buttons: "front" } },
  b: { name: "B Two floors", choices: { ...same, frame: "flat", rail: "joined", head: "field", column: "two", says: "doing", buttons: "always" } },
  c: { name: "C Stage", choices: { ...same, frame: "stage", rail: "slim", head: "line", column: "one", says: "tab", buttons: "bar" } },
};
const asked = new URLSearchParams(location.search);
export const versionOf = (): V => (["m", "a", "b", "c", "d"] as const).find((one) => one === asked.get("v")) ?? "m";
/** The version's own choices, with those the address names laid over them. */
export function choicesOf(v: V, over = new URLSearchParams(location.search)): Choices {
  const made: Record<string, string> = { ...VERSIONS[v].choices };
  for (const [key, { options }] of Object.entries(CHOICES)) {
    const said = over.get(key);
    if (said !== null && said in options) made[key] = said;
  }
  return made as Choices;
}
