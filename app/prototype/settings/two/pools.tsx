// PROTOTYPE (#10906), throwaway: never merged. You › This machine › Pools, the page that strains the rule
// most: a list of pools, and a page of tabs for each. Labels, help and limits are the app's own
// (`pools.tsx`, `PoolKept.tsx`, `poollimits.rs`, `poolcode.rs`); every pool, host and value is invented.
import { useState, type ReactNode } from "react";
import { Button } from "../../../src/ui/button/Button";
import { Radio, RadioGroup } from "../../../src/ui/choice/Radio";
import { AlertDialog } from "../../../src/ui/dialog/Dialog";
import { Menu, MenuItem, MenuTrigger } from "../../../src/ui/menu/Menu";
import { TextField } from "../../../src/ui/field/Field";
import { MORE, settingOf, type Setting } from "../data";
import { Why } from "../parts";
import { isSet, now, put, save, SET_LATER, useSettings, valueOf, type S } from "../state";
import type { RowDef, Sheet } from "./pages";
import { forget, Row, SettingRow, stand, Stays } from "./rows";

export type PoolTab = { id: string; label: string; count?: number; countSaid?: string };
export type Pool = { name: string; where: string; machine?: string; cluster?: boolean; tabs: PoolTab[]; profiles: { name: string; harness: string; signed: boolean }[]; newer?: boolean; older?: { runner: string; holds: string[] } };
const TABS: PoolTab[] = [{ id: "overview", label: "Overview" }, { id: "settings", label: "Settings" }, { id: "limits", label: "Limits" }, { id: "profiles", label: "Profiles" }];
export const POOLS: readonly Pool[] = [
  { name: "build-box", where: "Docker on build-box", machine: "build-box", newer: true, tabs: [...TABS, { id: "older", label: "Older runners", count: 1, countSaid: "1 older runner" }],
    profiles: [{ name: "claude", harness: "Claude Code", signed: true }, { name: "evenings", harness: "Claude Code", signed: false }, { name: "codex", harness: "Codex", signed: true }],
    older: { runner: "purlis-build-box-7c1e", holds: ["storefront: 1 stash, on retire-old-webhook", "parcel-api: 1 commit on no branch, 4f0c2d9"] } },
  { name: "workbench", where: "Docker on this machine", tabs: TABS, profiles: [{ name: "claude", harness: "Claude Code", signed: true }] },
  // Stands once it is added on this page.
  { name: "harbour", where: "Docker on this machine", tabs: TABS, profiles: [{ name: "claude", harness: "Claude Code", signed: false }, { name: "codex", harness: "Codex", signed: false }] },
  { name: "team-cluster", where: "A runner in your team's cluster", cluster: true, tabs: TABS, profiles: [{ name: "claude", harness: "Claude Code", signed: true }] },
];
export const poolOf = (name: string) => POOLS.find((one) => one.name === name)!;
const key = (pool: string, what: string) => `pool:${pool}:${what}`;

// ---- Its settings, and its limits ------------------------------------------------------------------
type Lim = [key: string, label: string, unit: string, unset: number, least: number, most: number];
const NEXT = "Applies from the next attempt.";
export const GROUPS: readonly { title: string; says: string; limits: Lim[]; later?: boolean }[] = [
  { title: "Code", says: `What purlis sends to the runner. ${NEXT}`, limits: [["codeSize", "Largest code sent to a runner", "MiB", 1024, 1, 65_536], ["codeSendTime", "Longest code send", "minutes", 10, 1, 720]] },
  { title: "Sign-in", says: `Profiles going to the runner and signing in there. ${NEXT}`, limits: [["profileSize", "Most a profile may send: size", "MiB", 128, 1, 1024], ["profileFiles", "Most a profile may send: files", "files", 8192, 1, 65_536], ["signInWait", "Longest wait for a sign-in", "minutes", 15, 1, 120]] },
  { title: "Runner", later: true, says: "What the runner is made with. Applies when this runner is next replaced.", limits: [["cpus", "CPUs", "CPUs", 2, 1, 1000], ["memory", "Memory", "MiB", 4096, 512, 16_777_216], ["processes", "Processes", "processes", 1024, 64, 4_194_304], ["tmp", "Size of /tmp", "MiB", 1024, 1, 16_777_216], ["suspendAfter", "Suspends after this long with no link", "minutes", 1440, 1, 43_200]] },
  { title: "Advanced", says: NEXT, limits: [["answerWait", "Longest wait for a runner's answer", "seconds", 30, 5, 600]] },
];
const fmt = (n: number) => n.toLocaleString("en-US");
const count = (label: string, unit: string, least: number, most: number, empty: string) => (to: string) =>
  to === "" ? undefined : !/^\d+$/.test(to) ? `“${to}” is not a whole number. Empty it to take ${empty}.`
    : Number(to) < least || Number(to) > most ? `${label} takes ${fmt(least)} to ${fmt(most)} ${unit}.` : undefined;
for (const pool of POOLS) {
  const add = (what: string, one: Omit<Setting, "id" | "key">) => MORE.push({ ...one, id: key(pool.name, what), key: `pools.${pool.name}.${what}` });
  if (pool.machine) {
    add("route", { label: "The machine's address", kind: "text", placeholder: "ssh://me@build-box", help: "ssh:// for a machine you sign in to over SSH, tcp:// for Docker over TLS.", beneath: `ssh://me@${pool.machine}`, beneathSays: `ssh://me@${pool.machine}`,
      refuses: (to) => (/^(ssh|tcp):\/\/\S+$/.test(to) ? undefined : `“${to}” is no address purlis can reach. Start it with ssh:// or tcp://.`) });
    add("identity", { label: "Key file", kind: "text", placeholder: "Your own SSH agent", help: "Leave it empty to sign in with your own SSH agent.", beneath: "", beneathSays: "your SSH agent" });
    add("warms", { label: `Connect to ${pool.machine} when a project opens`, kind: "switch", help: `When a project that runs chats here opens, purlis connects to ${pool.machine} and checks its engine, so the first chat starts sooner.`, beneath: true, beneathSays: "on" });
  }
  if (pool.cluster) {
    add("kubeconfig", { label: "Kubeconfig", kind: "text", placeholder: "~/.kube/config", help: "The file to take the context from. Empty is kubectl's own.", beneath: "", beneathSays: "kubectl's own" });
    add("context", { label: "Context", kind: "text", help: "The pool keeps its own copy of the context. Save again after your kubeconfig changes.", beneath: "team-eu", beneathSays: "team-eu" });
  }
  add("price", { label: "Price per hour", kind: "text", placeholder: "0.12 EUR", help: "An amount and its currency's three-letter code. Leave it empty if this machine costs nothing by the hour.", beneath: "", beneathSays: "empty",
    refuses: (to) => (to === "" || /^\d+(\.\d+)? [A-Z]{3}$/.test(to) ? undefined : `“${to}” is not a price. Write an amount and a currency, as 0.12 EUR.`) });
  add("frames", { label: "Frames a second, at most", kind: "number", help: "Empty is the default.", beneath: "15", beneathSays: "15", refuses: count("Frames a second", "frames", 1, 60, "15") });
  add("width", { label: "Widest picture, in pixels", kind: "number", help: "Empty is the default.", beneath: "1280", beneathSays: "1,280", refuses: count("Widest picture", "pixels", 320, 3840, "1,280") });
  for (const group of GROUPS) for (const [what, label, unit, unset, least, most] of group.limits)
    add(what, { label, kind: "number", unit: label === "CPUs" ? undefined : unit, beneath: String(unset), beneathSays: fmt(unset), refuses: count(label, unit, least, most, fmt(unset)) });
  add("codeTries", { label: "Most tries of a code send", kind: "select", options: Array.from({ length: 10 }, (_, at) => ({ value: String(at + 1), label: String(at + 1) })), beneath: "3", beneathSays: "3",
    help: "How many times purlis sends a chat's code to this pool's runner before it gives up, when the link drops during a send.", more: "Each try waits for the link to be back first. All the tries together, waits included, fit within Longest code send." });
  add("codeSource", { label: "Where history comes from", kind: "select", options: [{ value: "auto", label: "From the forge when it's faster" }, { value: "link", label: "Always over the link" }], beneath: "link", beneathSays: "Always over the link",
    help: "Where this pool's runners take a clone's history from: over the link, or from the forge where that is faster and allowed." });
}
const MADE: Record<string, string> = { "build-box:memory": "16384", "build-box:cpus": "8", "build-box:price": "0.42 EUR", "team-cluster:codeSendTime": "30" };
for (const [at, value] of Object.entries(MADE)) SET_LATER[`pool:${at}`] = value;

const setting = (id: string): RowDef => {
  const one = settingOf(id);
  return { id, words: [one.label, one.help, one.more, one.key, one.unit, ...(one.options ?? []).map((each) => each.label)].join(" "), set: (s) => isSet(s, id), draw: () => <SettingRow id={id} /> };
};
const plain = (id: string, name: string, help: string | undefined, value: ReactNode, words = ""): RowDef => ({ id, words: `${name} ${help ?? ""} ${words} ${typeof value === "string" ? value : ""}`, draw: () => <Row id={id} name={name} help={help}>{typeof value === "string" ? <span className="sf-said">{value}</span> : value}</Row> });
const show = (tab: string, row?: string) => { put({ tab }); if (row) setTimeout(() => stand(row, { take: true }), 60); else requestAnimationFrame(() => document.querySelector<HTMLElement>('.r2-head [role="tab"][aria-selected="true"]')?.focus()); };
const signedOf = (s: S, pool: Pool, name: string) => s.signed[key(pool.name, name)] ?? (pool.profiles.find((one) => one.name === name)!.signed ? "in" : "out");
const outOf = (s: S, pool: Pool) => pool.profiles.filter((one) => signedOf(s, pool, one.name) !== "in").map((one) => one.name);
const newerOn = (s: S, pool: Pool) => pool.newer === true && !s.updated.includes(pool.name);
const olderOn = (s: S, pool: Pool) => pool.older !== undefined && !s.removed.includes(key(pool.name, "older"));
export const tabsOf = (s: S, pool: Pool) => pool.tabs.filter((one) => one.id !== "older" || olderOn(s, pool));

/** What a pool needs, in its line of the list: the app's own order and words. */
export function needOf(s: S, pool: Pool): { says: string; needs?: boolean } {
  if (Object.keys(s.refused).some((id) => id.startsWith(`pool:${pool.name}:`))) return { says: "A value not saved", needs: true };
  if (outOf(s, pool).length > 0) return { says: "Sign-in needed", needs: true };
  if (olderOn(s, pool)) return { says: "Holds work", needs: true };
  if (newerOn(s, pool)) return { says: "Update available" };
  return { says: "Linked" };
}
const LATER = GROUPS.find((one) => one.later)!.limits;
/** The runner's own limits that differ from those it was made with. */
const waitingOf = (s: S, pool: Pool) => LATER.filter(([what]) => {
  const id = key(pool.name, what);
  return String(s.set[id] ?? "") !== String((s.replaced[pool.name] ?? MADE_AS[pool.name])[id] ?? "");
}).map(([what, label, unit]) => `${label} ${fmt(Number(valueOf(s, key(pool.name, what))))}${label === "CPUs" ? "" : ` ${unit}`}`);
const MADE_AS: Record<string, Record<string, string | undefined>> = Object.fromEntries(POOLS.map((pool) => [pool.name, Object.fromEntries(LATER.map(([what]) => [key(pool.name, what), MADE[`${pool.name}:${what}`]]))]));

/** The pool added on this page takes the name that was typed; it says what it was called, so that it stands. */
export function nameNew(name: string) {
  const pool = POOLS[2], was = pool.name;
  MADE_AS[name] = Object.fromEntries(LATER.map(([what]) => [key(name, what), undefined]));
  pool.name = name;
  return was;
}
/** One tab of one pool, as sheets. */
export function poolSheets(s: S, name: string, asked: string): Sheet[] {
  const pool = poolOf(name);
  const id = (what: string) => key(name, what);
  const tab = tabsOf(s, pool).some((one) => one.id === asked) ? asked : "overview";
  const waiting = waitingOf(s, pool);
  // Over every tab it is about: a change the runner has to be made again for.
  const held: Sheet[] = waiting.length === 0 ? [] : [{ title: "Waiting for this runner to be replaced", rows: [{ id: id("replace"), words: "Replace the runner waiting", draw: () => <Replace pool={pool} waiting={waiting} /> }] }];
  if (tab === "overview") {
    const out = outOf(s, pool);
    const todo: RowDef[] = [
      ...(out.length > 0 ? [plain(id("signed-out"), "Sign-in needed", `${out.join(" and ")} ${out.length === 1 ? "is" : "are"} signed out on this pool, so its chats can't start here.`, <Button onPress={() => show("profiles", id(`profile-${out[0]}`))}>Show profiles</Button>)] : []),
      ...(olderOn(s, pool) ? [plain(id("holds"), "Holds work", `An older runner holds work that is only there: ${pool.older!.holds[0]}. And ${pool.older!.holds.length - 1} more.`, <Button onPress={() => show("older")}>Show older runners</Button>)] : []),
      ...(newerOn(s, pool) ? [{ id: id("newer"), words: "Update available newer runner image", draw: () => <Update pool={pool} /> }] : []),
    ];
    const memory = Number(valueOf(s, id("memory")));
    return [
      ...(todo.length ? [{ title: "To do", rows: todo }] : []), ...held,
      { title: "About", rows: [
        plain(id("link"), "Link", undefined, "Linked"),
        plain(id("runner"), "Runner", undefined, newerOn(s, pool) ? "0.61.0" : "0.61.2, up to date"),
        plain(id("runs"), "Runs", undefined, <div className="r2-pair"><span className="sf-said">{RUNS[String(s.set[id("kind")] ?? (name === "build-box" ? "dev_lane" : "runner"))][1]}</span><Button size="sm" variant="ghost" aria-label={`Change what pool ${name} runs`} onPress={() => show("settings", id("kind"))}>Change</Button></div>, "Chats and code builds"),
        plain(id("resources"), "Resources", undefined, `${fmt(Number(valueOf(s, id("cpus"))))} CPUs, ${memory < 1024 ? `${memory} MiB` : `${Number((memory / 1024).toFixed(1))} GB`} of memory`),
        plain(id("suspends"), "Suspends", undefined, `After ${fmt(Number((Number(valueOf(s, id("suspendAfter"))) / 60).toFixed(1)))} hours without a link`),
      ] },
    ];
  }
  if (tab === "settings")
    return [
      ...held,
      { title: "Runner", rows: [{ id: id("kind"), words: "What it runs chats builds code My team's own image Rust Node compiler digest", draw: () => <Kind pool={pool} /> }, setting(id("price"))] },
      ...(pool.machine ? [
        { title: "Connection", says: `Nothing changes until you check the machine and trust it. On another machine than ${pool.machine}, the pool needs a new runner: its old one stays on ${pool.machine}.`, rows: [
          setting(id("route")), setting(id("identity")), { id: id("check"), words: "Check this machine trust key", draw: () => <Check pool={pool} /> }, setting(id("warms")),
        ] },
        { title: "Saved logins", rows: [{ id: id("who"), words: `Who can sign in to ${pool.machine} saved logins Only me, and people I trust with my logins`, draw: () => <Who pool={pool} /> }] },
      ] : []),
      ...(pool.cluster ? [{ title: "Connection", rows: [setting(id("kubeconfig")), setting(id("context"))] }] : []),
      { title: "Browsers on this pool", rows: [setting(id("frames")), setting(id("width"))] },
      { title: "Remove", bare: true, rows: [{ id: id("remove"), words: "Remove pool deletes its runner", draw: () => <Remove pool={pool} /> }] },
    ];
  if (tab === "limits")
    return [
      ...held,
      ...GROUPS.map((group): Sheet => ({ title: group.title, says: group.says, rows: [
        ...group.limits.map(([what]) => { const made = setting(id(what)); return { ...made, words: `${made.words} limits ${group.title}` }; }),
        ...(group.title === "Code" ? [setting(id("codeTries")), setting(id("codeSource"))] : []),
      ] })),
    ];
  if (tab === "profiles")
    return [{ title: "Profiles on this pool", says: "Each is kept on the runner, in a folder of its own with nothing of this machine's in it.", rows: [
      ...pool.profiles.filter((one) => !s.removed.includes(id(`profile-${one.name}`))).map((one): RowDef => ({ id: id(`profile-${one.name}`), words: `${one.name} ${one.harness} profile sign in signed out`, draw: () => <Profile pool={pool} name={one.name} harness={one.harness} /> })),
      { id: id("add-profile"), words: "Add a profile", draw: () => (
        <Row id={id("add-profile")} name="Another profile"><MenuTrigger><Button>Add a profile…</Button><Menu aria-label="Add a profile…"><MenuItem id="opencode" onAction={() => put({ told: { id: id("add-profile"), says: "Not drawn here" } })}>opencode (opencode)</MenuItem></Menu></MenuTrigger></Row>
      ) },
    ] }];
  return [{ title: "Older runners", says: "1 older runner keeps its chats until they end, then purlis removes it once their work and conversations are brought back.", rows: [{ id: id("older"), words: `Remove runner ${pool.older!.runner} holds work ${pool.older!.holds.join(" ")}`, draw: () => <Older pool={pool} /> }] }];
}

// ---- Rows with an act that asks first ----------------------------------------------------------------
function Asks({ name, of, title, says, main, danger, act, busy, busySays, children, then }: { name: string; of: string; title: string; says: string; main: string; danger?: boolean; act: () => void; busy?: boolean; busySays?: string; children: string; then?: { title: string; says: string; main: string } }) {
  // Two steps of one question: nothing goes before the last yes.
  const [asking, turn] = useState(0), ask = (on: boolean) => turn(on ? 1 : 0), second = asking === 2 && then ? then : undefined;
  return (
    <>
      <Stays of={of}><Button aria-label={`${children} ${name}`} pending={busy} pendingSays={busySays ?? "Working"} onPress={() => ask(true)}>{children}</Button></Stays>
      {asking > 0 && <AlertDialog key={asking} onClose={() => ask(false)} title={second?.title ?? title} description={<p>{second?.says ?? says}</p>} main={{ children: second?.main ?? main, ...(danger ? { variant: "danger" as const } : {}), onPress: () => { if (then && !second) return turn(2); ask(false); act(); } }} />}
    </>
  );
}
const REPLACE = "purlis makes a new runner held to this pool's limits, and new chats start there. Chats running now carry on on the old runner until they end: this interrupts none of them.";
function Replace({ pool, waiting }: { pool: Pool; waiting: string[] }) {
  const s = useSettings();
  const id = key(pool.name, "replace");
  const made = () => ({ [pool.name]: Object.fromEntries(LATER.map(([what]) => [key(pool.name, what), now().set[key(pool.name, what)]])) });
  return <Row id={id} name={waiting.join(", ")} help="Until then it runs as it was made."><Asks name={`of pool ${pool.name}`} of={id} title={`Replace pool ${pool.name}'s runner?`} says={REPLACE} main="Replace the runner" busy={s.work[id] !== undefined} busySays="Replacing" act={() => void save({ id, now: {}, was: {}, says: "The runner is replaced", undoable: false }).then((ok) => { if (!ok) return; put((was) => ({ replaced: { ...was.replaced, ...made() } })); setTimeout(() => stand(key(pool.name, "memory"), { or: key(pool.name, "link") }), 60); })}>Replace the runner…</Asks></Row>;
}
function Update({ pool }: { pool: Pool }) {
  const s = useSettings();
  const id = key(pool.name, "newer");
  return <Row id={id} name="Update available" help={`A newer runner image, of purlis 0.61.2. ${pool.name}'s runner still works with this version, so it keeps its sign-ins.`}><Asks name={`of pool ${pool.name}`} of={id} title={`Replace pool ${pool.name}'s runner?`} says={REPLACE.replace("a new runner held", "a new runner on the current image, held")} main="Replace the runner" busy={s.work[id] !== undefined} busySays="Updating" act={() => void save({ id, now: {}, was: {}, says: "The runner is up to date", undoable: false }).then((ok) => { if (!ok) return; put((was) => ({ updated: [...was.updated, pool.name] })); requestAnimationFrame(() => document.activeElement === document.body && document.querySelector<HTMLElement>('.r2-head [role="tab"][aria-selected="true"]')?.focus()); })}>Update runner…</Asks></Row>;
}
function Remove({ pool }: { pool: Pool }) {
  const says = pool.cluster ? "Removing the pool releases its claim in the cluster, and deletes its runner with everything chats left there. There is no undo."
    : `Removing the pool deletes its runner${pool.machine ? ` on ${pool.machine}` : ""}, with everything chats left there. There is no undo.`;
  const gone = () => {
    const left = POOLS.filter((one) => one.name !== pool.name && !now().removed.includes(one.name));
    put((was) => ({ removed: [...was.removed, pool.name], pool: left[0]?.name ?? "", tab: "overview", inPool: false, said: `Pool ${pool.name} is removed` }));
    setTimeout(() => (document.querySelector<HTMLElement>('.r2-pools [role="row"][aria-current]') ?? document.querySelector<HTMLElement>(".sf-page h1"))?.focus(), 250);
  };
  return <Row id={key(pool.name, "remove")} name="Remove this pool" help={says}><Asks name={pool.name} of={key(pool.name, "remove")} title={`Remove pool ${pool.name}?`} says={says} main="Remove pool" danger act={gone} then={pool.name === "harbour" ? { title: "Delete the 2 conversations on runner harbour-2?", says: "Nothing was removed yet. Move the docs to one folder, and Check the links: they are deleted with pool harbour and cannot be brought back. To keep them, cancel and keep the pool.", main: "Remove pool and conversations" } : undefined}>Remove pool…</Asks></Row>;
}
function Older({ pool }: { pool: Pool }) {
  const id = key(pool.name, "older");
  const { runner, holds } = pool.older!;
  return (
    <Row id={id} name={runner} help={`purlis can't bring ${holds.length} items back on its own, so the runner stays. To keep the work, copy it out of the runner's container with Docker.`} across={<ul className="sf-list">{holds.map((one) => <li key={one}><code>{one}</code></li>)}</ul>}>
      <Asks name={`runner ${runner}`} of={id} title={`Remove runner ${runner}?`} says={`It holds ${holds.length} items of work that are only there, and they are deleted with it. Pool ${pool.name} and its runner now stay as they are. There is no undo.`} main="Remove runner" danger then={{ title: `Delete the conversation on runner ${runner}?`, says: `Nothing was removed yet. Check the links is deleted with runner ${runner} and cannot be brought back. To keep it, cancel and keep the runner.`, main: "Remove runner and conversation" }} act={() => { put((was) => ({ removed: [...was.removed, id], tab: "overview" })); show("overview"); }}>Remove…</Asks>
    </Row>
  );
}

// ---- One of a few, each with a line on what it does: across the sheet --------------------------------
const RUNS: Record<string, readonly [string, string, string]> = {
  runner: ["Runs chats", "Chats", "purlis's image, with git, gh and glab. About 0.5 GB."],
  dev_lane: ["Runs chats and builds code", "Chats and code builds", "With Rust, Node and a C compiler too. About 2 GB."],
  team: ["My team's own image", "Your team's own image", "An image your team built that keeps the runner image contract."],
};
function Kind({ pool }: { pool: Pool }) {
  const s = useSettings();
  const id = key(pool.name, "kind");
  const is = String(s.set[id] ?? (pool.name === "build-box" ? "dev_lane" : "runner"));
  const [picked, pick] = useState(is);
  const work = s.work[id] !== undefined;
  const image = key(pool.name, "image");
  return (
    <Row
      id={id} name="What it runs" help={picked === is ? undefined : "New chats start on a new runner. Chats running now finish on the old one."}
      across={<>
        <RadioGroup aria-labelledby={`sf-${id}`} value={picked} isDisabled={work} onChange={pick}>{Object.entries(RUNS).map(([value, [says, , more]]) => <Radio key={value} value={value} description={more}>{says}</Radio>)}</RadioGroup>
        {picked === "team" && (
          <div className="r2-image">
            <label htmlFor={`${id}-image`}>Image, by digest</label>
            <TextField id={`${id}-image`} aria-describedby={`${id}-image-why`} placeholder="registry.example.com/team/runner@sha256:…" value={s.typed[image] ?? ""} isInvalid={s.refused[image] !== undefined} onChange={(words) => put((was) => ({ typed: { ...was.typed, [image]: words }, refused: Object.fromEntries(Object.entries(was.refused).filter(([each]) => each !== image)) }))} />
            <Why id={`${id}-image-why`} for={image} />
          </div>
        )}
      </>}
    >
      {picked === is ? null : (
        <Stays of={id}><div className="r2-pair"><Button variant="primary" pending={work} pendingSays="Changing" onPress={() => void (picked === "team" && !/@sha256:[0-9a-f]{8,}$/.test(s.typed[image] ?? "") ? save({ id: image, now: {}, was: {}, says: "", refusal: "Name the image by its digest, as registry.example.com/team/runner@sha256: and its sum." }) : save({ id, now: (all) => ({ set: { ...all.set, [id]: picked } }), was: {}, says: "Runner changed", undoable: false }).then((ok) => ok || pick(is)))}>Change runner</Button><Button onPress={() => { pick(is); forget(image); }}>Put back</Button></div></Stays>
      )}
    </Row>
  );
}
function Who({ pool }: { pool: Pool }) {
  const s = useSettings();
  const id = key(pool.name, "who");
  const is = String(s.set[id] ?? "mine");
  const [picked, pick] = useState(is);
  const forgets = picked === "not" && is === "mine";
  const keep = () => void save({ id, now: (all) => ({ set: { ...all.set, [id]: picked } }), was: {}, says: "Saved", undoable: false }).then((ok) => ok || pick(is));
  return (
    <Row
      id={id} name={`Who can sign in to ${pool.machine}?`}
      help={forgets ? `Saying others might sign in to ${pool.machine} forgets the logins you allowed on pool ${pool.name}. Each asks you again once you say only you sign in there.` : undefined}
      across={
        <RadioGroup aria-labelledby={`sf-${id}`} value={picked} onChange={pick}>
          <Radio value="not" description="Chats there never get your saved logins.">Others might, or I&apos;m not sure</Radio>
          <Radio value="mine" description={`Chats there may use your saved logins, each only when you allow it. If ${pool.machine}'s host key ever changes, this goes back to not sure.`}>Only me, and people I trust with my logins</Radio>
        </RadioGroup>
      }
    >
      {picked !== is && <Stays of={id}><div className="r2-pair"><Button pending={s.work[id] !== undefined} pendingSays="Saving" onPress={keep}>{forgets ? "Forget its logins" : "Save"}</Button><Button onPress={() => pick(is)}>Put back</Button></div></Stays>}
    </Row>
  );
}
/** Two boxes with one button: the one place where a value is not saved by itself. */
function Check({ pool }: { pool: Pool }) {
  const s = useSettings();
  const id = key(pool.name, "check");
  const [at, setAt] = useState<"rest" | "met" | "trusted">("rest");
  const work = s.work[id] !== undefined;
  const meet = () => { void save({ id, now: {}, was: {}, says: "The machine answered", undoable: false }).then((ok) => { if (ok) { setAt("met"); stand(id, { take: true }); } }); };
  const route = String(valueOf(s, key(pool.name, "route")));
  if (at === "met")
    return (
      <Row id={id} name={`The key at ${route}, ED25519`} help="Compare it with the one its own admin gives you." across={<p className="sf-target"><code>SHA256:Vw3u0eXAMPLEkeyInventedForThisPage7Qm2s1</code></p>}>
        <Stays of={id}><div className="r2-pair"><Button variant="grants" onPress={() => { setAt("trusted"); put({ said: "Trusted" }); }}>Trust this machine</Button><Button onPress={() => setAt("rest")}>Not it</Button></div></Stays>
      </Row>
    );
  return <Row id={id} name="Check this machine" help={at === "trusted" ? "The machine answered with the key you trust." : "Asks it for its key, and shows it to you to trust."}><Stays of={id}><Button pending={work} pendingSays="Checking" onPress={meet}>{at === "trusted" ? "Check again" : "Check this machine"}</Button></Stays></Row>;
}

// ---- A profile, and its sign-in under it ------------------------------------------------------------
function Profile({ pool, name, harness }: { pool: Pool; name: string; harness: string }) {
  const s = useSettings();
  const id = key(pool.name, `profile-${name}`);
  const at = signedOf(s, pool, name);
  const to = (next: "in" | "out" | "opening" | "browser") => put((was) => ({ signed: { ...was.signed, [key(pool.name, name)]: next }, said: next === "in" ? `${name} is signed in on pool ${pool.name}` : was.said }));
  const [gone, setGone] = useState<"remove" | "out" | null>(null);
  const open = () => { to("browser"); setTimeout(() => now().signed[key(pool.name, name)] === "browser" && to("in"), 2500); };
  return (
    <Row
      id={id} name={name} help={harness}
      menu={[{ id: "remove", says: `Remove from ${pool.name}`, act: () => setTimeout(() => setGone("remove"), 60) }]}
      across={at === "opening" || at === "browser" ? (
        <div className="r2-signin" role="group" aria-label={`Signing in ${name}`}>
          <p>{at === "browser" ? "Waiting for you in the browser. This goes on if you close Settings." : "Open the page and type this code there. It is good for 15 minutes."}</p>
          <p className="r2-code">QXRT-7MPL</p>
          <div className="r2-pair">{at === "opening" && <Stays of={id}><Button variant="primary" onPress={open}>Open the page</Button></Stays>}<Stays of={id}><Button onPress={() => to("out")}>Cancel</Button></Stays></div>
        </div>
      ) : undefined}
    >
      {at === "in" ? <div className="r2-pair"><span className="sf-said">Signed in</span><Stays of={id}><Button size="sm" variant="ghost" aria-label={`Sign out: ${name} on pool ${pool.name}`} onPress={() => setGone("out")}>Sign out</Button></Stays></div>
        : at === "out" ? <Stays of={id} css=".r2-across button"><Button aria-label={`Sign in: ${name} on pool ${pool.name}`} onPress={() => to("opening")}>Sign in</Button></Stays>
        : <span className="sf-said">Signing in</span>}
      {gone && <AlertDialog onClose={() => setGone(null)} title={gone === "remove" ? `Remove ${name} from pool ${pool.name}?` : `Sign ${name} out on pool ${pool.name}?`}
        description={<p>{gone === "remove" ? (at === "in" ? "Its sign-in on this pool goes with it. To use it here again, add it and sign in anew." : "It is not signed in on this pool, so no sign-in goes with it.") : "No chat with this profile starts on this pool until it is signed in again."}</p>}
        main={{ children: gone === "remove" ? "Remove profile" : "Sign out", variant: "danger", onPress: () => { setGone(null); if (gone === "out") return to("out"); put((was) => ({ removed: [...was.removed, id] })); setTimeout(() => stand(key(pool.name, "add-profile"), { take: true }), 250); } }} />}
    </Row>
  );
}
