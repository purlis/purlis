// PROTOTYPE (#10888), throwaway: never merged. Everything here is invented: no real project,
// chat, repo or person.
import type {
  AlertRow, ChatDoing, ChatNoticed, DispatchRow, FinishedTask, InboxUpdate_Serialize, LaidNode,
  LaidOut, LaidTab, Moved, Offered, OpenChat, Panels, Shown, VaultSummary, WorkRow,
} from "../src/bindings";

/** How much there is of everything, by scene (`scenes.ts`). */
export type Size = { projects: number; workspaces: number; roots: number; deep: boolean; noise: boolean; panes: 1 | 3 };

const HOUR = 3_600_000;
const now = Date.now();
/** `hours` ago in ms. */
const ago = (hours: number) => now - hours * HOUR;
const iso = (hours: number) => new Date(ago(hours)).toISOString();
/** A fixed pick from `list`, so every run draws the same window. */
const pick = <T,>(list: readonly T[], at: number): T => list[((at % list.length) + list.length) % list.length];

export const PROJECTS = [
  "lantern", "tidepool", "marmalade", "quarry-tools", "fernhill",
  "the-very-long-named-interplanetary-parcel-tracker", "saltbox",
  "ember-notes", "hollow-creek", "juniper", "kettle-works", "northwind-maps", "orchard", "pebble", "wicker",
];
export const WORKSPACES = [
  "checkout-flow", "search-rewrite", "mobile-onboarding",
  "billing-and-invoices-migration-to-the-new-ledger", "docs-site", "infra", "design-refresh", "support-tools",
];
export const PERSONAS = ["steward", "builder", "reviewer", "devops", "writer", "analyst", "accessibility-specialist"];
/** The project itself, outside every workspace: a place like one, and never in the list of them. */
export const ROOT = "Project root";
export const COLOURS = ["blue", null, "green", "orange", null, "purple", null, "pink"];
export const REPOS = ["storefront", "ledger-service", "parcel-api", "design-kit"];

export const rootOf = (project: number) => `/work/${PROJECTS[project]}`;

const ROOT_NAMES = [
  "Make the basket survive a reload", "Move the search index to the new shards without downtime",
  "First-run screens for people who arrive from an invitation link and have no account yet",
  "Fix the rounding on split invoices", "Nightly rebuild is slow", "Plan the spring release",
  "Address form", "Why does the parcel map flicker when two people drag it at the same time?",
  "Retire the old webhook", "Tidy the empty states", "Quarterly numbers", "Look into the queue backlog",
];
const TASK_NAMES = [
  "Write the failing test first", "Audit every call site of the old formatter", "Review the storefront change",
  "Draft the migration notes for people who run their own copy", "Measure the cold start", "Rename the column",
  "Check the keyboard order on the payment step", "Find who still reads the legacy table",
  "Port the last eleven fixtures", "Compare three date pickers", "Update the runbook", "Reproduce on a slow network",
];
const DEEP_NAMES = [
  "List the call sites", "Run the suite on the older runtime", "Read the vendor's changelog since March",
  "Second reading of the ledger diff", "Take the before and after pictures", "Bisect the slow commit",
];
/** What a repeated name becomes: another act on another thing, so that two chats never begin alike. */
const VERBS = ["Trace", "Split", "Document", "Speed up", "Simplify", "Test", "Sketch", "Replace", "Join", "Time", "Unify", "Describe", "Shorten", "Harden", "Count", "Explain", "Sort"];
const THINGS = ["the login redirects", "the price rules", "the export job", "the address parser", "the print layout", "the tax table", "the image cache", "the refund emails", "the shipping zones", "the coupon codes", "the stock counter", "the search filters", "the parcel labels", "the webhook retries", "the audit log", "the date formats", "the error pages", "the help texts", "the seed data"];
const HARNESS = ["Claude Code", "Codex", "opencode"];

/** One invented chat: the core's own row, and where it is in its workspace. */
type Made = { chat: OpenChat; workspace: string; depth: number };

const ID = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/** A chat's id in the form the core mints (26 characters). */
export const idOf = (project: number, session: number) =>
  `01KINVENTED${ID[project]}${String(session).padStart(14, "0")}`;

function made(project: number, size: Size): Made[] {
  const out: Made[] = [];
  let session = 0;
  const named = new Map<string, number>();
  let again = 0;
  const add = (workspace: string, plain: string, depth: number, from: Made | null): Made => {
    session += 1;
    // No two have one name: an ask says whose it is by it.
    const had = named.get(plain) ?? 0;
    named.set(plain, had + 1);
    const name = had === 0 ? plain : `${VERBS[again % VERBS.length]} ${THINGS[(again * 7 + Math.floor(again / VERBS.length)) % THINGS.length]}`;
    if (had > 0) again += 1;
    const persona = pick(PERSONAS, session * 5 + depth);
    const one: Made = {
      workspace,
      depth,
      chat: {
        session, id: idOf(project, session), name, cwd: `${rootOf(project)}/workspaces/${workspace}`,
        harness: pick(HARNESS, session % 7 === 0 ? 1 : session % 11 === 0 ? 2 : 0),
        in_front: session === 1, resumed: null, fresh: null, guessed: null, profile: null, persona,
        unreported: null, card: null, pinned: false, label: null, workspace,
        sandbox: session % 9 === 0 ? "partial" : null,
        from: from === null ? null : {
          name: from.chat.name, workspace, chat: from.chat.session, task: true, tab: false,
          reported: session % 6 === 0, unreported: false, outcome: session % 6 === 0 ? "done" : null,
        },
      } as OpenChat,
    };
    out.push(one);
    return one;
  };
  const workspaces = project === 0 ? size.workspaces : Math.min(3, size.workspaces);
  const roots = project === 0 ? size.roots : Math.min(2, size.roots);
  for (let w = 0; w < workspaces; w++)
    for (let r = 0; r < roots; r++) {
      const root = add(WORKSPACES[w], pick(ROOT_NAMES, w * 5 + r + project * 3), 0, null);
      const tasks = size.deep ? [3, 1, 4, 0, 2][(w + r) % 5] : r === 0 ? 1 : 0;
      for (let t = 0; t < tasks; t++) {
        const task = add(WORKSPACES[w], pick(TASK_NAMES, w * 7 + r * 3 + t), 1, root);
        if (!size.deep) continue;
        for (let d = 0; d < [2, 0, 1][(t + w) % 3]; d++) {
          const sub = add(WORKSPACES[w], pick(DEEP_NAMES, w + r + t + d), 2, task);
          if ((w + d) % 2 === 0) add(WORKSPACES[w], pick(DEEP_NAMES, w + r + t + d + 3), 3, sub);
        }
      }
    }
  return out;
}

const cache = new Map<string, Made[]>();
export function chatsOf(project: number, size: Size): Made[] {
  const key = `${project}:${JSON.stringify(size)}`;
  const had = cache.get(key) ?? made(project, size);
  cache.set(key, had);
  return had;
}

/** Which chats of the front project ask, wait or failed: by session, fixed. */
const asksOf = (session: number, size: Size, project: number) =>
  project === 0 ? (size.noise ? session % 8 === 2 : session === 2) : size.noise && project % 3 === 1 && session % 17 === 2 * project;
const failedOf = (session: number, size: Size, project: number) => size.noise && project % 3 !== 2 && session % 13 === 5;

export function statesOf(project: number, size: Size): Moved[] {
  const all = chatsOf(project, size);
  const queue = all.filter((one) => asksOf(one.chat.session, size, project)).map((one) => one.chat.session);
  return all.map(({ chat }, at) => {
    const s = chat.session;
    const failed = failedOf(s, size, project);
    const asks = asksOf(s, size, project);
    const running = !asks && !failed && s % 3 !== 0;
    return {
      plane: rootOf(project), session: s, state: running ? "running" : "waiting",
      needs_you: asks || failed, asking: asks, queue, moved_at: ago((s % 40) / 10), sequence: at + 1,
      reports: [], refusals: size.noise && s % 41 === 0 ? ["A file outside the project was not written"] : [],
      children: s % 10 === 1 && running ? [{ agent: "helper-1", state: "running" }, { agent: "helper-2", state: "running" }] : [],
      needs: failed
        ? [{ kind: "task_failed" as const, id: `t${s}`, chat: null, task: pick(TASK_NAMES, s), how: "failed" as const, why: "The suite could not start: its database never answered." }]
        : null,
      stopped: null,
      own_work: !running && s % 12 === 0 ? { helpers: 1, workflows: 0, monitors: 1, shells: 0 } : null,
    } satisfies Moved;
  });
}

export function doingsOf(project: number, size: Size): ChatDoing[] {
  const kinds = ["thinking", "command", "editing", "reading", "searching", "helper", "tool"];
  return statesOf(project, size).filter((one) => one.state === "running").map((one) => {
    const kind = pick(kinds, one.session);
    const name = kind === "command" ? "npm" : kind === "editing" ? "basket.ts" : null;
    return { plane: one.plane, session: one.session, sequence: 1, doing: { kind, name, count: 1 + (one.session % 4), over: false } };
  });
}

/** Each top chat a tab on its workspace's strip; the first tab split in three when asked. */
export function layoutOf(project: number, size: Size): LaidOut {
  const roots = chatsOf(project, size).filter((one) => one.depth === 0);
  const seen = new Set<string>();
  const chat = (session: number): LaidNode => ({ kind: "chat", chat: session });
  const tabs = roots.map((one, at): LaidTab => {
    const front = !seen.has(one.workspace);
    seen.add(one.workspace);
    const tasks = chatsOf(project, size).filter((task) => task.workspace === one.workspace && task.depth === 1);
    const split = at === 0 && project === 0 && size.panes === 3 && tasks.length > 1;
    return {
      workspace: one.workspace, pinned: at === 1, window: 0, front, focused: "",
      tree: split
        ? {
            kind: "split", direction: "row", share: 550, a: chat(one.chat.session),
            b: { kind: "split", direction: "column", share: 500, a: chat(tasks[0].chat.session), b: chat(tasks[1].chat.session) },
          }
        : chat(one.chat.session),
    };
  });
  return { strip: WORKSPACES[0], tabs };
}

const YES_NO: Offered[] = [
  { id: "allow", label: "Allow once", allows: true },
  { id: "always", label: "Always allow in this project", allows: true, scope: "project" },
  { id: "deny", label: "Deny", allows: false },
];

/** What waits on the person: a mix of the sources the window draws differently. */
export function asksWaiting(project: number, size: Size): Shown[] {
  const all = chatsOf(project, size);
  const name = (session: number | null | undefined) => all.find((one) => one.chat.session === session);
  return all.filter((one) => asksOf(one.chat.session, size, project)).map(({ chat }, at): Shown => {
    const chain: string[] = [];
    for (let one = name(chat.session); one; one = name(one.chat.from?.chat)) chain.unshift(one.chat.name);
    const base = { session: chat.session, ask: `ask:${chat.session}`, chain, since: ago(0.05 + at * 0.4), options: [] as Offered[] };
    switch (at % 6) {
      case 0:
        return { ...base, source: "permission", says: "Run: npm run migrate -- --target=staging", options: YES_NO, answer: { via: "hook" } };
      case 1:
        return { ...base, source: "question", says: "Should the basket be kept per device, or follow the person when they sign in somewhere else?", answer: { via: "in-its-pane" }, last_message: "I found two places that decide this today, and they disagree. Per device is simpler and needs no change on the server. Following the person means one more table." };
      case 2:
        return { ...base, source: "permission", says: "Delete 214 files under build/old-pictures", options: YES_NO, answer: { via: "hook" }, risk: { class: "delete", why: "This removes files that are not in git.", confirm: "Delete 214 files" } };
      case 3:
        return { ...base, source: "task-question", says: "The two invoices round differently. Which one is right?", answer: { via: "task-question", why: "passed-on", from: chain[0], note: null } };
      case 4:
        return { ...base, source: "permission", says: "Edit: services/ledger/src/rounding/half-even-with-carry-for-split-invoices.ts", options: YES_NO, answer: { via: "hook" } };
      default:
        return { ...base, source: "question", says: "Ready to merge when you are. Shall I also delete the branch?", answer: { via: "in-its-pane" } };
    }
  });
}

export function updatesOf(project: number, size: Size): InboxUpdate_Serialize[] {
  const kinds: [InboxUpdate_Serialize["kind"], string][] = [
    ["task-done", "Finished: the failing test is written, and it fails for the right reason."],
    ["turn-finished", "Finished its turn"],
    ["task-failed", "Failed: the suite could not start, its database never answered."],
    ["report-sent", "Reported back: eleven fixtures ported, one left with a note."],
    ["resumed", "Resumed where it was"],
    ["merge-to-check", "Merged while you were away. Check the release note."],
    ["refused-away", "Was refused a write outside the project while you were away"],
    ["stuck", "Has said nothing for 40 minutes"],
  ];
  const all = chatsOf(project, size);
  // A project just opened has no chat, so nothing has happened in it.
  if (all.length === 0) return [];
  return Array.from({ length: size.noise ? 46 : 3 }, (_, at) => {
    const one = pick(all, at * 3 + 1);
    const [kind, says] = pick(kinds, at);
    return { key: `u${at}`, kind, at: ago(0.2 + at * 0.9), session: one.chat.session, chain: [one.chat.name], says, read: at > (size.noise ? 14 : 0) };
  });
}

export function noticedOf(project: number, size: Size): ChatNoticed[] {
  if (!size.noise || project !== 0) return [];
  return chatsOf(project, size).filter((one) => one.chat.session % 7 === 1).map(({ chat }, at): ChatNoticed => ({
    plane: rootOf(project), session: chat.session,
    stuck: at % 4 === 1 ? "It has said nothing for 42 minutes, and its last command is still running." : null,
    left_work: null,
    mode: at % 4 === 0 ? { set: "Ask first", reported: "Accept edits", harness: chat.harness } : null,
    sign_in: at % 4 === 2 ? [{ host: "forge.example.com", ended: true }] : [],
    unlocked: [], lock_unread: [], undeclared: null,
    memory_ended: at % 4 === 3 ? { total: "12 GB", process: { program: "node", used: "6.1 GB", chat_used: "7.4 GB", share: "8 GB", chats: 14 }, times: 2 } : null,
    disk_full: null,
  }));
}

export function alertsOf(size: Size): AlertRow[] {
  const all: AlertRow[] = [
    { severity: "warn", subject: "Git identity", detail: "This project's commits have no email address, so the forge can't tell whose they are.", workspaces: [], way: { kind: "fix", id: "git-identity" }, since: ago(30) },
    { severity: "fail", subject: "Saving", detail: "The project could not be saved: the forge refused the push. Your changes are kept on this machine.", workspaces: ["infra"], way: { kind: "saving" }, since: ago(5) },
    { severity: "warn", subject: "Sandbox", detail: "Two hosts the project asks for are not allowed yet, so installs may fail.", workspaces: [], way: { kind: "settings", group: "project.sandbox", setting: null }, since: ago(50) },
    { severity: "warn", subject: "Memory", detail: "Memory of the workspace billing-and-invoices-migration-to-the-new-ledger is long: 412 notes. Chats read less of it each time.", workspaces: [WORKSPACES[3]], way: { kind: "fix", id: "memory-optimize" }, since: ago(90) },
    { severity: "warn", subject: "Skills", detail: "Nine skills are not linked into chats started from a terminal.", workspaces: [], way: { kind: "fix", id: "project-skills" }, since: ago(200) },
  ];
  return size.noise ? all : [];
}

export const MEMORIES = [...TASK_NAMES, ...ROOT_NAMES];
type Row = [key: string, text: string, note: string, runs: string | null];
const list = (key: string, title: string, mark: string, rows: Row[]) => ({
  key, title, order: 10, mark, from: null, about: null,
  blocks: [{
    kind: "list" as const, empty: { headline: "Nothing kept yet", body: null, offer: null },
    rows: rows.map(([row, text, note, runs]) => ({ key: row, text, note, mark, tone: row === "steward" ? "default" : "plain", detail: null, runs, actions: [] })),
  }],
});

export function panelsOf(project: number, workspace: string, size: Size): Panels {
  const todo = (title: string, at: number) => ({ slug: `todo-${at}`, title, stamp: iso(at * 20).slice(0, 10) });
  const n = size.noise ? 3 : 1;
  const titles = [...TASK_NAMES, ...ROOT_NAMES];
  return {
    workspace, repos: REPOS, paths: Object.fromEntries(REPOS.map((repo) => [repo, `${rootOf(project)}/workspaces/${workspace}/${repo}`])),
    absent: [], refused: [],
    todos: titles.slice(0, 6 * n).map(todo), done_todos: titles.slice(18, 18 + 2 * n).map(todo), todos_refused: null,
    personas: PERSONAS, persona: "steward",
    sessions: titles.slice(0, 7 * n).map((title, at) => ({
      path: `sessions/${at}.md`, title, when: iso(at * 9), persona: pick(PERSONAS, at), harness: "Claude Code", resumable: at % 2 === 0,
    })),
    contributed: [
      list("charter/memory", "Memory", "note", MEMORIES.slice(0, 7 * n).map((text, at): Row => [`memory:${at}`, text, iso(at * 30).slice(0, 10), `memory.open:workspace/${workspace}/m${at}`])),
      list("charter/todos", "Todos", "todo", [
        ...titles.slice(0, 6 * n).map((text, at): Row => [`todo-${at}`, text, iso(at * 20).slice(0, 10), null]),
        ...titles.slice(18, 18 + 2 * n).map((text, at): Row => [`done/done-${at}`, text, iso(400 + at * 20).slice(0, 10), null]),
      ]),
      list("charter/sessions", "Sessions", "note", titles.slice(0, 7 * n).map((text, at): Row => [`sessions/${at}.md`, text, iso(at * 9).slice(0, 16).replace("T", " "), null])),
      list("charter/personas", "Personas", "persona", PERSONAS.map((name, at): Row => [name, name, `${at + 1} memories`, `persona.show:${name}`])),
    ],
  };
}

export const vaults: VaultSummary[] = [
  { name: "forge", provider: "keychain", count: 4, health: { ok: true, detail: "" }, reads_on_open: true },
  { name: "staging-databases", provider: "1password", count: 12, health: { ok: true, detail: "" }, reads_on_open: false },
  { name: "parcel-carriers", provider: "1password", count: null, health: { ok: false, detail: "The 1Password app is locked." }, reads_on_open: false },
];

export function finishedOf(project: number, size: Size): FinishedTask[] {
  if (project !== 0) return [];
  return chatsOf(project, size).filter((one) => one.depth === 0).flatMap(({ chat }, at) =>
    Array.from({ length: size.noise ? 1 + (at % 3) : at === 0 ? 1 : 0 }, (_, n): FinishedTask => {
      const how = pick(["done", "done", "failed", "cancelled"] as const, at + n);
      return {
        id: `f${chat.session}-${n}`, asker: chat.session, name: pick(TASK_NAMES, at + n + 4), chat: 900 + at * 3 + n, chat_id: null,
        persona: pick(PERSONAS, at + n), how, outcome: how, folds: true, report: "Done. Two files changed, and the suite is green.",
        changed: "2 files", ended: iso(1 + n), place: chat.workspace ?? "", branch: null, reopens: true, not_reopened: null, did_not_start: false, attempts: 0, waits: null,
      };
    }));
}

export function dispatchesOf(project: number, size: Size): DispatchRow[] {
  return chatsOf(project, size).filter((one) => one.depth > 0).map(({ chat, workspace }, at): DispatchRow => ({
    id: `d${chat.session}`, mode: "task", persona: chat.persona, task: chat.name, asker: chat.from?.name ?? "", asker_key: `${chat.from?.chat}`,
    asker_persona: "steward", by_person: false, place: workspace, folder: null, outcome: at % 4 === 0 ? "done" : "running", started: iso(at / 3),
    ended: at % 4 === 0 ? iso(at / 6) : null, duration: `${3 + at} min`, needed_you: at % 5, messages: at % 9, cost: "$0.42", tokens: "182k", brief: "Do the one thing the title says, and report once.",
    report: at % 4 === 0 ? "Done, and checked twice." : null, changed: null, open_session: chat.session, session_record: null, worktree: null,
  }));
}

export function workRows(): WorkRow[] {
  return [...ROOT_NAMES, ...TASK_NAMES].map((title, at): WorkRow => ({
    key: `github:forge.example.com/lantern/storefront#${200 + at}`, title, state: at % 5 === 4 ? "closed" : "open", kind: at % 7 === 0 ? "epic" : "issue", forge: "github",
    repo: "github:forge.example.com/lantern/storefront", visibility: "private", labels: at % 2 ? ["bug", "needs-design"] : [], milestone: null, assignees: [],
    updated_at: iso(at * 11), url: "https://forge.example.com", linked: false, chats: [], may: { body: true, labels: true, milestone: true },
  }));
}

/** What a pane's terminal shows: an invented harness screen, coloured as one is. */
/** The last line of a screen says what the chat's state says. */
const ENDS: Record<string, (...ink: string[]) => string> = {
  running: (d, z, y) => `${y}✻ Working… ${d}(1m 12s · 4.1k tokens)${z}`,
  waiting: (_d, z, _y, _r, g) => `${g}●${z} I gave the reading to another chat. I go on when its answer is here.`,
  idle: (_d, z, _y, _r, g) => `${g}●${z} I have stopped here, before the suite. Say when to go on.`,
  failed: (_d, z, _y, r) => `${r}✗ The session ended in the middle of a turn.${z}`,
  stuck: (d, z, y) => `${y}✻ Working… ${d}(48m · nothing new for 31m)${z}`,
  "cant-tell": (d, z) => `${d}No word from this session for 12 min.${z}`,
  hibernated: (d, z) => `${d}Asleep. Write to it, and it goes on.${z}`,
};
export function screenOf(name: string, state: string, asks = ""): string {
  const b = "\x1b[1m", d = "\x1b[2m", z = "\x1b[0m", g = "\x1b[32m", c = "\x1b[36m", y = "\x1b[33m", r = "\x1b[31m";
  return [
    `${d}> ${z}${b}${name}${z}`, "",
    `${g}●${z} I'll start with the place that decides it, then write the test.`, "",
    `${g}●${z} ${b}Read${z}(src/basket/keep.ts)`, `  ${d}└ 214 lines${z}`, "",
    `${g}●${z} ${b}Edit${z}(src/basket/keep.ts)`,
    `  ${d}└ 9 added, 3 removed${z}`,
    `     ${d}41${z}   const kept = read(device);`,
    `     ${d}42${z} ${r}-  if (!kept) return empty();${z}`,
    `     ${d}42${z} ${g}+  if (kept === undefined) return empty();${z}`,
    `     ${d}43${z} ${g}+  if (kept.version < VERSION) return moved(kept);${z}`, "",
    `${g}●${z} ${b}Bash${z}(npm test -- basket)`,
    `  ${d}└${z} ${g}✓${z} 38 passed  ${r}✗${z} 1 failed`,
    `     ${r}keeps a basket across a reload${z}: expected 3 items, got 0`, "",
    `${g}●${z} It fails for the right reason: the reload reads the old key. Next I'll move the read behind the version check and run the suite again.`, "",
    asks ? `${c}? ${asks}${z}` : ENDS[state]?.(d, z, y, r, g) ?? (state === "needs" ? ENDS.failed(d, z, y, r, g) : undefined) ?? `${g}●${z} Done. ${g}39 passed${z}, nothing else changed.`,
    "", `${d}────────────────────────────────────────────────${z}`, "> ",
  ].join("\r\n");
}
