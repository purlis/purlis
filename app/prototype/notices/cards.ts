// PROTOTYPE (#10907), throwaway: never merged. Every ask there is to look at. Every name, host and
// file in it is made up.

export type FileChange = {
  path: string; plus: number; minus: number; lines: string[];
  /** What it changes in when a run starts, what it may do and which secrets it gets, in words. */
  says: string[];
};
/** The counts are its lines': they are never written by hand. */
const file = (path: string, lines: string[], ...says: string[]): FileChange => ({
  path, lines, says, plus: lines.filter((one) => one[0] === "+").length, minus: lines.filter((one) => one[0] === "-").length,
});
/** What cannot be taken back is never the brightest button: its `variant` is quiet. */
export type Yes = {
  says: string; working: string; done: string; variant: "grants" | "primary" | "danger" | "secondary";
  /** Asked once more, in the same place. */
  again?: string;
  /** Not offered until this was opened. */
  opens?: "changes" | "brief";
  ms: number;
  /** What it is doing after so many seconds, for a yes that takes long. */
  steps?: [number, string][];
};
/** One ask as facts, so one part draws every kind. Words in backticks are drawn as code. */
export type Ask = {
  id: string; kind: string; project: number; chat: string | null; since: number; /** It could not be read. */ lost?: boolean;
  /** Its one line: in a closed row, in a pane's floating line, for a screen reader. */
  short: string;
  /** What a yes cannot take back, or how far it goes, so its row says it too. */
  heavy?: string;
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
  /** What today's app says before such a yes: one short line each (180). */
  notes?: string[];
  /** The commit a merge, a tag or a release is about: read again at the first press and named in the question. */
  commit?: string;
  yes?: Yes;
  no?: { says: string; done: string };
  more?: string[];
  /** Its first press is refused, to be seen. */
  refuses?: string;
  signIn?: boolean;
  risk?: boolean;
  /** Runs out at (ms since 1970). */
  until?: number;
  /** Its time is over, and the answer can still be used: the chat is told to try again (189). */
  late?: boolean;
  /** The same request from so many chats. */
  same?: number;
  /** Longer than 7 rows: one row until pressed. */
  long?: boolean;
  /** The terminal shows it already: no floating line, by the decision. */
  inTerminal?: boolean;
  /** Where else it stands, and the way there. */
  go?: { says: string; act: () => void };
  /** Its first answer reads: what it asks is on a page of its own. */
  leads?: { says: string; act: () => void };
  /** Its button leads to a row of Settings. */
  settings?: boolean;
};
export type Made = Omit<Ask, "id" | "project" | "chat" | "since">;

const CI = file(
  ".github/workflows/ci.yml",
  [" jobs:", "   test:", "     runs-on: ubuntu-latest", "-    timeout-minutes: 10", "+    timeout-minutes: 20", "+    permissions:", "+      contents: read", "     steps:", "       - uses: actions/checkout@v4"],
  "May only read the repo now. Before, it had the repo's default.",
);
const RELEASE = file(
  ".github/workflows/release.yml",
  [
    " on:", "-  workflow_dispatch:", "+  push:", "+    tags:", "+      - \"v*\"", " jobs:", "   publish:", "     runs-on: ubuntu-latest", "+    environment: release", "     steps:",
    "-      - run: npm publish", "-        env:", "-          NODE_AUTH_TOKEN: ${{ secrets.NPM_TOKEN }}", "+      - run: npm ci", "+      - run: npm test", "+      - name: Publish",
    "+        run: npm publish --provenance --access public --tag ${{ github.ref_name }}", "+        env:", "+          NODE_AUTH_TOKEN: ${{ secrets.NPM_TOKEN }}", "+          NPM_CONFIG_PROVENANCE: \"true\"", "+          PUBLISH_FROM: ${{ github.ref_name }}",
  ],
  "Publishes on every `v*` tag now. Before, only when a person started it. It gets `NPM_TOKEN`, as before.",
);
/** What the lines are once somebody pushed over them. */
export const CI_MOVED = file(CI.path, [...CI.lines.slice(0, 7), "+      id-token: write", ...CI.lines.slice(7)], "May sign in elsewhere as this repo now, with an identity token.");
const BROWSERS = file(".github/workflows/accessibility-checks-on-every-supported-browser.yml", [
  " jobs:", "   check:", "     strategy:", "       matrix:", "-        browser: [chromium]", "+        browser: [chromium, firefox, webkit]", "     steps:", "       - uses: ./.github/actions/set-up-node-and-cache", "-      - run: npm run test:pages", "+      - run: npm run test:pages -- --browser ${{ matrix.browser }}",
]);
const PICTURES = file(".github/workflows/publish-storybook-and-visual-baselines.yml", [
  " jobs:", "   pictures:", "     runs-on: ubuntu-latest", "+    timeout-minutes: 30", "     steps:", "       - uses: ./.github/actions/set-up-node-and-cache", "-      - run: npm run build-storybook", "+      - run: npm run build-storybook -- --quiet",
]);
const SET_UP = file(".github/actions/set-up-node-and-cache/action.yml", [" runs:", "   using: composite", "   steps:", "     - uses: actions/setup-node@v4", "       with:", "-        node-version: 20", "+        node-version: 22", "         cache: npm"]);
const NIGHTLY = file(".github/workflows/nightly.yml", [" on:", "   schedule:", "-    - cron: \"0 3 * * *\"", "+    - cron: \"0 3 * * 1-5\"", " jobs:", "   all:", "     runs-on: ubuntu-latest"], "Runs on weekdays only. Before, every night.");
const OTHERS: FileChange[] = [
  file("src/login/session.ts", [" export function readSession(from: Storage) {", "-  return JSON.parse(from.getItem(KEY)!);", "+  const held = from.getItem(KEY);", "+  return held === null ? undefined : parse(held);", " }"]),
  file("src/login/session.test.ts", ["+test(\"a missing session is no session\", () => {", "+  expect(readSession(empty)).toBeUndefined();", "+});"]),
  file("scripts/release-notes.sh", [" set -eu", "-git log --oneline \"$1\"..HEAD", "+git log --format='- %s' \"$1\"..HEAD"]),
  file("package.json", ["-    \"report\": \"nyc report\"", "+    \"report\": \"c8 report\""]),
  file("docs/login.md", ["-The session is kept for a day.", "+The session is kept until the person signs out."]),
];
export const min = 60_000;
/** The first step sends nothing yet, so a Stop in it can say so. */
export const SENDING: [number, string][] = [[0, "Preparing"], [4, "Sending"], [14, "Waiting"]];
const pushYes = (done: string, opens?: "changes"): Yes => ({ says: "Push", working: "Pushing", done, variant: "secondary", opens, ms: 1100 });
/** Its title counts every file that goes, not only the CI files. */
const push = (to: string, files: FileChange[], more: Partial<Made> = {}, what?: string): Made => { const all = files.length + (more.others ?? OTHERS).length, q = `Push ${what ?? (all === files.length ? `${all} CI ${all === 1 ? "file" : "files"}` : `${all} files, ${files.length} for CI,`)} to \`${to}\`?`; return ({
  kind: "push", short: q.replace(/`|\?$/g, ""), q, where: "acme/web-shop", long: true, files, others: OTHERS,
  quote: "Merge main into fix-login", heavy: "No undo",
  yes: pushYes(`Pushed ${all} ${all === 1 ? "file" : "files"} to \`${to}\``, "changes"), no: { says: "Don't push", done: "Not pushed" },
  details: [["Pushes", "4be1c07d92aa"], ["On main now", "9f30b1d4c5e8"], ["Sign-in", "The one that allows CI files, for this push only"], ["Sent in all", `${files.length + (more.others ?? OTHERS).length} files, as one commit`], ["Waits until", "Tomorrow, 14:02"]],
  ...more,
}); };
const allow = (more: Partial<Yes> = {}): Yes => ({ says: "Allow once", working: "Allowing", done: "Allowed once", variant: "grants", ms: 90, ...more });

/** Every card there is to look at. The order is the picker's. */
export const CARDS: Record<string, { says: string; ask: Made }> = {
  ci6: {
    says: "CI push, 6 files, long names",
    ask: push("renovate/group-accessibility-and-build-tools", [BROWSERS, PICTURES, CI, RELEASE, NIGHTLY, SET_UP], { quote: "Group the accessibility and build tools, and run both sets of checks on every supported browser before a release" }),
  },
  ci2: { says: "CI push, 2 files", ask: push("fix-login", [CI, RELEASE]) },
  small: { says: "CI push, 2 lines in all", ask: push("fix-login", [file(".github/workflows/ci.yml", ["-    timeout-minutes: 10", "+    timeout-minutes: 20"])], { others: [], quote: "Give the tests longer", yes: pushYes("Pushed 1 file to `fix-login`") }) },
  owners: { says: "CI push, only who reviews", ask: push("new-owners", [file(".github/CODEOWNERS", ["-/services/ledger  @acme/payments", "+/services/ledger  @acme/platform", "-*  @acme/reviewers", "+*  @acme/everyone"], "Decides who reviews. Now anyone in acme may.")], { others: [], quote: "Move ledger to platform", yes: pushYes("Pushed 1 file to `new-owners`") }, "`CODEOWNERS`") },
  signin: { says: "CI push, a sign-in is missing", ask: push("fix-login", [CI, RELEASE], { signIn: true }) },
  refused: { says: "CI push, the press fails", ask: push("fix-login", [CI, RELEASE], { refuses: "GitHub refused it: `fix-login` is protected. Nothing was pushed." }) },
  slow: { says: "CI push, 20 seconds", ask: push("fix-login", [CI, RELEASE], { yes: { ...pushYes("Pushed 7 files to `fix-login`", "changes"), ms: 20_000, steps: SENDING } }) },
  permission: { says: "A command", ask: { kind: "permission", short: "Run npm test -- --coverage", q: "Run this command?", command: "npm test -- --coverage", inTerminal: true, yes: allow(), no: { says: "Deny", done: "Denied" }, more: ["Allow for this chat"] } },
  same: { says: "A command, from 3 chats", ask: { kind: "permission", short: "Run npm test", q: "Run this command?", command: "npm test", same: 3, inTerminal: true, yes: allow({ says: "Allow for all 3", done: "Allowed once, for 3 chats" }), no: { says: "Deny", done: "Denied for 3 chats" } } },
  risky: { says: "A command, high risk", ask: { kind: "permission", short: "Push to main", q: "Push to `main`, a protected branch?", command: "git push origin main", risk: true, heavy: "No undo", inTerminal: true, yes: allow({ again: "Push to `main`? There is no undo." }), no: { says: "Deny", done: "Denied" } } },
  reach: { says: "A connection, 60 seconds", ask: { kind: "reach", short: "Reach api.example.com", q: "Reach `api.example.com`?", facts: [{ says: "Allow lasts for this chat." }], until: min, yes: allow({ says: "Allow for this chat", done: "Allowed for this chat", ms: 120 }), no: { says: "Deny", done: "Kept blocked" }, more: ["Allow for this task and its children", "Allow for you, on this machine", "Allow for everyone in this project"] } },
  run: {
    says: "A run with a secret, long",
    ask: {
      kind: "run", short: "Let curl use API_KEY", q: "Let curl use `API_KEY`?", until: 65_000, heavy: "Not the usual curl",
      facts: [{ says: "From vault team, for `api.example.com`." }, { says: "Not the usual curl: `./bin/curl`", warn: true }],
      command: "curl --fail --silent --show-error --max-time 30 --retry 3 -H \"Authorization: Bearer $API_KEY\" -H \"Content-Type: application/json\" -X POST https://api.example.com/v2/projects/web-shop/releases --data '{\"tag\":\"v2.4.0\",\"notes\":\"Login keeps its session\",\"draft\":false}'",
      yes: allow({ again: "Give `API_KEY` to `./bin/curl`? It can read the key.", ms: 150 }), no: { says: "Don't allow", done: "Not allowed" }, details: [["Folder", "web-shop/"], ["Vault", "team, on this machine"]],
      notes: ["It gets API_KEY in its environment", "This chat can reach api.example.com and nothing else", "It can leave the value where this chat reads it"],
    },
  },
  question: { says: "A question with choices", ask: { kind: "question", short: "Which rounding is right?", q: "Which rounding is right?", words: "The two invoices round differently. The old one rounds half to even, the new one half up.", choices: ["Half to even", "Half up"] } },
  keep: { says: "A question about time", ask: { kind: "question", short: "How long is a basket kept?", q: "How long is a basket kept?", words: "After a reload the basket is there again. I can't tell from the ticket for how long it should be.", choices: ["30 days", "Until sign-out"] } },
  banner: { says: "A question about words", ask: { kind: "question", short: "Say it in a banner or a dialog?", q: "Say it in a banner or a dialog?", words: "Two people can hold the same parcel. The second one has to be told.", choices: ["Banner", "Dialog"] } },
  name: { says: "A question about a name", ask: { kind: "question", short: "What is the new column called?", q: "What is the new column called?", words: "The old one is still read by two jobs, so both names stay for a week.", choices: ["settled_at", "paid_at"] } },
  secret: { says: "A secret to type in", ask: { kind: "secret", short: "Give the shop's API key", q: "Give the shop's API key", facts: [{ says: "Only curl to api.example.com gets it. The chat never sees it." }], notes: ["Not declared by this persona"], until: 12 * min, no: { says: "Don't give it", done: "Not given" } } },
  login: { says: "A login", ask: { kind: "login", short: "Log in to shop.example.com", q: "Log in to `shop.example.com` as bot?", facts: [{ says: "With its password from vault team." }, { says: "First time on this site.", warn: true }], until: 12 * min, yes: allow({ working: "Logging in", done: "Logged in once", ms: 900 }), no: { says: "Don't allow", done: "Not logged in" }, details: [["Address", "https://shop.example.com/admin/login"]] , more: ["Allow for this task and its children"] } },
  merge: {
    says: "A merge",
    ask: {
      kind: "merge", commit: "4be1c07", short: "Merge #482 into main", q: "Merge #482 into `main`?", where: "acme/web-shop", long: true, heavy: "No undo", others: [CI, ...OTHERS],
      facts: [{ says: "Required checks passed at 14:02." }, { says: "Failed, not required: lint", warn: true }],
      quote: "Fix the login page", yes: { says: "Merge", working: "Merging", done: "Merged #482 into main", variant: "secondary", again: "Merge #482 at `4be1c07` into `main`? There is no undo.", ms: 1400 }, no: { says: "Don't merge", done: "Not merged" },
      details: [["Head", "4be1c07d92aa"], ["Lock", "The repo's rule, as when you were asked"], ["Opened by", "sam"]],
    },
  },
  tag: { says: "A tag", ask: { kind: "tag", commit: "4be1c07", short: "Tag v2.4.0", q: "Tag `v2.4.0`?", where: "acme/web-shop", heavy: "No undo", yes: { says: "Tag", working: "Tagging", done: "Tagged v2.4.0", variant: "secondary", again: "Tag `4be1c07` as v2.4.0? release.yml publishes then.", ms: 900 }, no: { says: "Don't tag", done: "Not tagged" }, details: [["Commit", "4be1c07d92aa"], ["Its words", "Login keeps its session"]] } },
  release: { says: "A release", ask: { kind: "release", commit: "4be1c07", short: "Publish release v2.4.0", q: "Publish release `v2.4.0`?", where: "acme/web-shop", heavy: "No undo", quote: "Login keeps its session. A missing session is no session.", yes: { says: "Publish", working: "Publishing", done: "Published v2.4.0", variant: "secondary", again: "Publish v2.4.0, at `4be1c07`? A mail that went out does not come back.", ms: 900 }, no: { says: "Don't publish", done: "Not published" }, details: [["Tag", "v2.4.0"]] } },
  policy: {
    says: "A policy, 9 looser rules",
    ask: {
      kind: "policy", short: "Loosen 9 rules on this machine", q: "Loosen 9 rules on this machine?", long: true, heavy: "Every chat here", facts: [{ says: "For every chat of this project." }],
      rules: [["Merges", "no longer wait for you"], ["Pushes to main", "allowed"], ["Ports", "every port, not only 3000"], ["Hosts", "every host"], ["Sandbox", "off for devops"], ["Secrets", "handed out without asking"], ["Tasks", "any persona, no yes needed"], ["Deleting files", "allowed outside git"], ["Budget", "no limit"]],
      yes: { says: "Accept", working: "Accepting", done: "9 rules loosened", variant: "secondary", again: "Loosen all 9? Chats stop asking you about them.", ms: 200 }, no: { says: "Not now", done: "The rules stay as they are" }, details: [["Commit", "a81f0c2e77d1"]],
    },
  },
  dispatch: {
    says: "A task, its brief 42 lines",
    ask: {
      kind: "dispatch", short: "Start a task as reviewer", q: "Start a task as reviewer?", where: "On this Mac", facts: [{ says: "It gets reviewer's tools and access." }], notes: ["It works in storefront, on a branch of its own", "The chat that asked can send it more, and read what it says"],
      brief: Array.from({ length: 42 }, (_, at) => ["Read the change on fix-login against main.", "Look at the session code first: what happens when the store is empty?", "Run the tests. Say which ones you ran and what they answered.", "Do not change any file. Report what you found, worst first.", "", "What I already checked:", "The types hold, and the page opens in both browsers."][at % 7]),
      yes: { says: "Approve", working: "Starting", done: "Started a task as reviewer", variant: "primary", opens: "brief", ms: 700 }, no: { says: "Refuse", done: "Refused" }, details: [["Task name", "review-fix-login"], ["Profile", "The project's"]],
    },
  },
  stopped: { says: "A chat that stopped", ask: { kind: "stopped", short: "This chat's session host stopped", q: "This chat's session host stopped", facts: [{ says: "The turn it was in is lost. All before it is kept." }], yes: { says: "Resume", working: "Starting", done: "Resuming it", variant: "secondary", ms: 1200 }, no: { says: "Dismiss", done: "Dismissed" } } },
  save: { says: "A save that is blocked", ask: { kind: "save", short: "Saving lantern is blocked", q: "Saving lantern is blocked", facts: [{ says: "GitHub refused the push. Your changes are kept on this machine." }], yes: { says: "Save again", working: "Saving", done: "Saved the project", variant: "secondary", ms: 1400 } } },
  runner: { says: "A runner that is gone", ask: { kind: "runner", short: "No chat can start on runner-2", q: "No chat can start on runner-2", settings: true, facts: [{ says: "It has not answered since 11:20, and this project's chats run there." }], yes: { says: "Open its setting", working: "Opening", done: "", variant: "secondary", ms: 0 } } },
};
