// PROTOTYPE (#10907), throwaway: never merged. What waits for the person, in memory, and when the
// one signal moves. Every name in it is made up.
import { useSyncExternalStore } from "react";
import { get, panesOf, set as setWindow, tabOf, wsOf, type S, type Scope } from "../whole/store";
import { switches } from "./switches";

export type FileChange = { path: string; plus: number; minus: number; lines: string[] };
export type Yes = {
  says: string; working: string; done: string; variant: "grants" | "primary" | "danger" | "secondary";
  /** Asked once more, in the same place. */
  again?: string;
  /** Not offered until this was opened. */
  opens?: "changes" | "brief";
  ms: number;
};
/** One ask as facts, so one part draws every kind. Words in backticks are drawn as code. */
export type Ask = {
  id: string; kind: string; project: number; chat: string | null; since: number;
  /** Its one line: in a closed row, in a pane's floating line, for a screen reader. */
  short: string;
  /** The question, in purlis's words: what a yes does. */
  q: string;
  where?: string;
  /** What a yes does, and what is unusual. */
  facts?: { says: string; warn?: boolean }[];
  /** A machine's own words, always whole. */
  command?: string;
  files?: FileChange[];
  others?: FileChange[];
  /** The chat's words, quoted, after purlis's. */
  quote?: string;
  /** A question's own words. */
  words?: string;
  choices?: string[];
  rules?: [string, string][];
  brief?: string[];
  details?: [string, string][];
  yes?: Yes;
  no?: { says: string; done: string };
  more?: string[];
  /** Its first press is refused, to be seen. */
  refuses?: string;
  signIn?: boolean;
  risk?: boolean;
  /** Runs out at (ms since 1970). */
  until?: number;
  /** The same request from so many chats. */
  same?: number;
  /** Longer than 7 rows: one row until pressed. */
  long?: boolean;
  /** The terminal shows it already: no floating line, by the decision. */
  inTerminal?: boolean;
  /** Its button leads to a row of Settings. */
  settings?: boolean;
};
type Made = Omit<Ask, "id" | "project" | "chat" | "since">;

const CI: FileChange = {
  path: ".github/workflows/ci.yml", plus: 3, minus: 1,
  lines: [" jobs:", "   test:", "     runs-on: ubuntu-latest", "-    timeout-minutes: 10", "+    timeout-minutes: 20", "+    permissions:", "+      contents: read", "     steps:", "       - uses: actions/checkout@v4"],
};
const RELEASE: FileChange = {
  path: ".github/workflows/release.yml", plus: 12, minus: 4,
  lines: [" on:", "-  workflow_dispatch:", "+  push:", "+    tags:", "+      - \"v*\"", " jobs:", "   publish:", "     runs-on: ubuntu-latest", "+    environment: release", "     steps:", "-      - run: npm publish", "-        env:", "-          NODE_AUTH_TOKEN: ${{ secrets.NPM_TOKEN }}", "+      - run: npm ci", "+      - run: npm test", "+      - name: Publish", "+        run: npm publish --provenance --access public --tag ${{ github.ref_name }}", "+        env:", "+          NODE_AUTH_TOKEN: ${{ secrets.NPM_TOKEN }}", "+          NPM_CONFIG_PROVENANCE: \"true\"", "+          PUBLISH_FROM: ${{ github.ref_name }}"],
};
/** What the lines are once somebody pushed over them. */
export const CI_MOVED: FileChange = { ...CI, plus: 4, lines: [...CI.lines.slice(0, 7), "+      id-token: write", ...CI.lines.slice(7)] };
const named = (path: string, plus: number, minus: number): FileChange => ({ path, plus, minus, lines: [" steps:", "-  - run: npm test", "+  - run: npm test -- --coverage", "+  - run: npm run report"] });
const OTHERS: FileChange[] = [
  { path: "src/login/session.ts", plus: 41, minus: 12, lines: [" export function readSession(from: Storage) {", "-  return JSON.parse(from.getItem(KEY)!);", "+  const held = from.getItem(KEY);", "+  return held === null ? undefined : parse(held);", " }"] },
  { path: "src/login/session.test.ts", plus: 66, minus: 0, lines: ["+test(\"a missing session is no session\", () => {", "+  expect(readSession(empty)).toBeUndefined();", "+});"] },
  { path: "scripts/release-notes.sh", plus: 9, minus: 2, lines: [" set -eu", "-git log --oneline \"$1\"..HEAD", "+git log --format='- %s' \"$1\"..HEAD"] },
  { path: "package.json", plus: 1, minus: 1, lines: ["-    \"report\": \"nyc report\"", "+    \"report\": \"c8 report\""] },
  { path: "docs/login.md", plus: 7, minus: 3, lines: ["-The session is kept for a day.", "+The session is kept until the person signs out."] },
];
const min = 60_000;
const pushYes = (done: string, opens?: "changes"): Yes => ({ says: "Push", working: "Pushing", done, variant: "primary", opens, ms: 1100 });
const push = (q: string, files: FileChange[], more: Partial<Made> = {}): Made => ({
  kind: "push", short: q.replace(/`|\?$/g, ""), q, where: "acme/web-shop", long: true, files, others: OTHERS,
  facts: [{ says: "CI may run these with the repo's secrets." }], quote: "Merge main into fix-login",
  yes: pushYes(`Pushed ${files.length} CI files`, "changes"), no: { says: "Don't", done: "Not pushed" },
  details: [["Pushes", "4be1c07d92aa"], ["On main now", "9f30b1d4c5e8"], ["Sign-in", "The one that allows CI files, for this push only"], ["Sent in all", "7 files, as one commit"], ["Waits until", "Tomorrow, 14:02"]],
  ...more,
});
const allow = (more: Partial<Yes> = {}): Yes => ({ says: "Allow once", working: "Allowing", done: "Allowed once", variant: "grants", ms: 90, ...more });

/** Every card there is to look at. The order is the picker's. */
export const CARDS: Record<string, { says: string; ask: Made }> = {
  ci2: { says: "CI push, 2 files", ask: push("Push 2 CI files to `fix-login`?", [CI, RELEASE]) },
  ci6: {
    says: "CI push, 6 files, long names",
    ask: push("Push 6 CI files to `renovate/group-accessibility-and-build-tools`?", [
      named(".github/workflows/accessibility-checks-on-every-supported-browser.yml", 18, 6), named(".github/workflows/publish-storybook-and-visual-baselines.yml", 44, 0),
      CI, RELEASE, named(".github/actions/set-up-node-and-cache/action.yml", 5, 5), named(".github/workflows/nightly.yml", 2, 2),
    ], { quote: "Group the accessibility and build tools, and run both sets of checks on every supported browser before a release" }),
  },
  small: { says: "CI push, 2 lines in all", ask: push("Push 1 CI file to `fix-login`?", [{ path: ".github/workflows/ci.yml", plus: 1, minus: 1, lines: ["-    timeout-minutes: 10", "+    timeout-minutes: 20"] }], { others: [], quote: "Give the tests longer", yes: pushYes("Pushed 1 CI file") }) },
  owners: { says: "CI push, only who reviews", ask: push("Push `CODEOWNERS` to `new-owners`?", [{ path: ".github/CODEOWNERS", plus: 2, minus: 2, lines: ["-/services/ledger  @acme/payments", "+/services/ledger  @acme/platform", "-*  @acme/reviewers", "+*  @acme/everyone"] }], { others: [], facts: [{ says: "This decides who reviews." }], quote: "Move ledger to platform", yes: pushYes("Pushed CODEOWNERS") }) },
  signin: { says: "CI push, a sign-in is missing", ask: push("Push 2 CI files to `fix-login`?", [CI, RELEASE], { signIn: true }) },
  refused: { says: "CI push, the press fails", ask: push("Push 2 CI files to `fix-login`?", [CI, RELEASE], { refuses: "The forge did not answer in time. Nothing was pushed." }) },
  permission: { says: "A command", ask: { kind: "permission", short: "Run npm test -- --coverage", q: "Run this command?", command: "npm test -- --coverage", inTerminal: true, yes: allow(), no: { says: "Deny", done: "Denied" }, more: ["Allow for this chat", "Always allow in this project"] } },
  same: { says: "A command, from 3 chats", ask: { kind: "permission", short: "Run npm test", q: "Run this command?", command: "npm test", same: 3, inTerminal: true, yes: allow({ says: "Allow for all 3", done: "Allowed once, for 3 chats" }), no: { says: "Deny", done: "Denied for 3 chats" } } },
  risky: { says: "A command, high risk", ask: { kind: "permission", short: "Push to main", q: "Push to `main`, a protected branch?", command: "git push origin main", risk: true, inTerminal: true, yes: allow({ again: "Push to `main`? There is no undo." }), no: { says: "Deny", done: "Denied" } } },
  reach: { says: "A connection, 60 seconds", ask: { kind: "reach", short: "Reach api.example.com", q: "Reach `api.example.com`?", facts: [{ says: "Allow lasts for this chat." }], until: min, yes: allow({ says: "Allow", done: "Allowed for this chat", ms: 120 }), no: { says: "Keep blocked", done: "Kept blocked" }, more: ["Allow for you, on this machine", "Allow for everyone in this project"] } },
  run: {
    says: "A run with a secret, long",
    ask: {
      kind: "run", short: "Let curl use API_KEY", q: "Let curl use `API_KEY`?", until: 65_000,
      facts: [{ says: "From vault team, for `api.example.com`." }, { says: "Not the usual curl: `./bin/curl`", warn: true }],
      command: "curl --fail --silent --show-error --max-time 30 --retry 3 -H \"Authorization: Bearer $API_KEY\" -H \"Content-Type: application/json\" -X POST https://api.example.com/v2/projects/web-shop/releases --data '{\"tag\":\"v2.4.0\",\"notes\":\"Login keeps its session\",\"draft\":false}'",
      yes: allow({ again: "Give `API_KEY` to `./bin/curl`? It can read the key.", ms: 150 }), no: { says: "Don't allow", done: "Not allowed" }, details: [["Folder", "web-shop/"], ["Vault", "team, on this machine"]],
    },
  },
  question: { says: "A question with choices", ask: { kind: "question", short: "Which rounding is right?", q: "Which rounding is right?", words: "The two invoices round differently. The old one rounds half to even, the new one half up.", choices: ["Half to even", "Half up"] } },
  login: { says: "A login", ask: { kind: "login", short: "Log in to shop.example.com", q: "Log in to `shop.example.com` as bot?", facts: [{ says: "With its password from vault team." }, { says: "First time on this site.", warn: true }], until: 12 * min, yes: allow({ working: "Logging in", done: "Logged in once", ms: 900 }), no: { says: "Don't allow", done: "Not logged in" }, details: [["Address", "https://shop.example.com/admin/login"]] } },
  merge: {
    says: "A merge",
    ask: {
      kind: "merge", short: "Merge #482 into main", q: "Merge #482 into `main`?", where: "acme/web-shop", long: true, others: [CI, ...OTHERS],
      facts: [{ says: "Required checks passed at 14:02." }, { says: "Failed, not required: lint", warn: true }, { says: "You haven't opened these changes in purlis." }],
      quote: "Fix the login page", yes: { says: "Merge", working: "Merging", done: "Merged #482 into main", variant: "primary", again: "Merge #482 into `main`? There is no undo.", ms: 1400 }, no: { says: "Don't merge", done: "Not merged" },
      details: [["Head", "4be1c07d92aa"], ["Lock", "The repo's rule, as when you were asked"], ["Opened by", "sam"]],
    },
  },
  policy: {
    says: "A policy, 9 looser rules",
    ask: {
      kind: "policy", short: "Loosen 9 rules on this machine", q: "Loosen 9 rules on this machine?", long: true, facts: [{ says: "For every chat of this project." }],
      rules: [["Merges", "no longer wait for you"], ["Pushes to main", "allowed"], ["Ports", "every port, not only 3000"], ["Hosts", "every host"], ["Sandbox", "off for devops"], ["Secrets", "handed out without asking"], ["Tasks", "any persona, no yes needed"], ["Deleting files", "allowed outside git"], ["Budget", "no limit"]],
      yes: { says: "Accept", working: "Accepting", done: "9 rules loosened", variant: "secondary", again: "Loosen all 9? Chats stop asking you about them.", ms: 200 }, no: { says: "Not now", done: "The rules stay as they are" }, details: [["Commit", "a81f0c2e77d1"]],
    },
  },
  dispatch: {
    says: "A task, its brief 42 lines",
    ask: {
      kind: "dispatch", short: "Start a task as reviewer", q: "Start a task as reviewer?", where: "On this Mac", facts: [{ says: "It gets reviewer's tools and access." }],
      brief: Array.from({ length: 42 }, (_, at) => ["Read the change on fix-login against main.", "Look at the session code first: what happens when the store is empty?", "Run the tests. Say which ones you ran and what they answered.", "Do not change any file. Report what you found, worst first.", "", "What I already checked:", "The types hold, and the page opens in both browsers."][at % 7]),
      yes: { says: "Approve", working: "Starting", done: "Started a task as reviewer", variant: "primary", opens: "brief", ms: 700 }, no: { says: "Refuse", done: "Refused" }, details: [["Task name", "review-fix-login"], ["Profile", "The project's"]],
    },
  },
  stopped: { says: "A chat that stopped", ask: { kind: "stopped", short: "Stopped before it finished", q: "Stopped before it finished", facts: [{ says: "Its session host went away while it worked." }], yes: { says: "Go on", working: "Starting", done: "It goes on", variant: "secondary", ms: 1200 }, no: { says: "Dismiss", done: "Dismissed" } } },
  save: { says: "A save that is blocked", ask: { kind: "save", short: "Saving lantern is blocked", q: "Saving lantern is blocked", facts: [{ says: "The forge refused the push. Your changes are kept on this machine." }], yes: { says: "Save again", working: "Saving", done: "Saved the project", variant: "secondary", ms: 1400 } } },
  runner: { says: "A runner that is gone", ask: { kind: "runner", short: "No chat can start on runner-2", q: "No chat can start on runner-2", settings: true, facts: [{ says: "It has not answered since 11:20, and this project's chats run there." }], yes: { says: "Open its setting", working: "Opening", done: "", variant: "secondary", ms: 0 } } },
};
let made = 0;
export function make(card: string, chat: string | null, project = 0, since = Date.now()): Ask {
  const { ask } = CARDS[card];
  made += 1;
  return { ...ask, id: `${card}-${made}`, chat, project, since, until: ask.until && Date.now() + ask.until };
}

// ---- The queue ---------------------------------------------------------------------------------
export type Q = {
  asks: Ask[]; scope: Scope; open: string | null;
  /** When each push or brief was opened, and at which lines. */
  opened: Record<string, { at: string; lines: number }>;
  /** What the forge has: `lines` moves with the changed lines; `moved` is told at the next read. */
  forge: { lines: number; moved: "same" | "other" | null };
  /** What fills the main area: an ask's changes or its brief. */
  shows: { ask: string; what: "changes" | "brief" } | null;
  hops: number; folded: string[]; presses: number; settings: false | "page" | "row"; said: string;
};
let state: Q = {
  asks: [], scope: "project", open: null, opened: {}, forge: { lines: 1, moved: null }, shows: null, hops: 0, folded: [], presses: 0, settings: false, said: "",
};
const heard = new Set<() => void>();
export const q = () => state;
export function put(next: Partial<Q> | ((s: Q) => Partial<Q>)) {
  state = { ...state, ...(typeof next === "function" ? next(state) : next) };
  heard.forEach((one) => one());
}
const listen = (one: () => void) => (heard.add(one), () => void heard.delete(one));
export const useQ = () => useSyncExternalStore(listen, q);

/** What runs out first, then what holds the most, then the longest wait. */
const WEIGHT: Record<string, number> = { runner: 0, save: 0, stopped: 1 };
const inOrder = (asks: readonly Ask[]) => [...asks].sort((a, b) => (a.until ?? Infinity) - (b.until ?? Infinity) || (WEIGHT[a.kind] ?? 2) - (WEIGHT[b.kind] ?? 2) || a.since - b.since);
export function inScope(all: Q, s: S, scope: Scope): Ask[] {
  const mine = inOrder(all.asks.filter((one) => one.project === s.project));
  if (scope === "project") return mine;
  const tab = tabOf(s);
  const seen = tab ? panesOf(tab.tree) : [];
  return mine.filter((one) => one.chat !== null && (scope === "chat" ? seen.includes(one.chat) : s.chats[one.chat]?.ws === wsOf(s)));
}
/** The narrowest scope that has a row: chosen as Asks opens, and it stays. */
export const narrowest = (): Scope => (["chat", "workspace"] as const).find((one) => inScope(state, get(), one).length > 0) ?? "project";

const MANY = [
  "stopped", "permission", "ci2", "question", "save", "same", "merge", "reach", "dispatch", "risky", "login", "ci6", "permission", "question", "run",
  "permission", "stopped", "small", "permission", "question", "permission", "permission", "question", "policy", "permission", "question", "permission", "permission", "question", "permission",
];
/** 0, 1, 5 or 30 waiting, always the same ones. */
export function fill(n: number) {
  const s = get();
  const tab = tabOf(s);
  const seen = tab ? panesOf(tab.tree) : [];
  const mine = Object.values(s.chats).filter((one) => one.project === 0 && !seen.includes(one.id));
  const ids = [...mine.filter((one) => one.state === "needs"), ...mine.filter((one) => one.state !== "needs")].map((one) => one.id);
  const asks = (n === 1 ? ["question"] : MANY.slice(0, n)).map((card, at) => {
    const one = make(card, card === "save" || card === "policy" ? null : ids[at % ids.length], 0, Date.now() - (at * 9 + 2) * min);
    // In a long list nothing runs out while you look round.
    return one.until ? { ...one, until: Date.now() + (18 + at) * min } : one;
  });
  // Another project always has two, so an empty hand can say so.
  const far = Object.values(s.chats).filter((one) => one.project === 1).slice(0, 2).map((one) => make("question", one.id, 1));
  put({ asks: [...asks, ...far], open: null, opened: {}, shows: null, folded: [], forge: { lines: 1, moved: null } });
  put({ scope: narrowest() });
}

// ---- The signal --------------------------------------------------------------------------------
let typedAt = 0;
let lastHop = 0;
let lastTimed = 0;
let owed = 0;
export const typed = () => { typedAt = Date.now(); };
const still = () => Date.now() - typedAt > 1500;
function hop() { lastHop = Date.now(); put((was) => ({ hops: was.hops + 1 })); }
/** At once for what is lost when its time runs out, also while you type; the rest wait for a
 *  pause in the typing. */
function call(ask: Ask) {
  const every = switches.again === "each";
  if (ask.until !== undefined && ask.until - Date.now() < 5 * min) {
    if (every || Date.now() - lastTimed > min) { lastTimed = Date.now(); hop(); }
    return;
  }
  if (Date.now() - lastHop < (every ? 1000 : 5 * min)) return;
  if (still()) return hop();
  clearInterval(owed);
  owed = window.setInterval(() => {
    if (!still()) return;
    clearInterval(owed);
    if (state.asks.some((one) => one.id === ask.id)) hop();
  }, 200);
}
/** Its chat's mark says so in every list. */
export function marked(id: string | null) {
  const chat = id === null ? undefined : get().chats[id];
  if (!chat) return;
  const mine = state.asks.filter((one) => one.chat === id);
  const now = mine.length === 0 ? "working" : mine.some((one) => one.kind !== "stopped") ? "needs" : "stuck";
  setWindow({ chats: { ...get().chats, [chat.id]: { ...chat, state: now, doing: now === "working" ? "Thinking" : "Needs you" } } });
}
let sayAt = 0;
let recent: string[] = [];
/** Said once to a screen reader; several within a moment are one sentence. */
export function add(ask: Ask) {
  put((was) => ({ asks: [...was.asks, ask] }));
  marked(ask.chat);
  if (ask.project !== get().project) return;
  call(ask);
  recent.push(ask.short);
  clearTimeout(sayAt);
  sayAt = window.setTimeout(() => {
    put({ said: recent.length > 1 ? `${recent.length} more need you` : `Needs you: ${recent[0]}` });
    recent = [];
  }, 800);
}
export function drop(id: string) {
  const chat = state.asks.find((one) => one.id === id)?.chat ?? null;
  put((was) => ({ asks: was.asks.filter((one) => one.id !== id), shows: was.shows?.ask === id ? null : was.shows }));
  marked(chat);
}
/** Nobody answered in time. */
setInterval(() => {
  const over = state.asks.filter((one) => one.until !== undefined && one.until <= Date.now());
  for (const one of over) { drop(one.id); put({ said: `${one.short}: its time ran out` }); }
}, 500);
