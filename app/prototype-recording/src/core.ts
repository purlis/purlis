// PROTOTYPE for #10723. A stand-in core holding invented data, after `projectSwitch.testkit.tsx`.
import { mockIPC } from "@tauri-apps/api/mocks";
import { PROJECT_READY } from "../../src/bindings";
import { aTabForEachChat } from "../../src/laidOut.testkit";
import { BUILT_IN, DEFAULT_THEME } from "../../src/theme/theme";
import { MARK } from "./markers";

const ROOT = `/home/dev/${MARK.project}`;
export const asked: string[] = [];
/** Why the next act that makes something is refused, once; and which command that was. */
export const refuse: { next?: string; by?: string } = {};
const listening = new Map<string, number[]>();
const run = (id: number, payload: unknown) =>
  (window as any).__TAURI_INTERNALS__.runCallback(id, payload);
export const say = (event: string, payload: unknown = null) => {
  for (const one of listening.get(event) ?? []) run(one, { event, id: 1, payload });
};

/** What a terminal shows, sent as the core sends it: bytes through a channel. */
const views = new Map<number, { channel: number; next: number }>();
export const watched = views;
export function write(session: number, text: string) {
  const view = views.get(session);
  if (view === undefined) return;
  run(view.channel, { index: view.next++, message: new TextEncoder().encode(text).buffer });
}

const START = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      approval: null,
    },
  ],
  refused: [],
  personas: [MARK.persona, "steward"],
  persona: MARK.persona,
  persona_profiles: {},
  ignore_fix: null,
  declares_none: true,
};
const FOUND = {
  harnesses: [
    { name: "claude", title: "Claude Code", installed: true, signed_in: true },
    { name: "codex", title: "Codex", installed: true, signed_in: false },
  ],
  forges: [{ cli: "gh", forge: "github", title: "GitHub", installed: true, signed_in: false }],
  templates: [
    { id: "go", title: "Go", summary: "A Go module." },
    { id: "rust", title: "Rust", summary: "A Cargo crate or workspace." },
  ],
};

export function core({ scene, chats: count }: { scene: "setup" | "project"; chats: number }) {
  const names = [MARK.workspace, "billing", "docs"];
  const make = (n: number) => ({
    session: n,
    id: `${ROOT}#${n}`,
    name: `${MARK.chat} ${n}`,
    cwd: `${ROOT}/workspaces/${names[(n - 1) % 3]}`,
    harness: "claude",
    in_front: n === 1,
    resumed: null,
    fresh: null,
    profile: null,
    persona: MARK.persona,
    unreported: null,
    card: null,
    guessed: null,
    pinned: false,
    label: n % 2 === 1 ? `${MARK.label} fix the invoice totals ${n}` : null,
    from: null,
  });
  const chats = Array.from({ length: count }, (_, at) => make(at + 1));
  let opened = scene === "project";
  const ready = (plane: string) =>
    say(PROJECT_READY, {
      plane,
      outcome: { kind: "ready", back: chats.length, wanted: chats.length },
    });
  const file = (which: string) => ({
    which,
    file: which === "shared" ? "charter.toml" : "charter.local.toml",
    exists: which === "shared",
    text: "",
    refusals: [],
    parsed: true,
    fields: [],
  });
  const theme = { theme: DEFAULT_THEME, complaints: [], follows_system: false };
  const answers: Record<string, (given: Record<string, any>) => unknown> = {
    plane_at_launch: () => ({ plane: null, from: null, why: null }),
    planes_to_restore: () => ({
      windows: opened ? [{ planes: [ROOT], active: 0 }] : [],
      dropped: [],
      gone: [],
    }),
    recent_planes: () => ({ planes: [], dropped: [], forgetful: null }),
    onboarding_progress: () => ({
      step: "welcome",
      door: null,
      signing_in: false,
      git_missing: false,
      made: null,
      finished_once: true,
    }),
    git_presence: () => ({ kind: "present" }),
    first_run_found: () => FOUND,
    template_that_fits: () => "rust",
    open_repo: () => {
      opened = true;
      return {
        plane: ROOT,
        workspace: names[0],
        ask: null,
        cwd: `${ROOT}/workspaces/${names[0]}`,
      };
    },
    open_plane: (given) => {
      setTimeout(() => ready(given.path));
      return { plane: given.path, ask: null };
    },
    plane_sidebar: () => ({
      root: ROOT,
      workspaces: names.map((name) => ({
        name,
        path: `${ROOT}/workspaces/${name}`,
        vision: `${MARK.vision} ship it`,
        todos: [`${MARK.todo} one thing`, "another"],
        colour: null,
        live: false,
        chats: chats.filter((one) => one.cwd.endsWith(`/${name}`)),
      })),
      personas: [MARK.persona, "steward"],
      persona: MARK.persona,
      unfiled: [],
    }),
    workspace_panels: (given) => ({
      workspace: given.workspace,
      repos: [MARK.repo],
      paths: { [MARK.repo]: `${ROOT}/workspaces/${given.workspace}/${MARK.repo}` },
      absent: [],
      refused: [],
      todos: [`${MARK.todo} one thing`],
      todos_refused: null,
      personas: [MARK.persona],
      persona: MARK.persona,
    }),
    workspace_repos: (given) => ({ workspace: given.workspace, repos: [], cache_refused: null }),
    worktree_list: () => [
      {
        piece: MARK.branch,
        path: `${ROOT}/.worktrees/${MARK.branch}`,
        branch: MARK.branch,
        name: MARK.branch,
        wired: true,
        stale: false,
      },
    ],
    branch_ahead_behind: () => ({ ahead: 1, behind: 0, base: "main" }),
    branch_tree: (given) => ({
      entries:
        given.folder === ""
          ? [{ name: `${MARK.file}.md`, kind: "file", ignored: false, refused: null }]
          : [],
      more: 0,
    }),
    branch_status: () => ({ changes: [], folders: [], more: 0, base: "main" }),
    piece_file: () => ({ kind: "text", text: `# ${MARK.diff}\n\nnotes\n` }),
    opened_chats: () => (opened ? chats : []),
    reopened_layout: () => aTabForEachChat(chats, (session) => names[(session - 1) % 3]),
    start_details: () => [],
    start_options: () => START,
    start_options_first: () => START,
    start_chat: () => {
      const one = make(chats.length + 1);
      chats.push(one);
      return { session: one.session };
    },
    chat_states: () => [],
    chats_that_would_not_start: () => [],
    extensions_on: () => [],
    theme_in_force: (given) =>
      given.pick && Object.hasOwn(BUILT_IN, given.pick)
        ? { ...theme, theme: BUILT_IN[given.pick] }
        : theme,
    asks_waiting: (given) => ({
      plane: given.plane,
      asks: chats
        .filter((one) => one.session % 4 === 0)
        .map((one) => ({
          session: one.session,
          ask: `question:${one.session}`,
          says: `${MARK.ask} may I delete the old invoices?`,
          options: [],
          source: "question",
          chain: [one.name],
          answer: { via: "in-its-pane" },
        })),
    }),
    watch_session: (given) => {
      const id = Number(String(given.output?.id ?? given.output).replace(/\D/g, ""));
      views.set(given.session, { channel: id, next: 0 });
      setTimeout(
        () =>
          write(
            given.session,
            `\x1b[1m> ${MARK.terminal}\x1b[0m\r\n\r\nReading src/${MARK.file}.rs\r\n$ `,
          ),
        50,
      );
      return {
        view: given.session,
        columns: 100,
        rows: 30,
        scrollback: 1000,
        newline: null,
        older: 0,
      };
    },
    create_project: () => {
      opened = true;
      return { opened: { plane: ROOT, ask: null }, asks_forge: null, protection_said: null };
    },
    plane_readiness: () => ({ state: "notChecked", why: "No forge." }),
    project_settings: () => ({ shared: file("shared"), local: file("local") }),
    workspace_settings: (given) => ({
      workspace: given.workspace,
      file: `workspaces/${given.workspace}/workspace.json`,
      exists: true,
      text: "{}\n",
      refusals: [],
      parsed: true,
      fields: [],
      live: false,
    }),
    vault_open: () => ({
      name: MARK.vault,
      provider: "keyring",
      count: 1,
      health: { ok: true, detail: "1 secret in the system keyring" },
      secrets: [
        {
          key: MARK.secretKey,
          size: "16–31 bytes",
          updated: "2026-09-24T11:32:17Z",
          link: null,
          linked_by: 0,
          no_seed: false,
        },
      ],
      refused: null,
      identity_unset_elsewhere: [],
      identity: [],
      identity_in_app_env: [],
      left_behind: [],
    }),
    vault_secret_reveal: () => MARK.secretValue,
    secret_need_personas: () => [],
    what_changed: () => ({
      mark: "changed",
      from: null,
      uncommitted: true,
      base: "main",
      stamp: "drawn",
      checks: {
        sets: [],
        onLines: [],
        outside: [],
        elsewhere: [],
        moreOnLines: 0,
        moreOutside: 0,
        moreElsewhere: 0,
        trouble: null,
        faults: [],
      },
      sinceTurnEnded: false,
      diff: {
        kind: "text",
        base: "one\ntwo\n",
        head: `${MARK.diffLine}\ntwo\n`,
        hunks: [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1 }],
      },
    }),
    alerts_everywhere: () => [],
    running_sessions: () => [],
  };
  answers.make_project = answers.open_repo;
  answers.theme_in_force_at = answers.theme_in_force;
  mockIPC(async (cmd, args) => {
    const given = (args ?? {}) as Record<string, any>;
    asked.push(cmd);
    if (cmd === "plugin:event|listen") {
      listening.set(given.event, [...(listening.get(given.event) ?? []), given.handler]);
      return given.handler;
    }
    if (cmd === "plugin:event|unlisten") {
      const left = (listening.get(given.event) ?? []).filter((one) => one !== given.eventId);
      listening.set(given.event, left);
      return null;
    }
    if (refuse.next !== undefined && /^(start_chat|make_|create_|new_|open_repo|open_local)/.test(cmd)) {
      const why = refuse.next;
      refuse.next = undefined;
      refuse.by = cmd;
      throw why;
    }
    return answers[cmd]?.(given) ?? null;
  });
}
