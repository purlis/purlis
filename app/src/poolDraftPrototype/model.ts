// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * PROTOTYPE, throwaway, never merged. The made-up world, and what a draft is.
 * Nothing here reaches a cluster, Docker or a machine: work is a timer.
 */

export type Place = "here" | "remote" | "native" | "cluster";
export type SectionId =
  | "place"
  | "cluster"
  | "install"
  | "claim"
  | "machine"
  | "runner"
  | "add"
  | "signins"
  | "try";
export type PartId = "upstream" | "definitions" | "key" | "operator";
export type WorkKind =
  | "check"
  | "part:upstream"
  | "part:definitions"
  | "part:key"
  | "part:operator"
  | "claim"
  | "meet"
  | "runner"
  | "add"
  | "signin"
  | "try";

export type Work = { kind: WorkKind; since: number; lasts: number };
export type Fix = {
  label: string;
  act: "again" | "admin" | "open" | "copy";
  at?: SectionId;
  copy?: string;
};
export type Failure = { at: SectionId; title: string; why: string; said?: string; fix: Fix };

/** What the person chose, and what came of it. */
export type Draft = {
  id: string;
  place?: Place;
  /** Typed by the person. Without it the name is the suggested one, which follows the place. */
  named?: string;
  /** The suggested name, kept once given: made again only when the place it comes from changes. */
  suggest?: string;
  file?: string;
  context?: string;
  /** A pool the cluster has; undefined for a new one. */
  poolThere?: string;
  /** The operator key the admin gave, pasted: a public key. */
  key?: string;
  image?: string;
  machine?: string;
  trusted?: boolean;
  onlyMe?: boolean;
  runs: "chats" | "builds";
  memory: string;
  cpus: string;
  profiles: string[];
  skipped?: boolean;
  admin?: { ready?: boolean };
  /** Parts this draft installed, by cluster: what discarding it leaves there. */
  installed: Record<string, PartId[]>;
  /** A pool this draft made in a cluster. */
  madeThere: Record<string, string>;
  replaces?: string;
  // ---- read fresh, or held while purlis runs; never the stored truth ----
  checked?: string;
  met?: string;
  made?: boolean;
  signed: string[];
  took: Partial<Record<WorkKind, number>>;
  work?: Work;
  failed?: Failure;
  stopped?: string;
  stoppedAt?: SectionId;
  /** Structure C: goes on to the next act by itself. */
  running?: boolean;
};

export type Pool = { name: string; from: Draft; fresh?: boolean };

export const KEY = `ed25519:${"5f3c".repeat(16)}`;
export const FINGERPRINT = "SHA256:prototype-only-not-a-real-fingerprint-000000";
export const MEMORY = ["2 GB", "4 GB", "8 GB", "16 GB"];
export const CPUS = ["1", "2", "4", "8"];

export const FILES = [
  { file: "~/.kube/config", contexts: ["team-eks", "shared-gke"], current: "team-eks" },
  { file: "~/.kube/staging.yaml", contexts: ["staging"], current: "" },
];
/** What each made-up cluster has as purlis first reads it. */
export const CLUSTERS: Record<
  string,
  { version: string; ready: boolean; may: boolean; pools: string[] }
> = {
  "team-eks": { version: "v1.36.4", ready: false, may: true, pools: [] },
  "shared-gke": { version: "v1.37.1", ready: true, may: false, pools: ["platform", "research"] },
  staging: { version: "v1.36.2", ready: false, may: false, pools: [] },
};
export const MACHINES = [
  { id: "build-box", from: "Your SSH settings" },
  { id: "studio", from: "Your SSH settings" },
  { id: "linux-vm", from: "Your Docker contexts" },
];
export const PROFILES = [
  { id: "claude-work", name: "Claude Code, work" },
  { id: "codex", name: "Codex" },
];

export const PARTS: { id: PartId; name: string; line: string; usual: string; on: string }[] = [
  {
    id: "upstream",
    name: "agent-sandbox",
    line: "The project purlis's runners are built on, at the release it is tested on, v1.0.6.",
    usual: "Usually about 20 seconds",
    on: "its controller to start",
  },
  {
    id: "definitions",
    name: "purlis's definitions",
    line: "The kinds a team's pools and people's claims are, and the policies that hold who may use them.",
    usual: "Usually a few seconds",
    on: "the cluster to accept them",
  },
  {
    id: "key",
    name: "Signing key",
    line: "The key the operator vouches for each runner with. It's made in the cluster once, and never leaves it.",
    usual: "Usually a second or two",
    on: "the cluster to keep it",
  },
  {
    id: "operator",
    name: "Cluster operator",
    line: "The controller that makes each person's runners. purlis uses the image this version was released with.",
    usual: "Usually under a minute",
    on: "its pod to be ready, 0 of 1 so far",
  },
];
export const partKind = (id: PartId): WorkKind => `part:${id}`;

export const PLACES: Record<Place, { title: string; detail: string }> = {
  here: {
    title: "This machine",
    detail: "Docker on this machine runs your chats, each in its own container.",
  },
  remote: {
    title: "Another machine with Docker",
    detail:
      "A second Mac, a Linux box or a server, reached over SSH. Your chats keep running there while this machine sleeps.",
  },
  native: {
    title: "A Linux machine without Docker",
    detail:
      "Reached over SSH. Your chats run right on it, as your account there, with its tools and sign-ins.",
  },
  cluster: {
    title: "A Kubernetes cluster",
    detail:
      "Your team's cluster. Each chat gets its own pod, made for you alone by the cluster operator.",
  },
};

export const ORDER: Record<Place, SectionId[]> = {
  cluster: ["place", "cluster", "install", "claim", "signins", "try"],
  here: ["place", "runner", "signins", "try"],
  remote: ["place", "machine", "runner", "signins", "try"],
  native: ["place", "machine", "add", "try"],
};
export const TITLES: Record<SectionId, string> = {
  place: "Where chats run",
  cluster: "Cluster",
  install: "Install on the cluster",
  claim: "Pool in the cluster",
  machine: "Machine",
  runner: "Runner",
  add: "Install on the machine",
  signins: "Sign-ins",
  try: "Try it",
};

export const orderOf = (d: Draft): SectionId[] =>
  d.place === undefined ? ["place"] : ORDER[d.place];

export const partsOn = (d: Draft): PartId[] =>
  d.context === undefined
    ? []
    : CLUSTERS[d.context]?.ready || d.admin?.ready
      ? PARTS.map((one) => one.id)
      : (d.installed[d.context] ?? []);

export function isDone(d: Draft, id: SectionId): boolean {
  switch (id) {
    case "place":
      return d.place !== undefined;
    case "cluster":
      return d.context !== undefined && d.checked === d.context;
    case "install":
      return isDone(d, "cluster") && partsOn(d).length === PARTS.length;
    case "claim":
    case "runner":
    case "add":
      return d.made === true;
    case "machine":
      return d.trusted === true;
    case "signins":
      return d.made === true && (d.signed.length > 0 || d.skipped === true);
    case "try":
      return false;
  }
}

/** The first section that isn't done. */
export const currentOf = (d: Draft): SectionId => orderOf(d).find((id) => !isDone(d, id)) ?? "try";

export const WORK_AT: Record<WorkKind, SectionId> = {
  check: "cluster",
  "part:upstream": "install",
  "part:definitions": "install",
  "part:key": "install",
  "part:operator": "install",
  claim: "claim",
  meet: "machine",
  runner: "runner",
  add: "add",
  signin: "signins",
  try: "try",
};

export type SectionState =
  | "done"
  | "current"
  | "working"
  | "attention"
  | "waiting"
  | "skipped"
  | "later";

export const cannotInstall = (d: Draft): boolean =>
  d.context !== undefined &&
  d.checked === d.context &&
  !CLUSTERS[d.context]?.may &&
  partsOn(d).length < PARTS.length;

export function stateOf(d: Draft, id: SectionId): SectionState {
  if (d.work && WORK_AT[d.work.kind] === id) return "working";
  if (d.failed?.at === id) return "attention";
  if (id === "install" && d.admin && !d.admin.ready && !isDone(d, id)) return "waiting";
  if (id === "signins" && d.skipped && d.signed.length === 0 && d.made) return "skipped";
  if (isDone(d, id)) return "done";
  if (currentOf(d) !== id) return "later";
  return id === "install" && cannotInstall(d) ? "attention" : "current";
}

/** The machine or cluster a sentence names. */
export const whereOf = (d: Draft): string =>
  d.place === "cluster"
    ? (d.context ?? "the cluster")
    : d.place === "here"
      ? "this machine"
      : (d.machine ?? "the machine");

/** **The name purlis suggests**: from the place, and one no pool and no other draft has. */
export function suggested(d: Draft, taken: readonly string[]): string {
  const host = d.machine?.replace(/^.*@/, "");
  const base =
    d.place === undefined
      ? "New pool"
      : d.place === "here"
        ? "docker"
        : d.place === "cluster"
          ? (d.context ?? "cluster")
          : (host ?? (d.place === "native" ? "linux" : "remote"));
  if (!taken.includes(base)) return base;
  const join = d.place === undefined ? " " : "-";
  let n = 2;
  while (taken.includes(`${base}${join}${n}`)) n++;
  return `${base}${join}${n}`;
}

/** What each done section settled on. */
export function settled(d: Draft, id: SectionId): string {
  switch (id) {
    case "place":
      return d.place ? PLACES[d.place].title : "";
    case "cluster":
      return `${d.context}, from ${d.file}`;
    case "install":
      return d.context && (CLUSTERS[d.context]?.ready || d.admin?.ready)
        ? "On the cluster already, installed by your team"
        : `${PARTS.length} parts, installed from here`;
    case "claim":
      return d.poolThere
        ? `Your runner, from pool ${d.poolThere}`
        : `Your runner, from pool ${d.madeThere[d.context ?? ""] ?? "team"}, made here`;
    case "machine":
      return `${d.machine}, its key trusted`;
    case "runner":
      return `${d.runs === "chats" ? "Chats" : "Chats and code builds"}, ${d.cpus} CPUs, ${d.memory}`;
    case "add":
      return `purlis runs on ${d.machine}`;
    case "signins":
      return d.signed.length === 0
        ? "Skipped"
        : d.signed.map((one) => PROFILES.find((p) => p.id === one)?.name).join(" and ");
    case "try":
      return "";
  }
}

/** Why a section can't be opened yet, by the section before it. */
const OPENS: Partial<Record<SectionId, string>> = {
  cluster: "Opens once a cluster is chosen",
  install: "Opens once the cluster has what purlis needs",
  machine: "Opens once you trust the machine",
  claim: "Opens once your runner is made",
  runner: "Opens once the runner is made",
  add: "Opens once purlis runs on the machine",
  signins: "Opens once a profile is signed in, or you skip it",
};
export function opensWhen(d: Draft, id: SectionId): string {
  const order = orderOf(d);
  return OPENS[order[order.indexOf(id) - 1] ?? "place"] ?? "";
}

export type WorkSaid = { doing: string; usual: string; on?: string; stop: string };
export function workSaid(d: Draft, kind: WorkKind): WorkSaid {
  const part = PARTS.find((one) => partKind(one.id) === kind);
  if (part)
    return {
      doing: `Installing ${part.name} on ${d.context}`,
      usual: part.usual,
      on: part.on,
      stop: `purlis stopped waiting. What ${d.context} already took of ${part.name} stays there, and Install goes on from it.`,
    };
  switch (kind) {
    case "check":
      return {
        doing: `Looking at what ${d.context} has`,
        usual: "Usually a few seconds. This only reads",
        stop: `purlis stopped looking at ${d.context}. Nothing was changed.`,
      };
    case "claim":
      return {
        doing: `Making your runner on ${d.context}`,
        usual: "Usually under a minute. The first time, the cluster downloads the runner image",
        on: "the operator to vouch for it",
        stop: "purlis stopped waiting and took its claim back, so no runner is left on the cluster.",
      };
    case "meet":
      return {
        doing: `Reading ${d.machine}'s key`,
        usual: "Usually a second or two. Nothing is installed",
        stop: `purlis stopped. Nothing was changed on ${d.machine}.`,
      };
    case "runner":
      return {
        doing: `Downloading the runner image to ${whereOf(d)}`,
        usual: "Usually one to three minutes the first time, and seconds after that",
        stop: "The download stopped and no runner was made. What was downloaded is used the next time.",
      };
    case "add":
      return {
        doing: `Installing purlis on ${d.machine}`,
        usual: "Usually about a minute",
        on: "the copy to finish",
        stop: `purlis stopped, and removed the part it had copied to ${d.machine}.`,
      };
    case "signin":
      return {
        doing: "Waiting for you to sign in, in the page that opened in your browser",
        usual: "It goes on by itself once you have",
        stop: "The sign-in was given up. Nothing was kept of it.",
      };
    default:
      return {
        doing: `Starting a test chat on ${whereOf(d)}`,
        usual: "Usually about ten seconds",
        stop: "The test chat was ended.",
      };
  }
}

const LASTS: Record<WorkKind, number> = {
  check: 2500,
  "part:upstream": 5000,
  "part:definitions": 2000,
  "part:key": 1200,
  "part:operator": 6000,
  claim: 6000,
  meet: 1800,
  runner: 7000,
  add: 6000,
  signin: 4000,
  try: 4000,
};
export const begin = (d: Draft, kind: WorkKind, now: number): Draft => ({
  ...d,
  failed: undefined,
  stopped: undefined,
  work: { kind, since: now, lasts: LASTS[kind] },
});

export const nextPart = (d: Draft): WorkKind | undefined => {
  const part = PARTS.find((one) => !partsOn(d).includes(one.id));
  return part && partKind(part.id);
};

/** Whether the operator's key was made elsewhere, so the person has to confirm it. */
export const needsKey = (d: Draft): boolean =>
  d.place === "cluster" &&
  d.context !== undefined &&
  (CLUSTERS[d.context]?.ready === true || d.admin?.ready === true);
export const keyWrong = (d: Draft): string | undefined =>
  !d.key || d.key.replace(/\s/g, "").toLowerCase() === KEY
    ? undefined
    : "This isn't the key the pool names, so nothing was trusted. Ask your admin for the key of this cluster's operator.";
export const keyLacks = (d: Draft): boolean =>
  needsKey(d) && (!d.key || keyWrong(d) !== undefined);

/** Saved logins go only to a runner the person says is theirs alone (#4071, #6271). */
export const needsOnlyMe = (d: Draft): boolean =>
  (d.place === "cluster" || d.place === "remote") && !d.onlyMe;

/** The pools the cluster has for this person to claim a runner of. */
export const poolsOf = (d: Draft): string[] =>
  d.admin?.ready ? ["team"] : (CLUSTERS[d.context ?? ""]?.pools ?? []);

/** The one thing to run next, where nothing of the person's is missing. */
export function nextAct(d: Draft): WorkKind | undefined {
  switch (currentOf(d)) {
    case "install":
      return cannotInstall(d) ? undefined : nextPart(d);
    case "claim":
      return keyLacks(d) ? undefined : "claim";
    case "runner":
      return "runner";
    case "add":
      return "add";
    case "signins":
      return d.profiles.length > 0 && !needsOnlyMe(d) ? "signin" : undefined;
    case "try":
      return "try";
    default:
      return undefined;
  }
}

/** Work ended well: what it leaves on the draft, and what follows by itself. "pool" ends it. */
export function finish(d: Draft, now: number): Draft | "pool" {
  const work = d.work;
  if (!work) return d;
  const { kind } = work;
  const next: Draft = { ...d, work: undefined, took: { ...d.took, [kind]: now - work.since } };
  const part = PARTS.find((one) => partKind(one.id) === kind);
  if (part) {
    const on = d.context ?? "";
    next.installed = { ...d.installed, [on]: [...(d.installed[on] ?? []), part.id] };
    const more = nextPart(next);
    if (more) return begin(next, more, now);
  } else if (kind === "check") {
    next.checked = d.context;
    next.poolThere = poolsOf(next)[0];
  }
  else if (kind === "meet") next.met = d.machine;
  else if (kind === "signin") next.signed = d.profiles;
  else if (kind === "try") return "pool";
  else {
    next.made = true;
    if (kind === "claim" && !d.poolThere && d.context)
      next.madeThere = { ...d.madeThere, [d.context]: "team" };
  }
  if (d.running) {
    const act = nextAct(next);
    if (act) return begin(next, act, now);
    next.running = false;
  }
  return next;
}

/** How each kind of work fails here: the real reason, and one thing that helps. */
export function fail(d: Draft): Draft {
  if (!d.work) return d;
  const { kind } = d.work;
  return {
    ...d,
    work: undefined,
    running: false,
    failed: { at: WORK_AT[kind], ...failureOf(d, kind) },
  };
}
function failureOf(d: Draft, kind: WorkKind): Omit<Failure, "at"> {
  const part = PARTS.find((one) => partKind(one.id) === kind);
  if (part)
    return {
      title: `You may not install ${part.name} on ${d.context}`,
      why: "Your sign-in to the cluster has no right to add cluster roles, so trying again won't help. Your cluster's admin can install it, or give you the right.",
      said: 'clusterroles.rbac.authorization.k8s.io is forbidden: cannot create resource "clusterroles" at the cluster scope',
      fix: { label: "Send to your admin", act: "admin" },
    };
  switch (kind) {
    case "check":
      return {
        title: `Your sign-in to ${d.context} has run out`,
        why: `purlis reaches ${d.context} the way your kubeconfig says, through the aws command, and that sign-in has ended. Run this in a terminal. purlis looks again when you come back to this window.`,
        said: "The SSO session associated with this profile has expired.",
        fix: { label: "Copy command", act: "copy", copy: "aws sso login --profile team" },
      };
    case "claim":
      return {
        title: "The cluster couldn't download the runner image",
        why: `${d.context}'s nodes can't reach ghcr.io, where the image is. If your team keeps a copy in a registry of its own, give that address.`,
        said: "Failed to pull image: dial tcp: lookup ghcr.io: no such host",
        fix: { label: "Change the image", act: "open", at: "claim" },
      };
    case "meet":
      return {
        title: `${d.machine} didn't answer`,
        why: "Nothing answered on port 22 in 10 seconds. The machine may be asleep or on another network.",
        said: `ssh: connect to host ${d.machine} port 22: Operation timed out`,
        fix: { label: "Try again", act: "again" },
      };
    case "runner":
      return {
        title: `Docker on ${whereOf(d)} is out of disk space`,
        why: "The runner image needs 3.4 GB and Docker has 1.1 GB left. No runner was made. Remove images you don't use in Docker, then try again.",
        said: "write /var/lib/docker/tmp: no space left on device",
        fix: { label: "Try again", act: "again" },
      };
    case "add":
      return {
        title: `purlis can't stay running on ${d.machine}`,
        why: `${d.machine} was started without systemd, which purlis needs to keep chats running there. Nothing was left on it.`,
        said: "System has not been booted with systemd as init system (PID 1).",
        fix: { label: "Choose another machine", act: "open", at: "machine" },
      };
    case "signin":
      return {
        title: "The sign-in wasn't finished",
        why: "The page was closed before it ended, so no profile is signed in on this pool yet.",
        fix: { label: "Sign in again", act: "again" },
      };
    default:
      return {
        title: "The test chat didn't start",
        why:
          d.place === "native"
            ? `purlis answered on ${d.machine}, and Claude Code said it is signed out in your account there. Run claude there once and sign in, then try again.`
            : "The runner answered, and Claude Code said it is signed out there.",
        said: "Invalid API key. Run /login",
        fix:
          d.place === "native"
            ? { label: "Try again", act: "again" }
            : { label: "Change the sign-ins", act: "open", at: "signins" },
      };
  }
}

/** **What this draft put on clusters that purlis never takes away by itself.** */
export function leftOn(d: Draft): string[] {
  const out: string[] = [];
  for (const [on, parts] of Object.entries(d.installed))
    if (parts.length > 0)
      out.push(
        `On ${on}: ${parts.map((id) => PARTS.find((one) => one.id === id)?.name).join(", ")}. Others on the cluster may use what is installed.`,
      );
  for (const [on, pool] of Object.entries(d.madeThere))
    out.push(`On ${on}: pool ${pool}, which teammates can claim runners from.`);
  return out;
}

/** **What changing a section's answer undoes**, in words, before it happens. */
export type Undoes = { gone: string[]; stays: string[] };
export function undoes(d: Draft, at: SectionId): Undoes {
  const gone: string[] = [];
  const stays: string[] = [];
  const order = orderOf(d);
  const after = (id: SectionId) => order.indexOf(id) > order.indexOf(at);
  if (d.work && d.work.kind !== "check" && d.work.kind !== "meet")
    gone.push(`${workSaid(d, d.work.kind).doing} is stopped.`);
  if (d.made && (after("claim") || after("runner") || after("add")))
    gone.push(
      d.place === "native"
        ? `purlis is stopped and removed on ${d.machine}. Files chats left there stay.`
        : `The runner on ${whereOf(d)} is deleted.`,
    );
  if (d.made && (at === "claim" || at === "runner"))
    gone.push("The runner is made again, which takes about a minute.");
  if (d.signed.length > 0 && at !== "runner" && at !== "signins")
    gone.push("The sign-ins on that runner go with it.");
  if ((at === "place" || at === "cluster") && d.key) gone.push("The operator key you pasted is forgotten.");
  if (d.trusted && at === "place") gone.push(`purlis no longer trusts ${d.machine}'s key.`);
  if (d.trusted && at === "machine") gone.push(`${d.machine}'s key is no longer trusted.`);
  if (d.admin && !d.admin.ready) gone.push("purlis stops waiting for your admin.");
  if (at === "place" || at === "cluster") stays.push(...leftOn(d));
  if (at === "runner" && d.signed.length > 0) stays.push("The sign-ins on it.");
  return { gone, stays };
}

/** What a change to `at` clears after it. What was chosen for another place is kept. */
export function clearedAfter(d: Draft, at: SectionId): Draft {
  const next: Draft = {
    ...d,
    failed: undefined,
    stopped: undefined,
    work: undefined,
    running: false,
    made: false,
  };
  if (at !== "runner") {
    next.signed = [];
    next.skipped = false;
  }
  if (at === "place" || at === "cluster") {
    next.checked = undefined;
    next.key = undefined;
    next.poolThere = undefined;
    next.admin = undefined;
  }
  if (at === "place" || at === "machine") {
    next.trusted = false;
    next.met = undefined;
  }
  return next;
}

let counted = 0;
export const blank = (): Draft => ({
  id: `d${++counted}`,
  runs: "chats",
  memory: "4 GB",
  cpus: "2",
  profiles: ["claude-work"],
  installed: {},
  madeThere: {},
  signed: [],
  took: {},
});

/** What `pool-drafts.json` would keep of a draft: choices, never what was found. */
export function stored(d: Draft, name: string): unknown {
  return JSON.parse(
    JSON.stringify({
      id: d.id,
      ...(d.named ? { name: d.named } : { suggested: name }),
      place: d.place,
      cluster: d.context && {
        kubeconfig: d.file,
        context: d.context,
        pool: d.poolThere,
        operatorKey: d.key,
        image: d.image,
      },
      machine: d.machine && {
        route: `ssh://${d.machine}`,
        trusted: d.trusted ? FINGERPRINT : undefined,
      },
      owned: d.onlyMe,
      runner: { runs: d.runs, cpus: d.cpus, memory: d.memory },
      profiles: d.profiles,
      skipped: d.skipped ? ["signins"] : undefined,
      admin: d.admin,
      put:
        Object.keys(d.installed).length > 0
          ? { parts: d.installed, pools: d.madeThere }
          : undefined,
      pool: d.made ? name : undefined,
      replaces: d.replaces,
      work: d.work && { kind: d.work.kind },
      refused: d.failed && { at: d.failed.at, reason: d.failed.said ?? d.failed.title },
    }),
  ) as unknown;
}
