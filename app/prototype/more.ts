// PROTOTYPE (#10888), throwaway: never merged. Answers for the surfaces past the first frame:
// files, repos, skills, vaults, Settings and the views a click opens. All of it is invented.
import type {
  FolderChanges,
  FolderEntry_Serialize,
  GalleryCard,
  PoolRow,
  SettingsField,
  SettingsFile,
  StudioSkill,
} from "../src/bindings";
import { aFolder, aModel, aRepo, aWorkspace, FINISHED, NOT_READ, UNFINISHED } from "../src/ReposView.fixtures";
import { withGroups } from "../src/workRows.fixtures";
import type { Answers } from "./answer-types";
import type { Size } from "./world";
import { GRANTS, LIMITS, ROWS } from "./settings/data";
import { MEMORIES, PERSONAS, REPOS, vaults, workRows, WORKSPACES } from "./world";

const HOUR = 3_600_000;
const ago = (hours: number) => Date.now() - hours * HOUR;
const iso = (hours: number) => new Date(ago(hours)).toISOString();

const BRANCHES = [
  "basket-survives-a-reload", "half-even-rounding-with-carry-for-split-invoices-2", "retire-old-webhook",
  "search-shards", "invitation-first-run", "date-picker-trial", "parcel-map-flicker", "nightly-rebuild",
  "empty-states", "release-notes", "address-form", "queue-backlog",
];

const text = (value: string) => ({ kind: "text" as const, value });
const field = (path: (string | number)[], value: SettingsField["value"]): SettingsField => ({
  path: path.map((one) => (typeof one === "string" ? { key: one } : { index: one })) as SettingsField["path"],
  value,
});

const SHARED: SettingsFile = {
  which: "shared",
  file: "purlis.toml",
  exists: true,
  text: '# the team\'s\n[[forge]]\nkind = "github"\nowner = "lantern"\n\n[memory]\nshare = "team"\n\n[sandbox]\nhosts = ["registry.example.com"]\n',
  refusals: [],
  parsed: true,
  fields: [
    field(["forge", 0, "kind"], text("github")),
    field(["forge", 0, "owner"], text("lantern")),
    field(["memory", "share"], text("team")),
    field(["sandbox", "hosts"], { kind: "list", value: ["registry.example.com"] }),
  ],
};
const LOCAL: SettingsFile = {
  which: "local",
  file: "purlis.local.toml",
  exists: true,
  text: '[harness.evenings]\nkind = "claude"\ncommand = ["claude"]\n',
  refusals: [],
  parsed: true,
  fields: [
    field(["harness", "evenings", "kind"], text("claude")),
    field(["harness", "evenings", "command"], { kind: "list", value: ["claude"] }),
  ],
  entries: [
    {
      collection: "profiles",
      id: "profile:evenings",
      label: "evenings",
      keys: [{ key: "harness" }, { key: "evenings" }],
      values: [
        { field: "name", value: "evenings" },
        { field: "kind", value: "claude" },
        { field: "command", value: "claude" },
      ],
    },
  ],
};

const card = (id: string, name: string, over: Partial<GalleryCard> = {}): GalleryCard => ({
  key: id, id, level: null, name, from: "Built in", preview: false, extension: null,
  appearances: [
    { id: "dark", appearance: "dark", high_contrast: false },
    { id: "light", appearance: "light", high_contrast: false },
  ],
  options: [], refused: false, said: [], warnings: [], floors: [], follows: null, duplicable: true,
  folder: false, stamp: "1", parts: [], ...over,
});

const skill = (name: string, description: string, over: Partial<StudioSkill> = {}): StudioSkill => ({
  name, description, level: "project", label: "project", copy_workspace: null, local: false, grant: "all",
  granted: { to: "all" }, turned_off: false, not_granted: null, on: true, left_out: null, accept: null,
  folder: `skills/${name}`, written: name, named: false, unchecked: null, owner: null, switch: { kind: "alone" },
  compat: [], lint: [], hidden: [], hidden_in: [], replaced_in: [], source_label: null, pinned: false,
  archived: false, pinned_by: [], ...over,
});

const SKILLS = [
  skill("release-notes", "Write the release notes from the merged changes, in the team's voice."),
  skill("migration-check", "Check a migration for locks, long scans and a way back before it runs.", { pinned: true }),
  skill("invoice-rounding", "How invoices round, and the three cases that broke before.", { level: "workspace", label: "workspace" }),
  skill("plain-words", "Rewrite a paragraph so a person outside the team can follow it.", { level: "persona", label: "writer" }),
  skill("accessibility-reading-with-a-screen-reader-and-a-keyboard", "Walk a page with the keyboard and a screen reader and write down what is wrong."),
  skill("old-deploy", "The deploy by hand, before the pipeline.", { archived: true, on: false }),
];

const pool = (name: string, over: Partial<PoolRow> = {}): PoolRow => ({
  name, image: "registry.example.com/runner:12", limits: { cpus: "4", memory_mib: 8192, processes: 512, tmp_mib: 1024 },
  suspend_after: "30m", ...over,
});

const FILES = ["README.md", "package.json", "basket.ts", "keep.ts", "rounding.ts", "half-even-with-carry-for-split-invoices.test.ts", "styles.css"];
const FOLDERS = ["src", "docs", "tests", "services"];
const entry = (name: string, kind: "folder" | "file"): FolderEntry_Serialize => ({ name, kind, ignored: false, refused: null });
const listing = (folder: string): FolderEntry_Serialize[] => [
  ...(folder.split("/").length < 3 ? FOLDERS.map((name) => entry(name, "folder")) : []),
  ...FILES.map((name) => entry(name, "file")),
];

const SOURCE = `import { read, write } from "./device";

/** How long a basket is kept on this device. */
const DAYS = 30;

export function keep(basket: Basket): void {
  write("basket", { version: VERSION, items: basket.items, at: Date.now() });
}

export function kept(): Basket {
  const held = read("basket");
  if (held === undefined) return empty();
  if (held.version < VERSION) return moved(held);
  return held.at < Date.now() - DAYS * 86_400_000 ? empty() : held;
}
`;

const PROSE = `The basket is kept per device, by one key.

- The old key is read once and moved.
- A basket older than 30 days is dropped, and the person is told.
- Nothing here talks to the server.

**Why:** two places decided this and disagreed, so a reload could empty it.
`;

const changes: FolderChanges[] = [
  { folder: "src", mark: "changed", count: 6 },
  { folder: "src/basket", mark: "added", count: 2 },
];
const FILES_CHANGED = [
  { path: "src/basket/keep.ts", mark: "changed" as const, from: null, uncommitted: true },
  { path: "src/basket/keep.test.ts", mark: "added" as const, from: null, uncommitted: true },
  { path: "services/ledger/src/rounding/half-even-with-carry-for-split-invoices.ts", mark: "changed" as const, from: null, uncommitted: false },
  { path: "docs/old-webhook.md", mark: "deleted" as const, from: null, uncommitted: false },
];

const harness = (name: string, title: string) => ({ name, title, label: title, lines: ["Signed in"], cannot_type: null });

export const answers = (size: Size): Answers => ({
  report_consent: () => ({ crash_reports: false, agent_drafts: false, always_send: null, asked: true, crash_notice: null }),
  plane_pins: () => ({
    project: true, workspaces: WORKSPACES.slice(0, Math.min(5, size.workspaces)), missing: [],
    order: WORKSPACES.slice(0, Math.min(5, size.workspaces)), certain: true,
  }),
  this_machine: () => ({ projects: [], dropped: [], forgetful: null }),
  about_charter: () => ({ version: "1.24.0", build: { kind: "release" }, profile: "release", notes: null }),
  persona_marks: () => PERSONAS.map((name) => ({ name, icon: null, colour: null, image: null, trouble: [] })),
  worked_here: () => WORKSPACES.map((workspace, at) => ({ workspace, personas: PERSONAS.slice(0, 2 + (at % 4)) })),
  chat_usage: ({ session }) => ({
    context: { value: 20 + ((Number(session) * 13) % 75), tone: Number(session) % 5 === 0 ? "warn" : "ok" },
    cache: { value: 88, tone: "ok" }, rebuilds: null, turns: [], cold: null,
  }),

  // Notices.
  chats_that_would_not_start: ({ plane }) =>
    size.noise && String(plane).endsWith("lantern")
      ? [
          { id: "n1", name: "Compare three date pickers", why: "Its folder is gone: workspaces/design-refresh/storefront.", approval: null },
          { id: "n2", name: "Update the runbook", why: "Codex is not installed on this machine.", approval: null },
        ]
      : [],
  stale_clones: () => ({
    stale: size.noise
      ? [
          { workspace: "infra", repo: "parcel-api", branch: { branch: "trunk", default: "main" }, remote: null },
          { workspace: "docs-site", repo: "design-kit", branch: null, remote: { origin: "forge.example.com/old/design-kit", now: "forge.example.com/lantern/design-kit", pushes_follow: false, pushes_kept: [] } },
        ]
      : [],
    unread: [],
  }),
  mcp_failures: ({ plane, session }) =>
    size.noise && Number(session) % 9 === 1
      ? [{ plane, session, server: "ticket-board", persona: null, error: "It ended while starting: exit code 1." }]
      : [],
  chats_plane_updated: () =>
    size.noise ? [4, 11, 23].map((session) => ({ session, files: ["purlis.md"], skills: true, skills_added: ["release-notes"], skills_gone: [], skills_edited: [] })) : [],
  dispatch_away: () =>
    size.noise
      ? [{ asking: "writer", target: "devops", workspace: null, latest: ago(3), times: 2, allows: "Let writer start tasks as devops in this project", nowhere: null, shown: "d1" }]
      : [],

  // Files and repos.
  plane_tree: ({ folder }) => ({ entries: listing(String(folder ?? "")), more: 0 }),
  workspace_tree: ({ folder }) => ({
    entries: listing(String(folder ?? "")),
    more: 0, repos: REPOS.map((name) => ({ name, inside_repos: false })),
  }),
  branch_tree: ({ folder }) => ({ entries: listing(String(folder ?? "")), more: 0 }),
  piece_file: () => ({ kind: "text", text: SOURCE }),
  plane_file: () => ({ kind: "text", text: SOURCE }),
  workspace_file: () => ({ file: { kind: "text", text: SOURCE }, managed: false, view: null }),
  repos_changed: ({ repos }) => (repos as string[]).map((repo, at) => ({ repo, changes: at < 2 ? changes[at] : null, trouble: null })),
  branch_status: () => ({ changes: FILES_CHANGED, refused: [], folders: changes, more: 0, base: "main" }),
  what_changed: () => ({
    mark: "changed", from: null, uncommitted: true, base: "main", stamp: null, sinceTurnEnded: false,
    diff: { kind: "text", base: SOURCE.replace("held === undefined", "!held"), head: SOURCE, hunks: [{ oldStart: 12, oldLines: 1, newStart: 12, newLines: 1 }] },
    checks: { sets: [], onLines: [], outside: [], elsewhere: [], moreOnLines: 0, moreOutside: 0, moreElsewhere: 0, trouble: null, faults: [] },
  }),
  worktree_list: ({ workspace, repo }) =>
    BRANCHES.slice(0, size.noise ? 3 + (String(repo).length % 6) : 1).map((branch, at) => ({
      piece: branch, path: `/work/lantern/workspaces/${String(workspace)}/.worktrees/${String(repo)}/${branch}`,
      branch, name: branch, wired: true, stale: at === 4, said: at % 3 === 0 ? "2 changed" : "", uncommitted: at % 3 === 0 ? 2 : 0,
    })),
  repos_model: () =>
    aModel(
      WORKSPACES.slice(0, size.workspaces).map((workspace, w) => ({
        ...aWorkspace(
          REPOS.map((repo, r) =>
            aRepo(
              repo,
              BRANCHES.slice(0, size.noise ? 4 + ((w + r) % 8) : 1).map((branch, at) =>
                aFolder(repo, branch, [FINISHED, UNFINISHED, UNFINISHED, NOT_READ][at % 4], {
                  title: at % 3 === 0 ? MEMORIES[(at + r) % MEMORIES.length] : null,
                  bytes: 180_000_000 * (1 + ((at * 7) % 11)),
                }),
              ),
            ),
          ),
        ),
        workspace,
      })),
      1,
      size.noise ? 3 : 0,
    ),
  plane_saving: () => ({
    stage: "changed", changed: ["purlis.md", "personas/writer/persona.md"], ahead: 0, pr: null, request: "pull request", blocked: null,
    branch: "main", pushes: true, behind: 0, pushFailed: null, live: [], conflicts: [], conflictKeys: {}, notice: null, mode: "push",
    modeFrom: "default", journal: [],
  }),
  workspace_saving: () =>
    REPOS.map((name, at) => ({
      name, mode: "push", modeFrom: "default", autosave: false, stage: at === 0 ? "changed" : "saved", branch: "main", changed: at === 0 ? 4 : 0,
      ahead: at, pr: null, request: "pull request", blocked: null, pushes: true, target: "main", ownBranch: false,
    })),

  // Views a click opens.
  memory_read: ({ scope, slug }) => {
    const title = MEMORIES[Number(String(slug).replace(/\D/g, "")) % MEMORIES.length];
    return { scope, slug, title, stamp: iso(40).slice(0, 10), place: "this workspace", body: PROSE, path: `memory/${String(slug)}.md`, text: `# ${title}\n\n${PROSE}` };
  },
  todo_read: ({ workspace, slug }) => ({ workspace, slug, title: MEMORIES[Number(String(slug).replace(/\D/g, "")) % MEMORIES.length], stamp: iso(20).slice(0, 10), body: PROSE }),
  session_record: ({ path }) => ({
    row: { path, title: "Make the basket survive a reload", when: iso(9), persona: "steward", harness: "Claude Code", resumable: true },
    place: "checkout-flow", body: PROSE, persona_hosts: [], resume_holds: true, persona_hosts_locked: null, persona_hosts_wait: false,
    dispatches: [{ persona: "reviewer", task: "Review the storefront change", outcome: "done" }], session: null,
  }),
  memory_scopes: () => [{ kind: "workspace" as const, name: WORKSPACES[0] }, ...PERSONAS.map((name) => ({ kind: "persona" as const, name })), { kind: "shared" as const }],
  task_brief: () => ({
    name: "Write the failing test first", brief: PROSE, kept: "whole", inert: null, asker: "Make the basket survive a reload", by_person: false,
    sent: iso(1), persona: "writer", place: "checkout-flow", folder: null, branch: BRANCHES[0],
  }),
  open_view: ({ view }) => ({
    kind: "answered", took_ms: 4, overreach: null,
    blocks: [
      { kind: "facts", facts: [{ label: "Role", value: "Reads every change before it lands" }, { label: "View", value: String(view) }, { label: "Chats now", value: "4" }] },
      { kind: "note", text: PROSE.split("\n")[0], tone: "plain" },
    ],
  }),
  work_model: () => {
    const rows = size.noise ? workRows() : workRows().slice(0, 3);
    const open = rows.filter((one) => one.state === "open").length;
    return withGroups({ rows, open_total: open, closed_total: rows.length - open, unread: [] });
  },

  // Personas, vaults, skills.
  vault_list: () => (size.noise ? vaults : vaults.slice(0, 1)),
  vault_open: ({ vault }) => ({
    name: vault, provider: "keychain", count: 4, health: { ok: true, detail: "" }, refused: null, identity_unset_elsewhere: [], identity: [],
    identity_in_app_env: [], left_behind: [],
    secrets: ["FORGE_TOKEN", "REGISTRY_PASSWORD", "STAGING_DATABASE_URL", "PARCEL_CARRIER_API_KEY_FOR_THE_NIGHTLY_REBUILD"].map((key, at) => ({
      key, size: "40 characters", updated: iso(at * 200).slice(0, 10), link: null, linked_by: at, no_seed: false,
    })),
  }),
  skill_studio_on: () => size.noise,
  skill_studio: ({ workspace, persona }) => ({
    on: size.noise, workspace: workspace ?? WORKSPACES[0], persona: persona ?? "steward", workspaces: WORKSPACES,
    personas: PERSONAS.map((name) => ({ name, role: null, dispatched_into: [] })),
    levels: [{ level: { at: "project", local: false }, label: "project" }],
    skills: SKILLS,
    harnesses: [{ harness: "claude", title: "Claude Code", skills: SKILLS.filter((one) => one.on), repo_left_out: [], same_left_out: [], own: null, plugins_off: [] }],
    clashes: [], first: { starts: false, unmoved: null }, pins_refused: null, not_supported: [],
    router: {
      said: "purlis lists the skills a chat asks for most, and an index skill holds the rest.", problem: false, extension: null, chats: [],
      grade: null, graded: null, written: null, past_limits: [], preview: "Nothing is hidden for this prompt.",
      budget: [
        { program: "Claude Code", key: "claude", skills: 40, chars: 16000, skills_said: "purlis's own", chars_said: "purlis's own", skills_here: null, chars_here: null },
        { program: "Codex", key: "codex", skills: 25, chars: 8000, skills_said: "this project", chars_said: "purlis's own", skills_here: 25, chars_here: null },
      ],
    },
    places: [], levels_to_confirm: null,
    needs: [
      { id: "release-notes", kind: "review", title: "release-notes", tag: "project", reason: "A chat changed it while it ran. Chats get the change once you accept it.", fix: { kind: "accept", folder: "skills/release-notes" }, fix_label: "Accept it", fix_does: "Commits it, so chats started after that get it." },
    ],
  }),

  // Starting a chat.
  start_options: () => startOptions(),
  start_options_first: () => startOptions(),
  harness_cards: () => [harness("claude", "Claude Code"), harness("codex", "Codex"), harness("opencode", "opencode")],

  // Settings.
  project_settings: () => ({ shared: SHARED, local: LOCAL }),
  workspace_settings: ({ workspace }) => ({ workspace, file: "workspace.toml", exists: true, text: "live = true\n", refusals: [], parsed: true, fields: [field(["live"], { kind: "bool", value: true })], live: true }),
  theme_gallery: () => ({
    cards: [card("purlis", "Purlis"), card("purlis-classic", "Purlis Classic"), card("harbour", "Harbour at night", { from: "Your themes folder", folder: true })],
    yours: { theme: "purlis", appearance: "dark", from: null, options: {} }, drawn: "purlis", level: "you", from: "you", chosen: "purlis", options: [], theirs: null,
  }),
  theme_levels_adopt: () => [],
  project_theme: () => ({ options: [{ value: "purlis-dark", label: "purlis-dark (built in)" }, { value: "purlis-light", label: "purlis-light (built in)" }, { value: "system", label: "Follow the system" }], picked: null, file: null, draws: null, why: null, colour: null, ignored: [], local_left_out: null }),
  machine_profiles: () => [
    { name: "claude", kind: "claude", harness: "Claude Code", origin: "built-in", folder: "~/.claude", imported_at: null, imported_from: null, signs_in: "browser", standing: "Signed in", plans: [], pinned: null, installed: "2.4.1", offered: null, sandbox_only: false, commands_can_read_sign_in: null, icon: { glyph: "claude", own: null, monogram: "C" } },
    { name: "evenings", kind: "codex", harness: "Codex", origin: "made here", folder: "~/profiles/evenings", imported_at: null, imported_from: null, signs_in: "browser", standing: null, plans: [], pinned: null, installed: "1.9.0", offered: "1.10.0", sandbox_only: false, commands_can_read_sign_in: null, icon: { glyph: "codex", own: null, monogram: "E" } },
  ],
  forge_accounts: () => [
    { id: "a1", kind: "github", host: "forge.example.com", login: "sample-person", method: "browser", signed_in: true, scopes: ["repo"], wider: [], ci_allowed: false },
    { id: "a2", kind: "gitlab", host: "gitlab.example.com", login: "sample-person", method: "token", signed_in: false, scopes: null, wider: [], ci_allowed: false },
  ],
  docker_pools: () => ({ pools: size.noise ? [pool("workbench"), pool("big-box-under-the-stairs", { over: "ssh", machine: "bigbox.example.com" })] : [], defaults: pool("").limits, suspend_after: "30m" }),
  docker_pool_link: () => ({ state: "linked" }),
  phones_shown: () => ({ phones: [{ device: "p1", name: "Pocket phone", paired_at: ago(900), last_seen: ago(2), linked: true, approves: { with: "face_id", until: null }, waiting_key: null }], route: { on: true, port: 4870, network: null, networks: [], listening: [], trouble: null }, pairing: null }),
  browser_limits: () => {
    const limit = (value: number) => ({ value, default: value, set: false, least: 1, most: 60 });
    return { per_project: limit(4), on_this_device: limit(8), idle_minutes: limit(20) };
  },
  installed_extensions: () => ({
    built_in_themes: [], unreadable: null, dropped: [],
    extensions: [
      { id: "parcel-board", name: "Parcel board", path: "~/extensions/parcel-board", standing: "approved", source: "folder", on: true, themes_in_force: [], theme_trouble: [], declares: ["A panel", "Two commands"], refused: null, ask: null },
      { id: "harbour-themes", name: "Harbour themes", path: "~/extensions/harbour", standing: "waiting", source: "folder", on: false, themes_in_force: [], theme_trouble: [], declares: ["Three themes"], refused: null, ask: null },
    ],
  }),
  // The same limits and grants as Settings' own prototype (#10906), so the two can be compared.
  dispatch_limits: () => {
    const row = (one: (typeof ROWS)[number]) => ({
      scope: one.scope === "mine" ? "project" : one.scope, name: one.scope === "project" || one.scope === "mine" ? "" : one.name,
      values: LIMITS.map((each) => one.values[each.word] ?? null),
      beneath: LIMITS.map((each) => (one.id === "project" ? undefined : ROWS[0].values[each.word]) ?? each.unset), ignored: [],
    });
    return {
      file: "purlis.toml", local_file: "purlis.local.toml", base: null, local_base: null,
      limits: LIMITS.map((one) => ({ word: one.word, label: one.label, help: one.help, default: one.unset, persona_only: one.persona === true, most: 1000, ceiling: one.ceiling ?? null })),
      rows: ROWS.filter((one) => one.scope !== "mine").map(row), mine: ROWS.filter((one) => one.scope === "mine").map(row),
      locked_by: "the platform team in policy.toml", refused: [], local_left_out: null, policy_refused: false,
    };
  },
  dispatch_grants: () => ({
    grants: GRANTS.map((one) => ({
      id: one.id, asking: one.from, target: one.to, level: one.whose === "project" ? "project" as const : "machine" as const, by: null, at: null, chat: null, locked: null,
      waiting: one.waiting === true, declined: false, workspace: one.where.startsWith("In ") ? one.where.slice(3) : null, nowhere: null, pool: null,
    })),
    all_locked: null, locked_pairs: [], locked_by: null,
  }),
  sandbox_state: () => ({
    on: true, offer: false, said: null, never: [], hosts_changed: size.noise ? { added: ["cdn.example.com", "fonts.example.com"], removed: [], now: ["registry.example.com", "cdn.example.com", "fonts.example.com"] } : null,
    presets_changed: null, presets: [{ word: "npm", title: "npm packages", hosts: ["registry.example.com"], widens_caches: false }],
    persona_hosts: [{ persona: "devops", hosts: ["status.example.com"], reached: ["status.example.com"], tools: [], digest: "d", allowed: false, default: false, waiting: size.noise }],
    besides: { project_hosts: 1, your_hosts: 2, folders: 1 }, policy: null,
  }),
  sandbox_grants: () =>
    ["docs.example.com", "packages.example.com", "~/pictures/parcel-scans"].map((target, at) => ({
      id: `g${at}`, what: at === 2 ? "write" : "host", target, persona: null, level: at === 1 ? "machine" : "you", by: null, at: ago(at * 60), chat: null, locked: null, waiting: null, for_no_persona: false, expected: false,
    })),
  sandbox_network: () => ({
    on: true, open: [{ title: "Packages", hosts: ["registry.example.com", "packages.example.com"] }],
    blocked: [{ target: "metrics.example.com:443", looked_up: null, said: "A chat tried to reach metrics.example.com", chat: "Nightly rebuild is slow", session: 14, at: ago(1), times: 6, reached: false, levels: ["chat", "you", "project"] }],
  }),
  project_policy_state: () => ({
    waiting: [], refused: [], merge_lineage_refused: null, merge_lineage: "off", merges_accepted: false, lineage_allowed: false, lineage_locked: false, merges_queued: null,
    not_in_force: [], unsealed: false, key_foreign: false, new_key: false, nevers_new_key: false, nevers_to_keep: null, nevers_unshowable: false, nevers_unvouched: false,
    nevers_to_seal: null, digest: "d", template: "standard", template_default: true, overrides: [{ family: "outside-writes", said: "log", runs: "log" }], locked: [],
  }),
  policy_log: () => ({ count: 2, dropped: 0, lines: [{ at: iso(3), rule: "write-outside", family: "outside-writes", session: 9, host: null, carried: null }, { at: iso(8), rule: "write-outside", family: "outside-writes", session: 21, host: null, carried: null }] }),
  signing_state: () => ({ on: true, title: "Commits are signed", accounts: [{ kind: "github", login: "sample-person", host: "forge.example.com", forge: "forge.example.com", may_add: true, verified_as: "sample-person", verifies: true }] }),
  hibernate_after: () => "4h",
  update_channel: () => "stable",
  plane_doctor: () => ({
    full: false, app_rows: [], path: "/usr/local/bin",
    rows: [
      { name: "git", status: "ok", detail: "2.51", hint: "", checked: true, settings: null, fix: null },
      { name: "git identity", status: "warn", detail: "no email address", hint: "Give this project's commits an email address.", checked: true, settings: null, fix: "git-identity" },
      { name: "memory indexes", status: "warn", detail: "one index is long", hint: "Rebuild it.", checked: true, settings: null, fix: "memory-optimize" },
      { name: "saving", status: "fail", detail: "the forge refused the last push", hint: "Sign in to forge.example.com again.", checked: true, settings: "you.accounts", fix: null },
    ],
  }),
});

function startOptions() {
  const profile = (name: string, kind: string, shown: string, is_default: boolean) => ({
    name, kind, shown, source: "built-in", is_default, approval: null, ready_to_type: true, harness: null, sandbox: null,
  });
  return {
    profiles: [profile("claude", "claude", "Claude Code", true), profile("codex", "codex", "Codex", false), profile("opencode", "opencode", "opencode", false)],
    refused: [], personas: PERSONAS, persona: "steward", persona_profiles: {}, ignore_fix: null, ignore_fix_id: null, declares_none: true,
  };
}
