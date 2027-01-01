// PROTOTYPE (#10906), throwaway: never merged. The settings of three real pages: labels, help and
// keys are the app's own (`src/settings`, `purlis-core/src/dispatchlimits.rs`); every value, host,
// persona and workspace is invented.
import { SETTINGS_GROUPS } from "../../src/settings/catalogue";
import { PERSONAS, PROJECTS, WORKSPACES } from "../world";

export type Level = "you" | "project" | "workspace";
export type Value = string | boolean;
/** Where a value comes from when it is not set here. */
export type Beneath = "default" | "project" | "machine";
export type Option = { value: string; label: string };
export type Setting = {
  id: string;
  label: string;
  /** One sentence, always in view. */
  help?: string;
  /** The rest of what today's help says, unfolded by More. */
  more?: string;
  /** The key in its file, which Copy key copies. */
  key: string;
  kind: "select" | "switch" | "text" | "checks" | "number";
  /** What a number counts, after its box. */
  unit?: string;
  options?: readonly Option[];
  placeholder?: string;
  /** What is in force while nothing is set here, and whose it is. */
  beneath: Value;
  from?: Beneath;
  /** What the control calls it: "Full sandbox". */
  beneathSays?: string;
  /** Set by an administrator's policy: said, and out of reach. */
  policy?: string;
  /** Why the core would refuse a value. */
  refuses?: (value: string) => string | undefined;
  also?: string;
};
export type Block =
  | { kind: "setting"; id: string }
  | { kind: "expects" | "devops" | "status" | "hosts" | "limits" | "grants" | "profiles" | "locks" | "why" };
export type Section = { title: string; says?: string; blocks: Block[] };
export type Page = { id: string; label: string; level: Level; says: string; file: string; sections: Section[] };

/** A project of one's own has its one workspace, never the sample's. */
export const ownWs = { is: null as string | null };
/** ONE STATE OF A PROJECT: what an opened project brings and where it is. The page before opening, Settings, the title bar and Publish
 *  all read it; none has facts of its own. `null`: the invented team project, which brings everything. */
export type Facts = { at: string; makers: readonly string[]; hosts: readonly string[]; runs: readonly string[]; /** It brings settings of its own. */ own: boolean; commits: number };
export const factsOf = { is: null as Facts | null };
/** Every chat reaches these, whatever the project says: purlis's own list. */
export const presets = () => settingOf("egress").options!.map((one) => one.label);
export const workspacesHere = (): readonly string[] => (ownWs.is === null ? WORKSPACES : [ownWs.is]);
const some = (names: readonly string[]): Option[] => names.map((one) => ({ value: one, label: one }));
const NOT_SET: Option = { value: "", label: "Not set" };
const LEVELS: Option[] = [
  { value: "on", label: "Full sandbox" }, { value: "floor", label: "Basic sandbox" }, { value: "off", label: "No sandbox" },
];

export const SETTINGS: readonly Setting[] = [
  // ---- Project › General
  {
    id: "workspace", key: "workspace.default", label: "Default workspace", kind: "select", get options() { return [NOT_SET, ...some(workspacesHere())]; },
    help: "The workspace a session lands in when nothing else selects one.", beneath: "", beneathSays: "Not set",
  },
  {
    id: "persona", key: "persona.default", label: "Default persona", kind: "select", options: [NOT_SET, ...some(PERSONAS)],
    help: "The persona a chat starts as when nothing else names one.", beneath: "", beneathSays: "Not set",
  },
  {
    id: "channel", key: "update.channel", label: "Update channel", kind: "select", options: some(["stable", "dev"]),
    beneath: "stable", beneathSays: "stable",
  },
  {
    id: "version", key: "charter.version", label: "Version lock", kind: "text", placeholder: "Not set",
    help: "The purlis version this project is pinned to, as 1.2.3. Empty pins nothing.", beneath: "", beneathSays: "empty",
    refuses: (to) => (to === "" || /^\d+\.\d+\.\d+$/.test(to) ? undefined : `“${to}” is not a version. Write three numbers, as 1.2.3, or leave it empty.`),
  },
  {
    id: "reports", key: "reports.always_send", label: "Members may let agents send reports without asking", kind: "switch",
    help: "Off, report drafts written in this project always ask first, whatever a member's own Always send says.",
    more: "Members can still read and file them.", beneath: true, beneathSays: "on",
  },
  {
    id: "worktrees", key: "plane.worktrees", label: "Branch folders", kind: "text", get placeholder() { return `../${PROJECTS[0]}.worktrees`; },
    get help() { return `Under the project or one folder beside it, such as ../${PROJECTS[0]}.worktrees.`; }, beneath: "", beneathSays: "its own place",
    refuses: (to) => (to.startsWith("/") || to.startsWith("../../") ? "That is outside the project. Name a folder under it, or one beside it." : undefined),
  },
  // ---- Project › Dispatch
  {
    id: "screens", key: "dispatch.keep_task_screens", label: "Keep task screens", kind: "switch",
    help: "When a dispatched task's chat closes, purlis keeps its last screen and scrollback, so Read it on the chat's card can show it.",
    more: "Never your own chats. Kept on this machine only, out of every chat's reach. When the project opens, a screen is deleted some days after it was kept, or once its task's record is gone. Turning it off deletes every kept screen.",
    beneath: false, beneathSays: "off",
  },
  // ---- Project › Sandbox
  {
    id: "level", key: "sandbox.level", label: "Your level", kind: "select", options: LEVELS,
    help: "Your level for every chat of this project, unless its persona has its own below.",
    more: "On this machine only, never in a committed file. Full sandbox is the project's hosts, folders and Allow asks. Basic sandbox reaches every host and folder, but never a vault's files or a file a program runs later. No sandbox holds nothing: a chat can read any file on disk.",
    beneath: "on", get from() { return factsOf.is && !factsOf.is.own ? undefined : "project" as const; }, beneathSays: "Full sandbox",
  },
  {
    id: "level-devops", key: "sandbox.personas.devops", label: "As devops", kind: "select", options: LEVELS,
    help: "Your level for a chat started as devops, over the project's.", beneath: "on", from: "project", beneathSays: "Full sandbox",
  },
  {
    id: "egress", key: "sandbox.egress", label: "Internet access", kind: "checks", options: [
      { value: "model-providers", label: "AI providers" }, { value: "forge", label: "Code hosting" }, { value: "toolchains", label: "Package registries" },
    ],
    help: "The hosts every chat here may reach, besides the project's own below.",
    more: "A host nothing allows is blocked, and the chat's tab says so. Reset turns every preset on.", beneath: "model-providers,forge,toolchains", beneathSays: "every preset",
  },
  {
    id: "certificates", key: "sandbox.certificate_checks", label: "Certificate checks", kind: "switch",
    help: "Lets tools such as gh, glab and other Go programs verify a host's certificate through the system's certificate service on macOS.",
    more: "That service makes its own requests, for revoked certificates and the certificates a certificate names, and those do not go through the sandbox's proxy. Off, those tools fail in a sandboxed chat with a certificate error.",
    beneath: false, beneathSays: "off", get policy() { return factsOf.is ? undefined : "Locked by policy, set by the platform team in policy.toml."; },
  },
  {
    id: "terminals", key: "sandbox.stricter_terminals", label: "Stricter terminals", kind: "switch",
    help: "On a Mac, keeps a sandboxed Codex or opencode chat to the terminal it runs in, so it can't read or type into your other terminal tabs.",
    more: "While it's on, a chat can't make a terminal of its own, so script, expect, tmux and Codex commands that run in a terminal fail. A Claude Code chat's commands get no terminal either way.",
    beneath: false, beneathSays: "off",
  },
];
/** Round two's own: a pool's. */
export const MORE: Setting[] = [];
export const settingOf = (id: string) => (SETTINGS.find((one) => one.id === id) ?? MORE.find((one) => one.id === id))!;
/** What is set on arrival: the rest take what is beneath. */
export const SET: Record<string, Value> = { persona: "steward", channel: "dev", egress: "model-providers,forge", "level-devops": "floor" };

const s = (id: string): Block => ({ kind: "setting", id });
export const PAGES: readonly Page[] = [
  {
    id: "project.general", label: "General", level: "project", says: "Kept in purlis.toml, which your team sees.", file: "purlis.toml",
    sections: [
      { title: "Starting chats", blocks: [s("workspace"), s("persona")] },
      { title: "Updates", blocks: [s("channel"), s("version")] },
      { title: "Reports", blocks: [s("reports")] },
      { title: "Branches", blocks: [s("worktrees")] },
    ],
  },
  {
    id: "project.dispatch", label: "Dispatch", level: "project", says: "Kept in purlis.toml, which your team sees.", file: "purlis.toml",
    sections: [
      { title: "Limits", says: "A dispatch past a limit is refused, and the chat is told which limit.", blocks: [{ kind: "limits" }] },
      { title: "Dispatch grants", says: "Which persona may dispatch to which without asking you, and where each grant comes from.", blocks: [{ kind: "grants" }] },
      { title: "Profiles for dispatched chats", says: "The harness profiles a chat dispatched to each persona may start on.", blocks: [{ kind: "profiles" }] },
      { title: "Policy locks", says: "What this machine's administrator caps or forbids. No setting or grant here goes past it.", blocks: [{ kind: "locks" }] },
      { title: "On this machine", blocks: [s("screens")] },
    ],
  },
  {
    id: "project.sandbox", label: "Sandbox", level: "project", says: "Kept in purlis.toml, which your team sees.", file: "purlis.toml",
    sections: [
      { title: "What holds a chat", blocks: [{ kind: "status" }, s("level"), s("level-devops")] },
      { title: "What a chat may reach", blocks: [{ kind: "expects" }, { kind: "devops" }, s("egress"), { kind: "hosts" }] },
      { title: "On a Mac", blocks: [s("certificates"), s("terminals")] },
      { title: "What a chat may write", says: "A change here applies to a chat from its next start.", blocks: [{ kind: "why" }] },
    ],
  },
];
export const pageOf = (id: string) => PAGES.find((one) => one.id === id);

/** Every page of Settings, from the app's own catalogue. */
export type Listed = { id: string; label: string; level: Level; sub: boolean; also: readonly string[] };
const FROM_APP: readonly Listed[] = (["you", "project", "workspace"] as const).flatMap((level) =>
  SETTINGS_GROUPS[level].map((one) => ({
    id: one.id, label: one.label, level, also: (one as { also?: readonly string[] }).also ?? [],
    sub: SETTINGS_GROUPS[level].some((other) => other.id !== one.id && one.id.startsWith(`${other.id}.`)),
  })));
/** Two pages the app has not: what was allowed for longer than once, and what a workspace is for. */
export const LISTED: readonly Listed[] = FROM_APP.flatMap((one): Listed[] =>
  one.id === "you.profiles" ? [one, { id: "you.allowed", label: "Allowed", level: "you", sub: false, also: ["rules", "revoke", "approved", "everyone"] }]
    : one.id === "workspace.live" ? [{ id: "workspace.about", label: "About", level: "workspace", sub: false, also: ["vision"] }, one] : [one]);
export const LEVEL_SAYS: Record<Level, { name: string; whose: string }> = {
  you: { name: "You", whose: "You" },
  project: { name: "Project", get whose() { return `Project ${PROJECTS[0]}`; } },
  workspace: { name: "Workspace", get whose() { return `Workspace ${WORKSPACES[0]}`; } },
};

// ---- Dispatch ---------------------------------------------------------------------------------
export type Limit = { word: string; label: string; short: string; help: string; unset: number | null; persona?: boolean; ceiling?: number };
export const LIMITS: readonly Limit[] = [
  { word: "running-per-chat", label: "Running per chat", short: "Running", help: "The tasks one chat may have running at once.", unset: 6 },
  { word: "live-per-lineage", label: "Live per lineage", short: "Live", help: "The chats that may be live at once below one chat you started, itself included.", unset: 16, get ceiling() { return factsOf.is ? undefined : 20; } },
  { word: "depth", label: "Depth", short: "Depth", help: "How many dispatches deep a chain may go. Never above 8.", unset: 3 },
  { word: "messages-per-minute", label: "Messages per minute", short: "Messages", help: "The messages one chat may send another in a minute.", unset: 10 },
  { word: "may-dispatch", label: "May dispatch", short: "Dispatch", help: "The tasks the chats running as this persona may have running at once, in the project.", unset: null, persona: true },
  { word: "may-run-at-once", label: "May run at once", short: "At once", help: "The chats that may run as this persona at once, in the project.", unset: null, persona: true },
  { word: "tokens-per-session", label: "Tokens per session", short: "Tokens", help: "The tokens one session may use, its own chat and all its tasks. Off until set.", unset: null },
  { word: "minutes-per-task", label: "Minutes per task", short: "Minutes", help: "How long one task may work. Off until set.", unset: null },
  { word: "quiet-note-minutes", label: "Quiet note after", short: "Quiet", help: "Minutes a task at work may go without a word before purlis says so. It never ends the task.", unset: 15 },
  { word: "one-command-note-minutes", label: "One command note after", short: "Command", help: "Minutes one command of a task may run before purlis says so. It never ends the task.", unset: 30 },
];
/** One level of the limits table. `mine` is kept on this machine and can only lower a limit. */
export type Row = { id: string; scope: "project" | "workspace" | "persona" | "mine"; name: string; values: Record<string, number> };
export const ROWS: readonly Row[] = [
  { id: "project", scope: "project", name: "Project", values: { "running-per-chat": 8, "minutes-per-task": 90 } },
  { id: "workspace:checkout-flow", scope: "workspace", name: "checkout-flow", values: { "running-per-chat": 4 } },
  { id: "persona:builder", scope: "persona", name: "builder", values: { "may-run-at-once": 3, "minutes-per-task": 45 } },
  { id: "mine", scope: "mine", name: "Me on this machine", values: { "live-per-lineage": 12 } },
];
export const rowSays = (row: Row) => row.scope === "workspace" ? `Workspace ${row.name}` : row.scope === "persona" ? `Persona ${row.name}` : row.name;
export type Grant = { id: string; from: string; to: string; whose: "project" | "you"; by?: string; where: string; waiting?: boolean; /** Taken back, and in its place while Undo is. */ gone?: boolean };
export const GRANTS: readonly Grant[] = [
  { id: "g1", from: "steward", to: "builder", whose: "project", where: "Any workspace" },
  { id: "g2", from: "steward", to: "reviewer", whose: "project", where: "Any workspace" },
  { id: "g3", from: "steward", to: "devops", whose: "project", where: "In infra", waiting: true },
  { id: "g4", from: "steward", to: "writer", whose: "you", where: "In docs-site" },
  { id: "g5", from: "builder", to: "reviewer", whose: "project", where: "Any workspace" },
  { id: "g6", from: "builder", to: "analyst", whose: "you", where: "In checkout-flow" },
  { id: "g7", from: "reviewer", to: "accessibility-specialist", whose: "project", where: "Any workspace" },
  { id: "g8", from: "writer", to: "reviewer", whose: "you", where: "In docs-site" },
];
export const PROFILES = [
  "A chat dispatched to devops starts on claude, or not at all.",
  "A chat dispatched to writer starts on claude or evenings, or not at all.",
];
export const LOCKS = ["Live per lineage is at most 20, whatever is set here. Locked by policy, set by the platform team in policy.toml."];

// ---- Sandbox ----------------------------------------------------------------------------------
export const HOSTS = ["registry.example.com", "cdn.example.com", "forge.example.com:8443"];
export const EXPECTED = [
  { kind: "The local socket", target: "/var/run/containers.sock" },
  { kind: "The system service", target: "com.example.keyagent" },
];
export const WHY: readonly { title: string; rows: readonly [string, string][] }[] = [
  { title: "What chats can change", rows: [
    ["The folder it works in", "The project, workspace or clone the chat was opened in, where its work goes."],
    ["Its temporary files", "Programs need somewhere to put scratch files."],
    ["The project's package caches", "So builds can download packages. They are this project's own, and your caches are only read."],
    ["Session records, memory and todos", "The chat asks purlis to write them, so they work from any chat, one in a clone included."],
    ["Repos and their branch folders", "The chat asks purlis, which writes the git settings the sandbox keeps from the chat."],
  ] },
  { title: "Always protected", rows: [
    ["What purlis records about chats", "Only purlis writes it, so a chat cannot change the record of what it did."],
    ["Your approvals in purlis", "Only you approve what runs and what is granted, so a chat cannot approve itself."],
    ["Files other programs load later", "Git's config and hooks, shell startup files, and editor and harness settings."],
  ] },
];
