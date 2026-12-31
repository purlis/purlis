// PROTOTYPE (#10907), throwaway: never merged. What the striped bar switches, and where each is
// kept: in the address, so a picture of it can be asked for by its address.
export const STOPS = {
  hand: "1 The signal", inbox: "2 The Inbox", line: "3 The line in a pane", asks: "4 The ask",
  buttons: "5 Buttons", tips: "6 Tooltips", settings: "7 From Settings", kinds: "8 Every kind",
} as const;
export type Stop = keyof typeof STOPS;
type Def = { says: string; on: readonly (Stop | "all")[]; options: Record<string, string> };
/** The first option of each is what was decided, or what I recommend. */
export const DEFS = {
  hand: { says: "The hand", on: ["hand"], options: { hop: "hops (decided)", blink: "blinks", still: "never moves" } },
  waiting: { says: "Waiting", on: ["hand", "inbox"], options: { "30": "30", "5": "5", "1": "1", "0": "none here" } },
  again: { says: "Moves", on: ["hand"], options: { each: "at each arrival, to try it", rule: "at most every 5 min (decided)" } },
  save: { says: "Not saved", on: ["hand", "settings"], options: { quiet: "grey, the hand counts it", red: "red, as in version D" } },
  count: { says: "Number", on: ["hand"], options: { true: "the true number", nine: "9+" } },
  views: { says: "Views", on: ["hand"], options: { three: "three: Asks, Updates, Notices", two: "two: setup inside Updates" } },
  program: { says: "Terminal", on: ["line"], options: { editor: "an editor", diff: "a diff", prompt: "a permission prompt", fresh: "a new chat", shell: "a shell, no foot" } },
  line: { says: "In a pane", on: ["line"], options: { float: "a floating line", none: "nothing", today: "today: a strip above the terminal" } },
  stands: { says: "It stands", on: ["line"], options: { top: "at the top right", foot: "at the bottom right" } },
  rest: { says: "A long list", on: ["hand", "inbox"], options: { few: "the first three open", all: "every short one open" } },
  weight: { says: "Allow and Deny", on: ["asks", "hand", "line"], options: { same: "weigh the same", edge: "Allow has the accent edge" } },
  allow: { says: "A permission", on: ["line"], options: { without: "without the line (decided)", with: "with the line" } },
  card: { says: "Ask", on: ["asks"], options: {} as Record<string, string> },
  look: { says: "The ask", on: ["asks", "hand", "line", "kinds"], options: { a: "A, four lines", b: "B, the place on its own row", c: "C, who asks first", last: "the card before" } },
  flow: { says: "A push", on: ["asks"], options: { b: "B, two presses", a: "A, three presses" } },
  halt: { says: "After a Stop", on: ["asks", "hand"], options: { answers: "the forge answers", lost: "it does not answer" } },
  width: { says: "Card", on: ["asks"], options: { "280": "280 px", "264": "264 px, as in the column", "366": "366 px, a phone" } },
  after: { says: "Busy mark", on: ["asks", "buttons"], options: { "150": "after 150 ms", "300": "after 300 ms" } },
  press: { says: "Pressed", on: ["asks", "buttons"], options: { step: "1.27 to 1", strong: "1.5 to 1" } },
  tips: { says: "Tooltips", on: ["tips"], options: { once: "gone at once", mid: "gone after 100 ms", today: "gone after 300 ms, as today" } },
  motion: { says: "Motion", on: ["all"], options: { full: "as the system says", reduced: "reduced" } },
} satisfies Record<string, Def>;
export type Key = keyof typeof DEFS;
const asked = new URLSearchParams(location.search);
/** Keys that are numbers come in their own order, so these are named. */
const FIRST: Record<string, string> = { card: "ci6", waiting: "5", width: "280", after: "300", again: "rule" };
export const switches = Object.fromEntries(
  Object.entries(DEFS).map(([key, def]) => [key, asked.get(key) ?? (FIRST[key] ?? Object.keys(def.options)[0])]),
) as Record<Key, string>;
export const stopOf = (): Stop => (Object.keys(STOPS) as Stop[]).find((one) => one === asked.get("stop")) ?? "hand";
export function keep(key: string, value: string) {
  const at = new URL(location.href);
  at.searchParams.set(key, value);
  history.replaceState(null, "", at);
}
