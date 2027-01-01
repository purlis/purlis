// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { CircleCheck, Circle, Loader2 } from "lucide-react";
import { useNow } from "../stateClock";
import type {
  ClusterPoolRow,
  NativeHostRow,
  NativeOlder,
  PoolChange,
  PoolImageKind,
  PoolLink,
  PoolRow,
  PoolVersion,
  ProjectNotHeld,
} from "../bindings";
import { Notice } from "../Notice";
import { useProjectsNotHeld } from "../notheld";
import {
  anotherEngineSaid,
  movedEngineSaid,
  askLink,
  askProfiles,
  changeShown,
  askVersion,
  markPoolOwned,
  markRemotePoolOwned,
  makeRunnerAgain,
  moveRunnerToThisVersion,
  removedSaid,
  removePool,
  rereadPools,
  profilesHeld,
  putAwayChange,
  runnerWorkOf,
  setPoolImageKind,
  setPoolOwnImage,
  teamImage,
  setPoolWarmsOnOpen,
  signedInThere,
  signInsMoveSaid,
  forgetPool,
  kindOfPool,
  dismissUnreachable,
  pickPool,
  pickPoolSetup,
  pickPoolTab,
  POOLS,
  startAddingAPool,
  KEPT,
  useHeldRunners,
  useKept,
  useNamedBy,
  usePoolSetupOpen,
  usePools,
  useRunnerChange,
  underWay,
  type HeldRunners,
  type KeptKind,
  type NamedBy,
  type PoolProfiles as ProfilesAsked,
  type Unreachable,
} from "../pools";
import type { LiveSetting, SettingsGroup } from "./groups";
import { Button, ButtonRow } from "../ui/button/Button";
import { AlertDialog } from "../ui/dialog/Dialog";
import { Badge } from "../ui/badge/Badge";
import { CheckList } from "../ui/checks/Checks";
import { Disclosure } from "../ui/disclosure/Disclosure";
import { Fact, Facts } from "../ui/card/Facts";
import { Form, TextField } from "../ui/field/Field";
import type { PageTab } from "../ui/tabs/PageTabs";
import { Radio, RadioGroup } from "../ui/choice/Radio";
import { Switch } from "../ui/choice/Switch";
import { PoolDiskGroup, PoolDiskLowHere, usePoolDisks, withDisk } from "./PoolDisk";
import { PoolBrowsers, PoolCluster, PoolConnection, PoolPrice } from "./PoolKept";
import { PoolLimits, ReplaceRunner } from "./PoolLimits";
import { NetworkPoliciesLine } from "../poolsetup/NetworkPolicies";
import { WhoCanSignIn } from "../poolsetup/WhoCanSignIn";
import { PoolProfiles } from "./PoolProfiles";
import { HostForge } from "./HostForge";
import {
  PoolDetail,
  PoolGroup,
  PoolInList,
  PoolRemoveRow,
  PoolsBeside,
  type PoolState,
  type PoolTabId,
} from "./PoolCard";
import { askSettingsAction, settingsPlace, useShownGroup } from "./links";
import { DEVICES_ID } from "../actions";
import { useSignInsHeld } from "./SignInsHeld";
import { notCheckedPoolSaid } from "../notChecked";
import { OlderRunners } from "./OlderRunners";
import { PoolSetup } from "../PoolSetup";

/**
 * **You › This machine › Pools** (#2679, the person's rulings of 2026-10-20), as a list and a
 * detail (#10265, the person's pick of variant C on #10240; `PoolCard.tsx`): the pools at the
 * start, each with what it needs in a line ({@link stateOf}), and one of them beside the list, in
 * tabs: **Overview**, its facts and what to do now; **Settings**, what can be changed, with Remove
 * at the end; **Profiles**; and **Older runners**, while there are some, each with Remove…
 * ({@link OlderRunners}, #10184). Under them,
 * Add a pool… and Add a cluster pool….
 *
 * **A new pool is set up here** (#10265, {@link PoolSetup}): New pool stands in the list while its
 * setup runs, and its steps are where the pool shown is. An existing pool has no setup to go
 * through again: everything it keeps is changed in its own tabs.
 * **Always listed** (the person's ruling of 2026-10-30, amending #2679's "nothing about pools
 * shows before the first is added" for Settings): with no pool kept, it says in plain words what a
 * pool is, and its Add a pool… goes where the palette's does.
 *
 * **Each pool's runner is asked once whether it answers with the key pinned for it**, as the
 * group comes on screen. One whose key changed is refused on every link, so it has a
 * Notice with Remove, which removes its runner whole, the pool with it. A runner that does not
 * answer says why, in Docker's or purlis's words.
 *
 * **A runner of another version than this machine's says so** ({@link runnerSaid}, #2749):
 * a pool of purlis's own image moves its new chats to a runner of this version on its own, and
 * its older runner keeps its chats until they end; a pool of your own image does not, so its
 * Overview says what to do.
 *
 * **An older runner that waits on a project says which, and what lets it go** ({@link owedSaid},
 * #5461): it stays until each project its chats ran for has brought back what they did there,
 * which only a project open in a window does.
 *
 * **A project a runner would not hold again is marked here** (#2846): a Notice on
 * the first pool listed that its chats run on, in the runner's own words (`<bdi>`, so they cannot turn the
 * sentence around them), until a hold of it is taken. One whose pool this machine cannot name
 * is marked under the list. Every command that needs the hold asks again and says why it was
 * refused; Dismiss puts the Notice away until the runner says otherwise.
 *
 * **Every Remove asks first** ({@link RemovePool}): it says what goes and that there is no undo,
 * and Remove pool removes it.
 *
 * **A cluster pool has a detail of its own** ({@link ClusterPoolEntry}, #3292, #4071): This is my own,
 * off until the person turns it on, and its cluster's pool,
 * context and namespace, the cluster operator key pinned as it was added, and Remove, which
 * deletes its claim. A changed runner key and a changed cluster operator key get the same Notice
 * with Remove ({@link KeyChangedNotice}): either refuses every link to its runner.
 *
 * **Each pool's limits fold under its Settings** ({@link PoolLimits}, #4285).
 *
 * **A runner removed outside purlis says so** ({@link RemovedNotice}, #4149): Docker has no
 * container of its id, so purlis no longer links to it, and it offers Make the runner
 * again, saying whether its home, with its sign-ins and kept work, is still there. A runner only
 * stopped or suspended is not removed: it resumes as before.
 */
export function poolsGroup(plane?: string, workspace?: string): SettingsGroup {
  return {
    id: POOLS,
    label: "Pools",
    help: "The pools on this machine. Each runs a runner paired with this machine: a container of its image on your Docker, held to its limits, or a runner claimed in your team's cluster.",
    sub: true,
    settings: [poolsList(plane, workspace)],
  };
}

export { POOLS };

/** What Remove deletes, said beside it at the end of a pool's Settings. */
export const removeSays = (machine: string | undefined): string =>
  machine === undefined
    ? "Removing the pool deletes its runner, with everything chats left there. There is no undo."
    : `Removing the pool deletes its runner on ${machine}, with everything chats left there. There is no undo.`;
/** The same of a cluster pool, whose claim is released. */
const CLUSTER_REMOVE_SAYS =
  "Removing the pool releases its claim in the cluster, and deletes its runner with everything chats left there. There is no undo.";

/** What Remove does to a machine that runs chats without Docker (#10266). */
const NATIVE_REMOVE_SAYS =
  "Removing the pool stops purlis on the machine, and every chat running there. Files chats left there stay. There is no undo.";

/** What the group says while this machine keeps no pool: what a pool is. */
const NO_POOL_YET =
  "No pool yet. A pool is a runner on your Docker, one claimed in your team's cluster, or a Linux machine you reach over SSH, that chats and browsers can move to. Add a pool… adds the first.";

/** Memory as a person says it: whole gigabytes where it is, else to a tenth, else in MiB. */
export function memorySaid(mib: number): string {
  return mib < 1024 ? `${mib} MiB` : `${Number((mib / 1024).toFixed(1))} GB`;
}

/** What a pool's runner is held to, in a line. The rest of its limits are in Settings. */
export function resourcesSaid({ limits }: PoolRow): string {
  const cpus = limits.cpus === "1" ? "1 CPU" : `${limits.cpus} CPUs`;
  return `${cpus} · ${memorySaid(limits.memory_mib)} of memory`;
}

/** What is said of a pool's link to its runner. */
function linkSaid(link: PoolLink | "asking" | undefined): string {
  if (link === undefined || link === "asking") return "Asking its runner…";
  switch (link.state) {
    case "linked":
      return "Linked";
    case "key_changed":
    case "operator_key_changed":
      return "Key changed";
    case "refused":
      return "Refused";
    case "host_key_changed":
      return "Host key changed";
    case "suspended":
      return "Suspended";
    case "removed":
      return "Removed outside purlis";
    case "on_another_engine":
      return "On another Docker engine";
    case "pin_changed":
      return "Machine not trusted";
    default:
      return "Not linked";
  }
}

/** Whether a profile kept on a pool's runner is signed out there. */
function signedOut(profiles: ProfilesAsked | undefined): string[] {
  return typeof profiles === "object" && "kept" in profiles
    ? profiles.kept
        .filter((one) => one.not_kept === null && one.standing === "signed-out")
        .map((one) => one.name)
    : [];
}

/** Whether an older runner of a pool holds work only the person can keep or let go. */
const holdsWork = (version: PoolVersion | undefined): boolean =>
  version !== undefined && (version.left.length > 0 || version.held > 0);

/** What work an older runner of pool `name` holds (#10265): the first thing it named, and how many
 *  more, or the conversations its chats left. */
export function heldWorkSaid(name: string, version: PoolVersion | undefined): string {
  const [first, ...rest] = version?.left ?? [];
  if (first === undefined)
    return `An older runner of pool ${name} holds conversations its chats left, which are only there.`;
  const more = rest.length === 0 ? "" : ` And ${rest.length} more.`;
  return `An older runner of pool ${name} holds work that is only there: ${first.replace(/\.$/, "")}.${more}`;
}

/**
 * **What a pool needs, in its line of the list** (#10265): the first of these that is so. A
 * change of its runner, then a link that isn't there, then a sign-in, work an older runner holds,
 * and a newer runner; Linked where it needs nothing.
 */
export function stateOf({
  link,
  version,
  profiles,
  change,
  work,
  removing = false,
}: {
  link: PoolLink | "asking" | undefined;
  version?: PoolVersion | undefined;
  /** Its profiles as its runner last answered. */
  profiles?: ProfilesAsked | undefined;
  change?: PoolChange | undefined;
  /** What Update runner, Replace the runner and Change runner came to ({@link runnerWorkOf}). */
  work?: { runs: boolean; failed: string | undefined };
  removing?: boolean;
}): PoolState {
  if (removing) return { tone: "run", says: "Removing…" };
  if (underWay(change) || work?.runs === true) return { tone: "run", says: "Changing its runner…" };
  if (link === undefined || link === "asking") return { tone: "run", says: linkSaid(link) };
  if (link.state === "suspended") return { tone: "wait", says: linkSaid(link) };
  if (link.state !== "linked") return { tone: "bad", says: linkSaid(link) };
  if (change?.at.state === "failed") return { tone: "bad", says: "Change failed" };
  if (work?.failed !== undefined) return { tone: "bad", says: work.failed };
  if (signedOut(profiles).length > 0) return { tone: "wait", says: "Sign-in needed" };
  if (holdsWork(version)) return { tone: "wait", says: "Holds work" };
  if (version?.newer === true) return { tone: "news", says: "Update available" };
  if (typeof profiles === "object" && "trouble" in profiles)
    return { tone: "wait", says: "Sign-ins not read" };
  return { tone: "ok", says: linkSaid(link) };
}

/**
 * **How long a pool's runner is left without a link before it suspends itself** (#3717): the
 * pool's time, unless its runner was made otherwise. A runner made before purlis suspended
 * runners never does, and one made with another time keeps that time.
 */
export function suspendSaid(pool: PoolRow, version: PoolVersion | undefined): string {
  const made = version?.suspends;
  if (made?.made === "never") return "Never: its runner was made before purlis suspended runners";
  if (made?.made === "after" && made.after !== pool.suspend_after) {
    return `After ${made.after} without a link from this machine, as its runner was made (the pool says ${pool.suspend_after})`;
  }
  return `After ${pool.suspend_after} without a link from this machine`;
}

/** What is said of a pool's runner's version, where it is not this machine's; nothing where it
 *  is. */
export function runnerSaid(version: PoolVersion | undefined, builds = false): string | undefined {
  if (version === undefined) return undefined;
  if (version.runner === null) {
    return `purlis could not read which version its runner runs, so it may not be ${version.desktop}: ${version.why ?? "it gave no reason"}`;
  }
  if (version.runner === version.desktop) return undefined;
  return !version.follows
    ? `Its runner runs purlis ${version.runner}, and this machine runs ${version.desktop}. Build your image from purlis ${version.desktop}, then give the pool its digest in its settings.`
    : version.named === false
      ? // The release came out without its image of the pool's kind (#2880, #9610): it stays.
        `Its runner runs purlis ${version.runner}, and this machine runs ${version.desktop}. The release of ${version.desktop} has no ${builds ? "image that builds code" : "runner image"}, so the pool does not move to ${version.desktop} and stays on its runner.`
      : version.newer
        ? // Its Notice says what Update runner does (#10066).
          `Its runner runs purlis ${version.runner}, and this machine runs ${version.desktop}.`
        : // An update keeps a runner that still works with this version (#10066).
          `Its runner runs purlis ${version.runner}, and this machine runs ${version.desktop}. The pool stays on its runner, with its sign-ins, until ${version.desktop} needs a newer one.`;
}

/** How many older runners a pool has, as its Older runners tab counts them. */
export function olderRunners(version: PoolVersion | undefined): number {
  if (version === undefined) return 0;
  const waits = version.left.length > 0 || version.owed.length > 0 || version.owed_why !== null;
  return Math.max(version.draining + version.held, version.not_checked.length, waits ? 1 : 0);
}

/** What is said of a pool's older runners, a line each: how many are kept, and until when. */
export function olderSaid(version: PoolVersion | undefined): string[] {
  if (version === undefined) return [];
  const lines: string[] = [];
  if (version.held > 0) {
    lines.push(
      version.held === 1
        ? "1 older runner holds its chats' conversations. purlis keeps it until you bring them back in Devices, or remove it here."
        : `${version.held} older runners hold their chats' conversations. purlis keeps them until you bring those back in Devices, or remove them here.`,
    );
  }
  if (version.draining > 0) {
    lines.push(
      version.draining === 1
        ? "1 older runner keeps its chats until they end, then purlis removes it once their work and conversations are brought back."
        : `${version.draining} older runners keep their chats until they end, then purlis removes them once their work and conversations are brought back.`,
    );
    // What they still wait on, as purlis last found it (#2865).
    if (version.waiting > 0) {
      lines.push(
        version.waiting === 1
          ? "1 chat still runs there."
          : `${version.waiting} chats still run there.`,
      );
    }
  }
  // Runners another desktop made on the same engine: only said, never touched (#7192).
  if (version.other_desktops != null) lines.push(`${version.other_desktops}.`);
  return lines;
}

/**
 * **What is said of the projects an older runner waits on** (#5461): a draining runner stays
 * until each project its chats ran for has brought back the work they saved on it, and only a project
 * open in a window does. Each is named, with what lets the runner go: an open one brings it back
 * on its own; a closed one says when it was last opened and that opening it brings the work back.
 * Removing the pool lets the runner go too, and the row says what that costs. Nothing where no
 * project is owed; why, where purlis could not read which are. `now` is in milliseconds.
 */
export function owedSaid(version: PoolVersion | undefined, now: number): string | undefined {
  if (version === undefined) return undefined;
  if (version.owed_why !== null) {
    return `purlis could not read which projects still have work on an older runner, so the runner stays: ${version.owed_why}`;
  }
  if (version.owed.length === 0) return undefined;
  // Two projects in folders of the same name are told apart by where they are.
  const owed = version.owed.map((one) => ({
    ...one,
    name: version.owed.some((other) => other.path !== one.path && other.name === one.name)
      ? one.path
      : one.name,
  }));
  const lines = [
    owed.length === 1
      ? `An older runner stays until project ${owed[0].name} brings back the work its chats saved on that runner.`
      : `An older runner stays until ${owed.length} projects bring back the work their chats saved on that runner: ${owed.map((one) => one.name).join(", ")}.`,
  ];
  for (const one of owed) {
    lines.push(
      one.open_now
        ? `${one.name} is open, so purlis brings it back on its own.`
        : `${one.name} is closed, and was last opened ${openedAgo(one.opened, now)}. Open ${one.name} to bring its work back.`,
    );
  }
  if (owed.some((one) => !one.open_now)) {
    lines.push(
      "Removing the pool lets the runner go now too, but anything not brought back is deleted with it.",
    );
  }
  return lines.join(" ");
}

/**
 * **The work an older runner holds that bringing work back does not reach** (ruled 2026-11-07): a
 * stash, a commit on no branch, a clone only on the runner, or one whose folder here was removed
 * or renamed. The runner stays. It is a count that opens to a list (#10240), and says what lets
 * the runner go: Remove… in the list above, which removes that runner alone.
 */
function HeldWork({ left }: { left: readonly string[] }) {
  if (left.length === 0) return null;
  const count = left.length === 1 ? "1 item" : `${left.length} items`;
  return (
    <PoolGroup title="An older runner holds work">
      <p className="ui-setting-help ui-text-secondary">
        {`purlis can't bring ${count} back on its own, so the runner stays. To keep the work, copy it out of the runner's container with Docker. Remove… above removes only that runner, and deletes the work with it.`}
      </p>
      <Disclosure size="sm" label={`What it holds: ${count}`}>
        <ul className="pool-held-work">
          {left.map((one) => (
            <li key={one}>
              <bdi>{one}</bdi>
            </li>
          ))}
        </ul>
      </Disclosure>
    </PoolGroup>
  );
}

/** When a project was last opened, `opened` in seconds since the epoch, in whole days before
 *  `now` in milliseconds, never calendar days: a clock that moved back is under a day. */
function openedAgo(opened: number, now: number): string {
  const days = Math.floor((now / 1000 - opened) / 86_400);
  if (days < 1) return "less than a day ago";
  if (days === 1) return "1 day ago";
  return `${days} days ago`;
}

/** Whether a pool's link says its runner is on a Docker engine that Docker no longer reaches. */
function linkOnAnotherEngine(link: PoolLink | "asking" | undefined): boolean {
  return (
    typeof link === "object" && (link.state === "on_another_engine" || link.state === "pin_changed")
  );
}

/** **The machine of a pool whose pin no longer holds** (#6270): removing it forgets it here. */
function untrustedOf(link: PoolLink | "asking" | undefined): string | undefined {
  return typeof link === "object" && link.state === "pin_changed" ? link.change.host : undefined;
}

/**
 * **Remove pool {name}?**, asked before any pool is removed: what goes, and that there is no
 * undo. Cancel changes nothing. It is the one question Pools settings and the Devices view ask.
 *
 * **It names what goes back to this machine** (#4678, the person's ruling of 2026-11-02): each
 * project and workspace that names the pool, by name, which removing it sets to This machine
 * (ADR 0078, D-4536-3). Where none does, it says nothing of them. Remove pool waits for the
 * read, and where purlis could not read them it says what is true of any, and why.
 *
 * **It names the runners that may hold conversations, and then asks again** (#4860, D-4860-1):
 * each older runner kept with its chats' conversations, or not yet read, whose conversations go
 * with the pool, and a second question, as Discard asks one, before they do. With none, it is one
 * question. `onRemove` is told the runners it named, and a runner that may hold one and was not
 * named removes nothing.
 */
export function RemovePool({
  name,
  kind = "docker",
  elsewhere = false,
  untrusted,
  onRemove,
  onCancel,
}: {
  name: string;
  /** A cluster pool's claim is deleted, and its runner with it (#3292). On a machine that runs
   *  chats without Docker purlis stops, and its files stay (#10266). */
  kind?: KeptKind;
  /** Its runner is on a Docker engine that Docker no longer reaches (#4325): nothing there goes. */
  elsewhere?: boolean;
  /** **Its machine, which isn't the one trusted any more** (#6270): nothing is sent there, so the
   *  pool is forgotten here and its runner stays there. Asked as `elsewhere`. */
  untrusted?: string;
  onRemove: (discarding: readonly string[]) => void;
  onCancel: () => void;
}) {
  const named = useNamedBy(name);
  // Nothing is read of a machine no longer trusted: its runners stay there, discarded by none.
  const held = useHeldRunners(name, kind !== "docker" || untrusted !== undefined);
  const [again, setAgain] = useState(false);
  const discarding = held.state === "read" ? held.held : [];
  // Each ask is a dialog of its own, so the second opens with the keyboard on its Cancel and not
  // on the button the first was answered with: two presses never discard.
  if (again)
    return (
      <AlertDialog
        key="again"
        onClose={onCancel}
        title={
          elsewhere
            ? `Forget the conversations on ${runnersSaid(discarding)}?`
            : `Delete the conversations on ${runnersSaid(discarding)}?`
        }
        description={
          <p className="came-back ui-text-secondary">
            {elsewhere
              ? `They stay on the Docker engine that Docker doesn't reach now, but purlis forgets them with pool ${name} and can no longer bring them back. To keep them, cancel and keep the pool.`
              : `They are deleted with pool ${name} and cannot be brought back. To keep them, cancel and keep the pool.`}
          </p>
        }
        main={{
          children: elsewhere
            ? "Remove pool and forget conversations"
            : "Remove pool and conversations",
          variant: "danger",
          onPress: () => onRemove(discarding),
        }}
      />
    );
  return (
    <AlertDialog
      key="first"
      onClose={onCancel}
      title={`Remove pool ${name}?`}
      description={
        <>
          <p className="came-back ui-text-secondary">
            {untrusted !== undefined
              ? `${untrusted} isn't the machine you trusted any more, so purlis sends nothing to ${untrusted}: its runner's container and home stay there, with everything chats left in them. purlis forgets the pool here, and says how to remove them on ${untrusted}. There is no undo.`
              : elsewhere
                ? "Its runner is on another Docker engine, which Docker doesn't reach now, so its container and home stay there, with everything chats left in them. purlis forgets the pool, and says what to remove once Docker points back. There is no undo."
                : kind === "native"
                  ? "purlis stops on that machine, with every chat running there, and this machine is taken out of its peers. Files chats left there stay. If the machine doesn't answer, the pool is forgotten here and purlis says what to run there. There is no undo."
                  : kind === "cluster"
                    ? "Its runner's claim is deleted from your team's cluster, and its runner with it, with everything chats left there, and this machine is taken out of the runner's peers. There is no undo."
                    : "Its runner's container and home are removed from your Docker, with everything chats left in them, and this machine is taken out of the runner's peers. There is no undo."}
          </p>
          <HeldLine held={held} elsewhere={elsewhere} />
          <NamedByLine named={named} />
        </>
      }
      // Pressed only once the question names what goes back (#4678) and what is discarded (#4860).
      main={{
        children: discarding.length > 0 ? "Remove pool…" : "Remove pool",
        variant: "danger",
        onPress: () => (discarding.length > 0 ? setAgain(true) : onRemove([])),
        // eslint-disable-next-line purlis/button-at-work -- the question is still being read: what the press lacks, not that it is at work
        isDisabled: named.state === "reading" || held.state === "reading",
      }}
    />
  );
}

/** `runner a`, or `runners a, b and c`. */
function runnersSaid(runners: readonly string[]): string {
  return runners.length < 2
    ? `runner ${runners.join("")}`
    : `runners ${runners.slice(0, -1).join(", ")} and ${runners[runners.length - 1]}`;
}

/**
 * What Remove pool's question says of the older runners that hold, or may hold, their chats'
 * conversations, which go with the pool (#4860).
 */
function HeldLine({ held, elsewhere }: { held: HeldRunners; elsewhere: boolean }) {
  const said = useId();
  if (held.state === "reading") return null;
  if (held.state === "trouble")
    return (
      <p className="came-back ui-text-secondary">
        {"purlis could not read whether its older runners still hold chats' conversations: "}
        <bdi>{held.why}</bdi>
        {". If one does, nothing is removed, and purlis says so."}
      </p>
    );
  if (held.held.length === 0) return null;
  return (
    <>
      <p className="came-back ui-text-secondary pool-named-lead" id={said}>
        {elsewhere
          ? "These older runners may still hold conversations from chats that ran on them. Removing the pool means purlis can no longer bring those conversations back:"
          : "These older runners may still hold conversations from chats that ran on them. Removing the pool deletes those conversations:"}
      </p>
      <ul className="came-back ui-text-secondary pool-named-by" aria-labelledby={said}>
        {held.held.map((runner) => (
          <li key={runner}>
            {"Runner "}
            <bdi>{runner}</bdi>
          </li>
        ))}
      </ul>
    </>
  );
}

/** What Remove pool's question says of the projects and workspaces that name the pool. */
function NamedByLine({ named }: { named: NamedBy }) {
  const said = useId();
  // The one local file is read in a moment: nothing is said before it is.
  if (named.state === "reading") return null;
  if (named.state === "trouble")
    return (
      <p className="came-back ui-text-secondary">
        {
          "Workspaces and projects set to run on it go back to this machine. purlis could not read which: "
        }
        <bdi>{named.why}</bdi>
      </p>
    );
  if (named.named.length === 0) return null;
  return (
    <>
      <p className="came-back ui-text-secondary pool-named-lead" id={said}>
        These go back to this machine:
      </p>
      <ul className="came-back ui-text-secondary pool-named-by" aria-labelledby={said}>
        {named.named.flatMap((one) => [
          ...(one.project
            ? [
                <li key={`${one.path}\0p`}>
                  {"Project "}
                  <bdi>{one.name}</bdi>
                  {", and the workspaces that follow it"}
                </li>,
              ]
            : []),
          ...one.workspaces.map((workspace) => (
            <li key={`${one.path}\0w\0${workspace}`}>
              {"Workspace "}
              <bdi>{workspace}</bdi>
              {" in "}
              <bdi>{one.name}</bdi>
            </li>
          )),
        ])}
      </ul>
    </>
  );
}

/** What a pool's warming says, for its machine `host`, on or off (#7866). */
export function warmsSaid(host: string, on: boolean): string {
  return on
    ? `When a project that runs chats here opens, purlis connects to ${host} and checks its engine, so the first chat starts sooner.`
    : `purlis connects to ${host} only when a chat needs it, so the first chat after a project opens waits for the connection.`;
}

/**
 * **Whether a pool over SSH warms as a project that uses it opens** (#7866, #7186 Q5): on by
 * default, its connection opened and its engine checked ahead of the first chat; off, nothing
 * reaches its machine until a chat needs it.
 */
export function WarmsOnOpen({
  host,
  on,
  onSet,
}: {
  host: string;
  on: boolean;
  onSet: (on: boolean) => Promise<void>;
}) {
  const said = useId();
  return (
    <>
      <Switch
        isSelected={on}
        aria-describedby={said}
        onChange={(now) => {
          void onSet(now);
        }}
      >
        {`Connect to ${host} when a project opens`}
      </Switch>
      <p className="ui-setting-help ui-text-secondary" id={said}>
        {warmsSaid(host, on)}
      </p>
    </>
  );
}

/** What a pool is moved to: one of purlis's two images, or a team's own by its digest (#10265). */
type RunsTo = { kind: PoolImageKind; image?: string | null | undefined };

/** What a pool runs, as its choice names it. */
type Runs = PoolImageKind | "team";

const RUNS_SAID: Record<Runs, string> = {
  runner: "runs chats",
  dev_lane: "runs chats and builds code",
  team: "runs your team's own image",
};

const runsOf = ({ kind, image }: RunsTo): Runs => (image ? "team" : kind);

/**
 * **Which image a pool runs** (#9610, #10265): purlis's that runs chats, purlis's that builds
 * code too, or a team's own by its digest. A change is made on a press: a runner of the other image is made beside the old one,
 * which keeps its chats until they end, then goes, as after an update.
 */
export function PoolImageChoice({
  name,
  builds,
  team,
  change,
  asking,
  onChange,
}: {
  name: string;
  builds: boolean;
  /** The team's own image it runs, or nothing where it runs one of purlis's. */
  team?: string | undefined;
  /** The change of its runner that runs, or how the last one ended (#10241). */
  change?: PoolChange | undefined;
  /** A change was asked for, and has not begun yet. */
  asking: boolean;
  onChange: (to: RunsTo) => void;
}) {
  const now: Runs = team !== undefined ? "team" : builds ? "dev_lane" : "runner";
  const signedIn = signedInThere(usePools().profiles[name]);
  const runs = underWay(change);
  // The kind picked and not changed to yet: kept as the person looks at another tab or pool.
  const [picked, pick] = useKept<Runs | undefined>(name, "image.picked", undefined);
  const [typed, type] = useKept<string | undefined>(name, "image.typed", undefined);
  const wanted = picked ?? (runs && change !== undefined ? runsOf(change) : now);
  const image = typed ?? (runs ? change?.image : undefined) ?? team ?? "";
  // What the pool runs changed, here or in another window: the choice is what it runs now.
  useEffect(() => {
    if (picked === now) pick(undefined);
  }, [picked, now, pick]);
  useEffect(() => {
    if (typed !== undefined && typed.trim() === team) type(undefined);
  }, [typed, team, type]);
  const changing = asking || runs;
  const other = wanted !== now || (wanted === "team" && image.trim() !== team);
  const ready = !changing && (wanted !== "team" || image.trim() !== "");
  const go = () => {
    if (!ready || !other) return;
    onChange(wanted === "team" ? { kind: "runner", image: image.trim() } : { kind: wanted });
  };
  return (
    <>
      <RadioGroup
        aria-label={`What pool ${name} runs`}
        value={wanted}
        isDisabled={changing}
        onChange={(to) => pick(to === "dev_lane" || to === "team" ? to : "runner")}
      >
        <Radio value="runner" description="purlis's image, with git, gh and glab. About 0.5 GB.">
          Runs chats
        </Radio>
        <Radio value="dev_lane" description="With Rust, Node and a C compiler too. About 2 GB.">
          Runs chats and builds code
        </Radio>
        <Radio
          value="team"
          description="An image your team built that keeps the runner image contract."
        >
          My team&apos;s own image
        </Radio>
      </RadioGroup>
      {wanted === "team" && (
        <Form
          className="pool-kept-form"
          onSubmit={(event) => {
            // The browser's own submit would load the window anew.
            event.preventDefault();
            go();
          }}
        >
          <TextField
            label="Image, by digest"
            value={image}
            onChange={type}
            isDisabled={changing}
            placeholder="registry.example.com/team/runner@sha256:…"
            help="purlis checks it keeps the contract before it changes anything. It never updates a team's image itself."
          />
        </Form>
      )}
      {other && (
        <>
          <p className="ui-setting-help ui-text-secondary">
            {`New chats start on a new runner. Chats running now finish on the old one. ${signInsMoveSaid(signedIn)}`}
          </p>
          <ButtonRow size="sm">
            <Button
              variant="primary"
              unavailable={!ready}
              pending={changing}
              pendingSays="Changing…"
              onPress={go}
            >
              Change runner
            </Button>
          </ButtonRow>
        </>
      )}
    </>
  );
}

/** The tab whose Notice says a refused update or replacement. */
const SAID_ON: ReadonlyMap<string, PoolTabId> = new Map<string, PoolTabId>([
  ["Update failed", "overview"],
  ["Replace failed", "settings"],
]);

/**
 * **How a change of pool `name`'s runner ended, where nothing on screen says it**: on a pool that
 * is not the one shown, or an update or a replacement refused while its own tab is not. `tab` is
 * the shown pool's, or none for another pool.
 */
export function endedUnseen(
  name: string,
  {
    change,
    failed,
    tab,
  }: { change: PoolChange | undefined; failed: string | undefined; tab: PoolTabId | undefined },
): string | undefined {
  if (tab === undefined && change?.at.state === "done") return `Pool ${name}: Runner changed.`;
  if (tab === undefined && change?.at.state === "failed") return `Pool ${name}: Change failed.`;
  if (failed === undefined) return undefined;
  const at = SAID_ON.get(failed);
  // A refused change of image has its Notice over every tab of its pool.
  if (tab !== undefined && (at === undefined || at === tab)) return undefined;
  return `Pool ${name}: ${failed}.`;
}

/** What a pool says of the change of its runner that runs (#10241). */
export function changeRunsSaid(name: string, { kind, image: own, at }: PoolChange): string {
  const image = own
    ? "your team's image, and checking it"
    : kind === "dev_lane"
      ? "the image that builds code, about 2 GB"
      : "the image that runs chats, about 0.5 GB";
  const step =
    at.state === "pulling"
      ? `getting ${image}. This can take a few minutes.`
      : "making the new runner and moving the pool to it. This can take a few minutes.";
  return `Changing pool ${name}'s runner: ${step} It goes on if you close Settings. Update runner waits until it ends.`;
}

/**
 * **Where the change of a pool's runner has got to, and how it ended** (#10241): the image being
 * pulled, with its size, then the runner being made, then a Notice that it is done, or why it is
 * not, with Try again, until the person puts it away. It stands over the pool's tabs, so it is
 * seen and heard from each.
 */
function RunnerChangeSaid({
  name,
  change,
  onTryAgain,
}: {
  name: string;
  change: PoolChange;
  onTryAgain: () => void;
}) {
  if (underWay(change))
    return (
      <div className="pool-change">
        <p className="ui-setting-help ui-text-secondary" role="status">
          {changeRunsSaid(name, change)}
        </p>
        <ChangeSteps change={change} />
      </div>
    );
  const putAway = () => putAwayChange(name, change.id);
  return change.at.state === "failed" ? (
    <NotChangedNotice name={name} why={change.at.why} onTryAgain={onTryAgain} onDismiss={putAway} />
  ) : (
    <Notice cause={`pool-image-changed:${name}`} tone="news" onDismiss={putAway}>
      {`Pool ${name} now ${RUNS_SAID[runsOf(change)]}. New chats start on its new runner.`}
    </Notice>
  );
}

/** **A pool's runner was not changed**: why, and Try again. */
function NotChangedNotice({
  name,
  why,
  onTryAgain,
  onDismiss,
}: {
  name: string;
  why: string;
  onTryAgain: () => void;
  onDismiss: () => void;
}) {
  return (
    <Notice
      cause={`pool-image-not-changed:${name}`}
      tone="trouble"
      fixes={[{ label: "Try again", onPress: onTryAgain }]}
      onDismiss={onDismiss}
    >
      {`purlis couldn't change pool ${name}'s runner: ${why}`}
    </Notice>
  );
}

/** **The steps of a runner's change** (#10240): the ones done, the one under way, the ones left. */
function ChangeSteps({ change }: { change: PoolChange }) {
  const steps = [
    change.image
      ? "Get the image and check it"
      : `Get the image, ${change.kind === "dev_lane" ? "about 2 GB" : "about 0.5 GB"}`,
    "Make the new runner",
    "Start new chats on it",
  ];
  const at = change.at.state === "pulling" ? 0 : 1;
  return (
    <ol className="pool-change-steps" aria-label="Steps of the change">
      {steps.map((step, n) => (
        <li key={step} aria-current={n === at ? "step" : undefined}>
          {n < at ? (
            <CircleCheck aria-hidden size={16} />
          ) : n === at ? (
            <Loader2 aria-hidden size={16} className="spinning" />
          ) : (
            <Circle aria-hidden size={16} />
          )}
          <span>{step}</span>
        </li>
      ))}
    </ol>
  );
}

/** A pool's tabs, with how many of its profiles are signed out and of its older runners. */
function tabsOf(out: number, older?: number): readonly (PageTab & { id: PoolTabId })[] {
  return [
    { id: "overview", label: "Overview" },
    { id: "settings", label: "Settings" },
    out === 0
      ? { id: "profiles", label: "Profiles" }
      : { id: "profiles", label: "Profiles", count: out, countSaid: `${out} signed out` },
    ...(older === undefined
      ? []
      : [
          {
            id: "older" as const,
            label: "Older runners",
            // None of its own, only another desktop's to say of: no count.
            ...(older === 0
              ? {}
              : {
                  count: older,
                  countSaid: older === 1 ? "1 older runner" : `${older} older runners`,
                }),
          },
        ]),
  ];
}

/** **Profiles signed out on a pool** (#10240), on its Overview, with the way to sign them in. */
function SignedOutNotice({
  pool,
  names,
  onShow,
}: {
  pool: string;
  names: readonly string[];
  onShow: () => void;
}) {
  if (names.length === 0) return null;
  return (
    <Notice
      cause={`pool-signed-out:${pool}`}
      tone="attention"
      fixes={[{ label: "Show profiles", onPress: onShow }]}
    >
      {names.length === 1
        ? `${names[0]} is signed out on pool ${pool}. A chat on it does not start there until you sign it in.`
        : `${names.length} profiles are signed out on pool ${pool}: ${names.join(", ")}. A chat on one does not start there until you sign it in.`}
    </Notice>
  );
}

/** A change of a pool's image that purlis refused to begin: to which, and why. */
type ImageRefused = { to: RunsTo; why: string };

function PoolEntry({
  pool,
  link,
  version,
  change,
  asked,
  removing,
  remaking,
  remade,
  tab,
  onTab,
  onAsk,
  onMakeAgain,
  notHeld,
  profiles,
  plane,
  linkFrames,
  unreachable,
  onForget,
  onDismissUnreachable,
}: {
  pool: PoolRow;
  link: PoolLink | "asking" | undefined;
  version: PoolVersion | undefined;
  /** The change of its runner that runs, or how the last one ended (#10241). */
  change: PoolChange | undefined;
  /** Its profiles as its runner last answered. */
  asked: ProfilesAsked | undefined;
  removing: boolean;
  /** Its runner is being made again (#4149). */
  remaking: boolean;
  /** What Make the runner again did, once it did. */
  remade: string | undefined;
  tab: PoolTabId;
  onTab: (tab: PoolTabId) => void;
  /** Asks whether to remove it. */
  onAsk: () => void;
  /** Makes its runner again, once it was removed outside purlis (#4149). */
  onMakeAgain: () => void;
  /** The marks of projects whose chats run on it. */
  notHeld: ReactNode;
  /** This machine's profiles on its runner (#2049). */
  profiles: ReactNode;
  plane: string | undefined;
  /** How a pool's browsers are watched where nothing is set (#3297). */
  linkFrames: { frames: number | undefined; width: number | undefined };
  /** Why its machine didn't answer its last Remove, and which machine that is. */
  unreachable: Unreachable | undefined;
  /** Forgets it on this machine without contacting its machine. */
  onForget: () => void;
  onDismissUnreachable: () => void;
}) {
  const owed = owedSaid(version, useNow());
  const [refused, setRefused] = useState<string>();
  // The tab a Notice's button showed, for the keyboard to land on.
  const [landing, land] = useState<PoolTabId>();
  // The older runners' tab goes with the last of them, and the keyboard to the tab shown then.
  const olderGone = useCallback(() => land("overview"), []);
  const show = (to: PoolTabId) => {
    land(to);
    onTab(to);
  };
  const showOn = (on: string, to: PoolTabId) => (on === pool.name ? show(to) : pickPool(on, to));
  const [askingImage, setAskingImage] = useKept(pool.name, "image.asking", false);
  const [imageRefused, setImageRefused] = useKept<ImageRefused | undefined>(
    pool.name,
    KEPT.imageRefused,
    undefined,
  );
  const changeImage = (to: RunsTo) => {
    setAskingImage(true);
    setImageRefused(undefined);
    const begun = to.image
      ? setPoolOwnImage(pool.name, to.image)
      : setPoolImageKind(pool.name, to.kind);
    void begun.then((why) => {
      setAskingImage(false);
      setImageRefused(why === undefined ? undefined : { to, why });
    });
  };
  const signInDraft = useKept<boolean | undefined>(pool.name, "who.draft", undefined);
  /** Who can sign in to its other machine (#6271): what lets its runner receive saved logins. */
  const answer = (owned: boolean) =>
    markRemotePoolOwned(pool.name, owned, pool.pin ?? "").then(setRefused);
  // While its pin no longer holds, nothing is sent there whatever was answered (#6270): the page
  // doesn't say only the person signs in there, and Check and trust again asks anew.
  const pinChanged = typeof link === "object" && link.state === "pin_changed";
  const builds = pool.image_kind === "dev_lane";
  const team = teamImage(pool);
  const machine = typeof pool.machine === "string" ? pool.machine : undefined;
  const older = olderRunners(version);
  const olderLines = olderSaid(version);
  // A runner that is gone is made again, on this version's image: nothing about an update of it, or
  // that it still works, is so.
  const gone = typeof link === "object" && link.state === "removed";
  const said = gone ? undefined : runnerSaid(version, builds);
  const out = gone ? [] : signedOut(asked);
  const overview = () => (
    <>
      {pool.unfinished === true && (
        <p className="ui-setting-help ui-text-secondary">
          {`No chat has started on ${pool.name} yet. Sign a profile in under Profiles, then choose ${pool.name} as you start a chat.`}
        </p>
      )}
      {!gone && (
        <NewerRunnerNotice
          name={pool.name}
          version={version}
          plane={plane}
          changing={underWay(change)}
        />
      )}
      <SignedOutNotice pool={pool.name} names={out} onShow={() => show("profiles")} />
      {holdsWork(version) && (
        <Notice
          cause={`pool-holds-work:${pool.name}`}
          tone="attention"
          fixes={[{ label: "Show older runners", onPress: () => show("older") }]}
        >
          {heldWorkSaid(pool.name, version)}
        </Notice>
      )}
      <Facts aria-label={`About pool ${pool.name}`}>
        <Fact label="Link">{linkSaid(link)}</Fact>
        <Fact label="Runner">
          {gone
            ? "Removed"
            : version === undefined
              ? "Asking its runner…"
              : (version.runner ?? "Not read")}
          {!gone && version !== undefined && version.runner === version.desktop && (
            <Badge variant="ok">Up to date</Badge>
          )}
        </Fact>
        <Fact label="Runs">
          {team !== undefined
            ? "Your team's own image"
            : builds
              ? "Chats and code builds"
              : "Chats"}
          <Button
            size="sm"
            variant="ghost"
            aria-label={`Change what pool ${pool.name} runs`}
            onPress={() => show("settings")}
          >
            Change
          </Button>
        </Fact>
        {team !== undefined && (
          <Fact label="Image">
            <code>{pool.image}</code>
          </Fact>
        )}
        <Fact label="Resources">{resourcesSaid(pool)}</Fact>
        <Fact label="Suspends">{suspendSaid(pool, version)}</Fact>
      </Facts>
      {said !== undefined && <p className="ui-setting-help ui-text-secondary">{said}</p>}
      <PoolDiskGroup pool={pool.name} />
    </>
  );
  const settings = () => (
    <>
      {/* Which image it runs (#9610, #10265): purlis moves a team's own only on this press. */}
      <PoolGroup title="What it runs">
        <PoolImageChoice
          name={pool.name}
          builds={builds}
          team={team}
          change={change}
          asking={askingImage}
          onChange={changeImage}
        />
      </PoolGroup>
      {/* A pool on another machine is the person's only by their answer (#6271). */}
      {machine !== undefined && !pinChanged && (
        <WhoCanSignIn
          host={machine}
          owned={pool.owned === true}
          over={pool.over === "tls" ? "tls" : "ssh"}
          onSave={answer}
          forgetsLoginsOf={pool.name}
          inSettings
          draft={signInDraft}
        />
      )}
      {/* Where it is reached, and what it is trusted by (#6270, #10265). A pool over SSH opens its
          connection as a project that uses it opens (#7866). */}
      {machine !== undefined && (
        <PoolConnection pool={pool.name} host={machine} plane={plane}>
          {typeof pool.warms_on_open === "boolean" && (
            <WarmsOnOpen
              host={machine}
              on={pool.warms_on_open}
              onSet={(on) => setPoolWarmsOnOpen(pool.name, on).then(setRefused)}
            />
          )}
        </PoolConnection>
      )}
      {refused !== undefined && (
        <Notice
          cause={`pool-answer-not-kept:${pool.name}`}
          tone="trouble"
          onDismiss={() => setRefused(undefined)}
        >
          {`purlis couldn't keep your answer for ${machine ?? pool.name}: ${refused}`}
        </Notice>
      )}
      <PoolPrice pool={pool} />
      <PoolBrowsers pool={pool} defaults={linkFrames} />
      <PoolLimits pool={pool.name} plane={plane} />
      <PoolRemoveRow says={removeSays(machine)}>
        <RemoveButton name={pool.name} removing={removing} onAsk={onAsk} />
      </PoolRemoveRow>
    </>
  );
  const olderPanel = () => (
    <>
      <OlderRunners pool={pool.name} older={version?.older ?? []} onGone={olderGone} />
      {olderLines.map((line) => (
        <p key={line} className="ui-setting-help ui-text-secondary">
          {line}
        </p>
      ))}
      {owed !== undefined && <p className="ui-setting-help ui-text-secondary">{owed}</p>}
      {version?.not_checked.map((one) => (
        <p key={`not-checked:${one.runner}`} className="ui-setting-help ui-text-secondary">
          {notCheckedPoolSaid(one.runner, one.left)}
        </p>
      ))}
      <HeldWork left={version?.left ?? []} />
      {holdsWork(version) && plane !== undefined && (
        <ButtonRow size="sm">
          <Button onPress={() => askSettingsAction(plane, DEVICES_ID)}>Show devices</Button>
        </ButtonRow>
      )}
    </>
  );
  return (
    <PoolDetail
      name={pool.name}
      where={machine === undefined ? "Docker on this machine" : `Docker on ${machine}`}
      tabs={tabsOf(out.length, older > 0 || olderLines.length > 0 ? older : undefined)}
      tab={tab}
      onTab={onTab}
      landing={landing}
      onLanded={() => land(undefined)}
      standing={
        <>
          <KeyChangedNotice name={pool.name} link={link} removing={removing} onRemove={onAsk} />
          {unreachable !== undefined && (
            <UnreachableNotice
              name={pool.name}
              host={unreachable.host}
              why={unreachable.why}
              answers={unreachable.answers}
              removing={removing}
              onForget={onForget}
              onRemove={onAsk}
              onDismiss={onDismissUnreachable}
            />
          )}
          {typeof link === "object" && link.state === "removed" && (
            <RemovedNotice
              name={pool.name}
              homeKept={link.home_kept}
              remaking={remaking}
              onMakeAgain={onMakeAgain}
            />
          )}
          {typeof link === "object" &&
            link.state === "on_another_engine" &&
            (machine === undefined ? (
              <p className="ui-setting-help ui-text-secondary">{anotherEngineSaid(pool.name)}</p>
            ) : (
              <MovedNotice
                name={pool.name}
                host={machine}
                remaking={remaking}
                onMakeAgain={onMakeAgain}
              />
            ))}
          {imageRefused !== undefined ? (
            <NotChangedNotice
              name={pool.name}
              why={imageRefused.why}
              onTryAgain={() => changeImage(imageRefused.to)}
              onDismiss={() => setImageRefused(undefined)}
            />
          ) : (
            change !== undefined && (
              <RunnerChangeSaid
                name={pool.name}
                change={change}
                onTryAgain={() => changeImage(change)}
              />
            )
          )}
          {remade !== undefined && <p className="ui-setting-help ui-text-secondary">{remade}</p>}
          {/* Its Notice says why already, where its machine didn't answer a Remove. */}
          {unreachable === undefined && <LinkWhy link={link} />}
          <PoolDiskLowHere pool={pool.name} tab={tab} onShow={showOn} />
          {/* Its Notice, with Check and trust again, stands in the window's Notices (#6270). */}
          {typeof link === "object" && link.state === "pin_changed" && (
            <p className="ui-setting-help ui-text-secondary">{link.change.said}</p>
          )}
          {notHeld}
        </>
      }
    >
      {(id) =>
        id === "overview"
          ? overview()
          : id === "settings"
            ? settings()
            : id === "profiles"
              ? profiles
              : olderPanel()
      }
    </PoolDetail>
  );
}

/** Why a pool's runner does not link, in Docker's or purlis's words, where the link says why. */
function LinkWhy({ link }: { link: PoolLink | "asking" | undefined }) {
  return typeof link === "object" &&
    (link.state === "down" || link.state === "refused" || link.state === "host_key_changed") ? (
    <p className="ui-setting-help ui-text-secondary">{link.why}</p>
  ) : null;
}

/** Remove pool…, which asks first ({@link RemovePool}). */
function RemoveButton({
  name,
  removing,
  onAsk,
}: {
  name: string;
  removing: boolean;
  onAsk: () => void;
}) {
  return (
    <Button
      size="sm"
      variant="danger"
      aria-label={`Remove pool ${name}`}
      pending={removing}
      pendingSays="Removing pool…"
      onPress={onAsk}
    >
      Remove pool…
    </Button>
  );
}

/**
 * **A newer runner image is available** (#10066, the person's ruling of 2026-12-20): an update
 * keeps a runner that still works with this version, with the sign-ins in its home, so the row
 * says a newer image is there and offers Update runner. That makes a runner of it beside the old
 * one: new chats start there and ask to sign in there, and chats running now finish on the old
 * one, whose sign-ins follow once they end.
 */
export function NewerRunnerNotice({
  name,
  version,
  plane,
  changing = false,
}: {
  name: string;
  version: PoolVersion | undefined;
  plane: string | undefined;
  /** Its runner is being changed already, so Update runner waits; the row says so (#10241). */
  changing?: boolean;
}) {
  const [asking, setAsking] = useState(false);
  // Kept for the pool, so how it ended is said whatever the person looked at meanwhile.
  const [updating, setUpdating] = useKept(name, KEPT.updating, false);
  const [refused, setRefused] = useKept<string | undefined>(name, KEPT.updateRefused, undefined);
  if (version?.newer !== true) return null;
  const update = () => {
    setAsking(false);
    setUpdating(true);
    setRefused(undefined);
    void moveRunnerToThisVersion(name, plane).then((why) => {
      setUpdating(false);
      setRefused(why);
    });
  };
  return (
    <>
      <Notice
        cause={`pool-newer-runner:${name}`}
        tone={refused === undefined ? "news" : "trouble"}
        fixes={[
          { label: "Update runner…", onPress: () => setAsking(true), busy: updating || changing },
        ]}
        onDismiss={refused === undefined ? undefined : () => setRefused(undefined)}
      >
        {refused === undefined
          ? `A newer runner image, of purlis ${version.desktop}, is available. Pool ${name}'s runner still works with this version, so it keeps its sign-ins. Update runner starts new chats on a runner of ${version.desktop}, where they ask you to sign in until nothing on the old runner is left to finish or bring back.`
          : `purlis couldn't update pool ${name}'s runner: ${refused}`}
      </Notice>
      {asking && (
        <ReplaceRunner
          pool={name}
          onCurrentImage
          onCancel={() => setAsking(false)}
          onReplace={update}
        />
      )}
    </>
  );
}

/**
 * **A pool's runner key, or its cluster operator key, changed** (#3292): either refuses every
 * link to its runner, so the row says which, with Remove.
 */
function KeyChangedNotice({
  name,
  link,
  removing,
  onRemove,
}: {
  name: string;
  link: PoolLink | "asking" | undefined;
  removing: boolean;
  onRemove: () => void;
}) {
  if (typeof link !== "object") return null;
  if (link.state !== "key_changed" && link.state !== "operator_key_changed") return null;
  return (
    <Notice
      cause={`pool-key-changed:${name}`}
      tone="trouble"
      fixes={[{ label: "Remove", onPress: onRemove, busy: removing }]}
    >
      {link.state === "key_changed"
        ? `Pool ${name}'s runner answered with another key than the one this machine paired with, so purlis no longer links to it. Remove it, then add the pool again.`
        : `Pool ${name}'s cluster now names another cluster operator key than the one this machine pinned, so purlis no longer links to its runner. Check the new key with your cluster's admin, then remove the pool and add it again.`}
    </Notice>
  );
}

/**
 * **Remove found a pool's machine doesn't answer**: nothing was removed, so the row says why and
 * offers Forget it here, which forgets the pool on this machine without contacting the machine,
 * and says plainly what stays there. What stays, by name, and how to remove it there, is said
 * once it is forgotten.
 */
export function UnreachableNotice({
  name,
  host,
  why,
  answers = false,
  removing,
  onForget,
  onRemove,
  onDismiss,
}: {
  name: string;
  host: string;
  why: string;
  /** The machine answered, and refused (#7187): Remove, which cleans it, stays beside Forget. */
  answers?: boolean;
  removing: boolean;
  onForget: () => void;
  onRemove?: () => void;
  onDismiss: () => void;
}) {
  return (
    <Notice
      cause={`pool-unreachable:${name}`}
      tone="trouble"
      fixes={[
        { label: "Forget it here", onPress: onForget, busy: removing },
        ...(answers && onRemove !== undefined
          ? [{ label: "Remove", onPress: onRemove, busy: removing }]
          : []),
      ]}
      onDismiss={onDismiss}
    >
      {answers ? answeringSaid(name, host, why) : unreachableSaid(name, host, why)}
    </Notice>
  );
}

/** What {@link UnreachableNotice} says of pool `name` on `host`, which didn't answer for `why`. */
export const unreachableSaid = (name: string, host: string, why: string) =>
  `${why} Nothing was removed. Forget it here forgets pool ${name} on this machine without contacting ${host}. Whatever may be left on ${host} stays there: its runner's container and home volume, the browsers it ran, and the logins given on it. ${host} still lists this machine as the runner's peer. purlis then says the commands that remove them on ${host}. There is no undo.`;

/** What {@link UnreachableNotice} says of pool `name` on `host`, which answered but refused, for
 *  `why` (#7187): Remove tries to clean it, Forget it here does not contact it. */
export const answeringSaid = (name: string, host: string, why: string) =>
  `${why} Nothing was removed. ${host} answers, so Remove can still try to clean it. Forget it here forgets pool ${name} on this machine without contacting ${host}. Whatever may be left on ${host} stays there: its runner's container and home volume, the browsers it ran, and the logins given on it. ${host} still lists this machine as the runner's peer. There is no undo.`;

/** What marking a cluster pool as the person's own means (#4071): who else can read its runner. */
const MY_OWN_SAID =
  "Your cluster's admins, whoever holds the node or its storage, and anyone else allowed into this runner's pod can read what it holds, the vault values, tokens and logins purlis sends it among them. Turn this on only if you accept that. It stays off until you do, and purlis sends this runner nothing while it is off. Each vault value or token still asks you when it is sent. Your profiles, with their settings, go to it and sign in there while this is on. Either needs the cluster to vouch for the runner at that moment.";

/** What an unmarked cluster pool's row says of profiles (#3819): none goes there until it is marked. */
export const notMarkedSaid = (pool: string) =>
  `Your profiles go to pool ${pool}'s runner, and sign in there, only once you turn on This is my own.`;

/**
 * **A pool's runner was removed outside purlis** (#4149): Docker has no container of its id, so
 * no link to it comes back. The Notice says whether its home went too, with Make the runner
 * again.
 */
export function RemovedNotice({
  name,
  homeKept,
  remaking,
  onMakeAgain,
}: {
  name: string;
  homeKept: boolean;
  remaking: boolean;
  onMakeAgain: () => void;
}) {
  return (
    <Notice
      cause={`pool-runner-removed:${name}`}
      tone="trouble"
      fixes={[{ label: "Make the runner again", onPress: onMakeAgain, busy: remaking }]}
    >
      {removedSaid(name, homeKept)}
    </Notice>
  );
}

/** **A pool on another machine has no runner on the engine it is reached at** (#10265): Make the
 *  runner again makes one there. */
function MovedNotice({
  name,
  host,
  remaking,
  onMakeAgain,
}: {
  name: string;
  host: string;
  remaking: boolean;
  onMakeAgain: () => void;
}) {
  return (
    <Notice
      cause={`pool-runner-elsewhere:${name}`}
      tone="trouble"
      fixes={[{ label: "Make the runner again", onPress: onMakeAgain, busy: remaking }]}
    >
      {movedEngineSaid(name, host)}
    </Notice>
  );
}

/** **A cluster pool** (#3292): where it is claimed, whether it is the person's own, and Remove. */
function ClusterPoolEntry({
  pool,
  link,
  asked,
  removing,
  tab,
  onTab,
  onAsk,
  notHeld,
  profiles,
}: {
  pool: ClusterPoolRow;
  link: PoolLink | "asking" | undefined;
  /** Its profiles as its runner last answered. */
  asked: ProfilesAsked | undefined;
  removing: boolean;
  tab: PoolTabId;
  onTab: (tab: PoolTabId) => void;
  /** Asks whether to remove it. */
  onAsk: () => void;
  /** The marks of projects whose chats run on it. */
  notHeld: ReactNode;
  /** Its profiles (#3819), drawn only while it is marked as the person's own. */
  profiles: ReactNode;
}) {
  const said = useId();
  const [refused, setRefused] = useState<string | undefined>();
  const out = pool.owned ? signedOut(asked) : [];
  const [landing, land] = useState<PoolTabId>();
  const overview = () => (
    <>
      <SignedOutNotice
        pool={pool.name}
        names={out}
        onShow={() => {
          land("profiles");
          onTab("profiles");
        }}
      />
      <Facts aria-label={`About pool ${pool.name}`}>
        <Fact label="Link">{linkSaid(link)}</Fact>
        <Fact label="Runner">Set by the cluster</Fact>
        <Fact label="Cluster">{pool.context}</Fact>
        <Fact label="Namespace">{pool.namespace}</Fact>
        <Fact label="Claimed from">{pool.pool}</Fact>
        <Fact label="Operator key">
          <code>{pool.operator_key}</code>
        </Fact>
      </Facts>
      <CheckList aria-label={`Network policies of pool ${pool.name}`}>
        <NetworkPoliciesLine check={pool.network} pool={pool.name} />
      </CheckList>
      <PoolDiskGroup pool={pool.name} />
    </>
  );
  const settings = () => (
    <>
      <PoolGroup title="Trust">
        <Switch
          isSelected={pool.owned}
          aria-describedby={said}
          onChange={(owned) => {
            void markPoolOwned(pool.name, owned).then(setRefused);
          }}
        >
          This is my own
        </Switch>
        <p className="ui-setting-help ui-text-secondary" id={said}>
          {MY_OWN_SAID}
        </p>
        {refused !== undefined && (
          <p className="ui-setting-help ui-text-secondary" role="alert">
            {refused}
          </p>
        )}
      </PoolGroup>
      <PoolCluster pool={pool} />
      <PoolLimits pool={pool.name} />
      <PoolRemoveRow says={CLUSTER_REMOVE_SAYS}>
        <RemoveButton name={pool.name} removing={removing} onAsk={onAsk} />
      </PoolRemoveRow>
    </>
  );
  return (
    <PoolDetail
      name={pool.name}
      where={`Cluster pool in ${pool.context}, namespace ${pool.namespace}`}
      tabs={tabsOf(out.length)}
      tab={tab}
      onTab={onTab}
      landing={landing}
      onLanded={() => land(undefined)}
      standing={
        <>
          <KeyChangedNotice name={pool.name} link={link} removing={removing} onRemove={onAsk} />
          <LinkWhy link={link} />
          <PoolDiskLowHere
            pool={pool.name}
            tab={tab}
            onShow={(on, to) => {
              if (on !== pool.name) return pickPool(on, to);
              land(to);
              onTab(to);
            }}
          />
          {notHeld}
        </>
      }
    >
      {(id) =>
        id === "settings" ? (
          settings()
        ) : id === "profiles" ? (
          pool.owned ? (
            profiles
          ) : (
            <p className="ui-setting-help ui-text-secondary">{notMarkedSaid(pool.name)}</p>
          )
        ) : (
          overview()
        )
      }
    </PoolDetail>
  );
}

/** What is said of an older version of purlis that still runs on a machine without Docker
 *  (#10451): what it waits for, as purlis last found it. */
export function olderVersionSaid({ version, chats }: NativeOlder): string {
  // Its chats have ended, and its service there is yet to be taken back.
  if (chats === 0) return `purlis ${version} has no chats left, so it stops soon.`;
  const until =
    chats === null ? "its chats end" : chats === 1 ? "its 1 chat ends" : `its ${chats} chats end`;
  return `purlis ${version} still runs until ${until}. New chats start on the newer version.`;
}

/** **A machine that runs chats without Docker** (#10266): where it is, whether it answers, how it
 *  is reached, changed in place (#10265), the forge tokens it holds (#10267), its limits, as a
 *  Docker pool's are (#10847), its profiles, signed in there as a Docker pool's are, and Remove. */
function NativeHostEntry({
  pool,
  plane,
  link,
  asked,
  profiles,
  removing,
  tab,
  onTab,
  onAsk,
  notHeld,
}: {
  pool: NativeHostRow;
  plane: string | undefined;
  link: PoolLink | "asking" | undefined;
  /** Its profiles as it last answered. */
  asked: ProfilesAsked | undefined;
  /** Its profiles (#10267), as a Docker pool's are drawn. */
  profiles: ReactNode;
  removing: boolean;
  tab: PoolTabId;
  onTab: (tab: PoolTabId) => void;
  /** Asks whether to remove it. */
  onAsk: () => void;
  /** The marks of projects whose chats run on it. */
  notHeld: ReactNode;
}) {
  const out = signedOut(asked);
  const [landing, land] = useState<PoolTabId>();
  return (
    <PoolDetail
      name={pool.name}
      where={`Linux machine without Docker, ${pool.route}`}
      tabs={tabsOf(out.length)}
      tab={tab}
      onTab={onTab}
      landing={landing}
      onLanded={() => land(undefined)}
      standing={
        <>
          <KeyChangedNotice name={pool.name} link={link} removing={removing} onRemove={onAsk} />
          <LinkWhy link={link} />
          <PoolDiskLowHere
            pool={pool.name}
            tab={tab}
            onShow={(on, to) => {
              if (on !== pool.name) return pickPool(on, to);
              land(to);
              onTab(to);
            }}
          />
          {notHeld}
        </>
      }
    >
      {(id) =>
        id === "settings" ? (
          <>
            <PoolConnection pool={pool.name} host={pool.route} plane={plane} native />
            <HostForge key={plane} pool={pool.name} plane={plane} />
            <PoolLimits pool={pool.name} plane={plane} />
            <PoolRemoveRow says={NATIVE_REMOVE_SAYS}>
              <RemoveButton name={pool.name} removing={removing} onAsk={onAsk} />
            </PoolRemoveRow>
          </>
        ) : id === "profiles" ? (
          profiles
        ) : (
          <>
            <SignedOutNotice
              pool={pool.name}
              names={out}
              onShow={() => {
                land("profiles");
                onTab("profiles");
              }}
            />
            <Facts aria-label={`About pool ${pool.name}`}>
              <Fact label="Link">{linkSaid(link)}</Fact>
              <Fact label="Machine">{pool.route}</Fact>
              <Fact label="Its key">
                <code>{pool.fingerprint}</code>
              </Fact>
              {/* An older kernel's (#10268): said by the core, as the command line says it. */}
              {pool.rules_off != null && <Fact label="Sandbox">{pool.rules_off}</Fact>}
              {pool.older?.map((one) => (
                <Fact key={one.version} label="Older version">
                  {olderVersionSaid(one)}
                </Fact>
              ))}
            </Facts>
            <PoolDiskGroup pool={pool.name} />
          </>
        )
      }
    </PoolDetail>
  );
}

/** **A Docker pool's line in the list**, which watches a change of its runner to its end (#10241),
 *  whichever pool is shown. */
function DockerPoolInList({
  pool,
  plane,
  state,
  current,
  onPick,
}: {
  pool: PoolRow;
  plane: string | undefined;
  state: (change: PoolChange | undefined) => PoolState;
  current: boolean;
  onPick: () => void;
}) {
  const change = useRunnerChange(pool, plane);
  return <PoolInList name={pool.name} state={state(change)} current={current} onPick={onPick} />;
}

/** The Notice of a project the runner its chats run on would not hold. */
export function NotHeldNotice({
  name,
  root,
  why,
  onDismiss,
}: {
  name: string;
  root: string;
  why: string;
  onDismiss: () => void;
}) {
  return (
    <Notice cause={`project-not-held:${root}`} tone="trouble" onDismiss={onDismiss}>
      The runner that {name}&apos;s chats run on does not hold {name}, so no chat starts or answers
      there. purlis asks it again the next time you start or use a chat in {name}. The runner said:{" "}
      <bdi>{why}</bdi>
    </Notice>
  );
}

const poolsList = (plane: string | undefined, workspace: string | undefined): LiveSetting => ({
  id: `${POOLS}.list`,
  label: "Pools on this machine",
  // With no pool, the group says what one is instead (the person's ruling of 2026-10-30).
  help: "",
  useControl: function usePoolsList() {
    const now = usePools();
    // Read again as the page opens and as the person comes back to the window: a pool is listed
    // from the moment it is kept, whatever step its setup stopped at and wherever it was made, in
    // another window or by `purlis pool add` in a terminal (#10265).
    useEffect(() => {
      const back = () => {
        if (document.visibilityState === "visible") void rereadPools();
      };
      back();
      window.addEventListener("focus", back);
      document.addEventListener("visibilitychange", back);
      return () => {
        window.removeEventListener("focus", back);
        document.removeEventListener("visibilitychange", back);
      };
    }, []);
    const disks = usePoolDisks();
    /** What pool `name` needs, its low disk said in it. */
    const lined = (name: string, of: Parameters<typeof stateOf>[0]) =>
      withDisk(
        stateOf(of),
        disks.find((one) => one.pool === name),
      );
    const notHeld = useProjectsNotHeld();
    // Put away until the runner says something else of the project.
    const [dismissed, setDismissed] = useState<ReadonlySet<string>>(new Set());
    const [asking, setAsking] = useState<string | undefined>();
    // Why the last Make the runner again was refused, in the core's words (#4149).
    const [remakeSaid, setRemakeSaid] = useState<string | undefined>();
    const shown = notHeld.filter((one) => !dismissed.has(`${one.root}\u0000${one.why}`));
    const clusters = now.read.state === "read" ? (now.read.shown.clusters ?? []) : [];
    const natives = now.read.state === "read" ? (now.read.shown.native ?? []) : [];
    const pools =
      now.read.state === "read"
        ? [...now.read.shown.pools, ...clusters, ...natives].map((one) => one.name)
        : [];
    // The pool shown, the first until one is picked, and its tab. A sign-in that runs is come back
    // to (#10005): the page opens on the pool it is on, at Profiles, where its strip is.
    const signingIn = useSignInsHeld()?.signIns.keys().next().value;
    const opened = useRef(false);
    useEffect(() => {
      if (opened.current) return;
      opened.current = true;
      if (signingIn !== undefined) pickPool(signingIn, "profiles");
    }, [signingIn]);
    const { settingUp, pool: picked, tab } = now.page;
    // A setup needs a project, whose personas and workspaces it reads.
    const onSetup = now.page.onSetup && plane !== undefined;
    usePoolSetupOpen(settingUp);
    const shownPool = onSetup
      ? undefined
      : picked !== undefined && pools.includes(picked)
        ? picked
        : pools[0];
    // Closed, the setup takes the keyboard with it: it goes to the pool shown now, else to Add.
    const whole = useRef<HTMLDivElement>(null);
    const wasOnSetup = useRef(onSetup);
    useEffect(() => {
      const closed = wasOnSetup.current && !onSetup;
      wasOnSetup.current = onSetup;
      if (!closed || (document.activeElement ?? document.body) !== document.body) return;
      (
        whole.current?.querySelector<HTMLElement>(".pools-list [aria-current]") ??
        whole.current?.querySelector<HTMLElement>(".pools-add button")
      )?.focus();
    }, [onSetup]);
    // **A link that names a pool's control** (Go to Remove on the pool, R-357) shows that pool,
    // on the tab where Remove stands, for the keyboard to land on it.
    const link = useShownGroup(settingsPlace("you"));
    const followed = useRef<number>(undefined);
    const about = link?.group === POOLS ? link.control?.about : undefined;
    const linked = link?.linked;
    useEffect(() => {
      if (about === undefined || followed.current === linked) return;
      followed.current = linked;
      pickPool(about, "settings");
    }, [about, linked]);
    // Drawn once, on the first pool it runs on that is listed here.
    const rowOf = (one: ProjectNotHeld) => one.pools.find((pool) => pools.includes(pool));
    const marks = (of: readonly ProjectNotHeld[]) =>
      of.map((one) => (
        <NotHeldNotice
          key={one.root}
          name={one.name}
          root={one.root}
          why={one.why}
          onDismiss={() => setDismissed((was) => new Set([...was, `${one.root}\u0000${one.why}`]))}
        />
      ));
    const names = now.read.state === "read" ? now.read.shown.pools.map((one) => one.name) : [];
    const asked = names.join("\u0000");
    const linksAsked = [...clusters, ...natives].map((one) => one.name).join("\u0000");
    // Each runner is asked once, as the group comes on screen or a pool is added.
    useEffect(() => {
      for (const name of asked === "" ? [] : asked.split("\u0000")) {
        void askLink(name);
        void askVersion(name);
      }
    }, [asked]);
    // A cluster pool's runner runs the cluster's version, which purlis does not move (#3292), and a
    // native host's version is not offered here yet (#10266).
    useEffect(() => {
      for (const name of linksAsked === "" ? [] : linksAsked.split("\u0000")) {
        void askLink(name);
      }
    }, [linksAsked]);
    // Each pool's profiles too, whichever tab is shown: its line says a sign-in is needed. A
    // cluster pool's are asked only once it is marked as the person's own (#3819).
    const profilesOf = [
      ...names,
      ...clusters.filter((one) => one.owned).map((one) => one.name),
      ...natives.map((one) => one.name),
    ];
    const profilesAsked = profilesOf.join("\u0000");
    useEffect(() => {
      for (const name of profilesAsked === "" ? [] : profilesAsked.split("\u0000")) {
        if (profilesHeld(name) === undefined) void askProfiles(name, plane);
      }
    }, [profilesAsked]);
    const read = now.read.state === "read" ? now.read.shown : undefined;
    const dockers = read?.pools ?? [];
    const docker = dockers.find((one) => one.name === shownPool);
    const cluster = clusters.find((one) => one.name === shownPool);
    const native = natives.find((one) => one.name === shownPool);
    return {
      grouped: true,
      wide: true,
      error:
        now.said === undefined && remakeSaid === undefined
          ? undefined
          : [now.said, remakeSaid].filter((said) => said !== undefined),
      control: (ids) => (
        <div role="group" aria-labelledby={ids.labelledBy} ref={whole}>
          {now.read.state === "reading" && (
            <p className="ui-setting-help ui-text-secondary">Reading…</p>
          )}
          {now.read.state === "trouble" && (
            <Notice
              cause="pools.read"
              tone="trouble"
              fixes={[{ label: "Read again", onPress: () => void rereadPools() }]}
            >
              {`purlis couldn't read this machine's pools: ${now.read.trouble}`}
            </Notice>
          )}
          {/* A setup that runs stays, whatever the read of the pools comes to. */}
          {(now.read.state === "read" || (settingUp && plane !== undefined)) &&
            (pools.length === 0 && !(settingUp && plane !== undefined) ? (
              <p className="ui-setting-help ui-text-secondary">{NO_POOL_YET}</p>
            ) : (
              <PoolsBeside
                list={
                  <>
                    {dockers.map((pool) => (
                      <DockerPoolInList
                        key={pool.name}
                        pool={pool}
                        plane={plane}
                        state={(change) =>
                          lined(pool.name, {
                            link: now.links[pool.name],
                            version: now.versions[pool.name],
                            profiles: now.answered[pool.name],
                            change,
                            work: runnerWorkOf(now, pool.name),
                            removing: now.removing === pool.name,
                          })
                        }
                        current={pool.name === shownPool}
                        onPick={() => pickPool(pool.name)}
                      />
                    ))}
                    {clusters.map((pool) => (
                      <PoolInList
                        key={pool.name}
                        name={pool.name}
                        state={lined(pool.name, {
                          link: now.links[pool.name],
                          profiles: pool.owned ? now.answered[pool.name] : undefined,
                          work: runnerWorkOf(now, pool.name),
                          removing: now.removing === pool.name,
                        })}
                        current={pool.name === shownPool}
                        onPick={() => pickPool(pool.name)}
                      />
                    ))}
                    {natives.map((pool) => (
                      <PoolInList
                        key={pool.name}
                        name={pool.name}
                        state={lined(pool.name, {
                          link: now.links[pool.name],
                          profiles: now.answered[pool.name],
                          work: runnerWorkOf(now, pool.name),
                          removing: now.removing === pool.name,
                        })}
                        current={pool.name === shownPool}
                        onPick={() => pickPool(pool.name)}
                      />
                    ))}
                    {settingUp && plane !== undefined && (
                      <PoolInList
                        name="New pool"
                        state={{ tone: "wait", says: "Being set up" }}
                        current={onSetup}
                        onPick={pickPoolSetup}
                      />
                    )}
                  </>
                }
              >
                {onSetup ? (
                  <PoolSetup plane={plane} workspace={workspace} />
                ) : docker !== undefined ? (
                  <PoolEntry
                    key={docker.name}
                    pool={docker}
                    link={now.links[docker.name]}
                    version={now.versions[docker.name]}
                    change={changeShown(docker, now.putAway)}
                    asked={now.answered[docker.name]}
                    removing={now.removing === docker.name}
                    remaking={now.remaking === docker.name}
                    remade={now.remade[docker.name]}
                    tab={tab}
                    onTab={pickPoolTab}
                    onAsk={() => setAsking(docker.name)}
                    onMakeAgain={() => void makeRunnerAgain(docker.name, plane).then(setRemakeSaid)}
                    notHeld={marks(shown.filter((one) => rowOf(one) === docker.name))}
                    profiles={<PoolProfiles pool={docker.name} plane={plane} />}
                    plane={plane}
                    linkFrames={{
                      frames: read?.frames ?? undefined,
                      width: read?.width ?? undefined,
                    }}
                    unreachable={now.unreachable[docker.name]}
                    onForget={() => void forgetPool(docker.name)}
                    onDismissUnreachable={() => dismissUnreachable(docker.name)}
                  />
                ) : native !== undefined ? (
                  <NativeHostEntry
                    key={native.name}
                    pool={native}
                    plane={plane}
                    link={now.links[native.name]}
                    asked={now.answered[native.name]}
                    profiles={<PoolProfiles pool={native.name} plane={plane} />}
                    removing={now.removing === native.name}
                    tab={tab}
                    onTab={pickPoolTab}
                    onAsk={() => setAsking(native.name)}
                    notHeld={marks(shown.filter((one) => rowOf(one) === native.name))}
                  />
                ) : (
                  cluster !== undefined && (
                    <ClusterPoolEntry
                      key={cluster.name}
                      pool={cluster}
                      link={now.links[cluster.name]}
                      asked={now.answered[cluster.name]}
                      removing={now.removing === cluster.name}
                      tab={tab}
                      onTab={pickPoolTab}
                      onAsk={() => setAsking(cluster.name)}
                      notHeld={marks(shown.filter((one) => rowOf(one) === cluster.name))}
                      profiles={<PoolProfiles pool={cluster.name} plane={plane} />}
                    />
                  )
                )}
              </PoolsBeside>
            ))}
          {/* How a runner's change ended where no Notice of it is on screen, heard (#10265). */}
          <p className="sr-only" role="status">
            {now.read.state === "read" &&
              now.read.shown.pools
                .map((pool) =>
                  endedUnseen(pool.name, {
                    change: changeShown(pool, now.putAway),
                    failed: runnerWorkOf(now, pool.name).failed,
                    tab: pool.name === shownPool ? tab : undefined,
                  }),
                )
                .filter((said) => said !== undefined)
                .join(" ")}
          </p>
          {asking !== undefined && (
            <RemovePool
              name={asking}
              kind={kindOfPool(now, asking)}
              elsewhere={linkOnAnotherEngine(now.links[asking])}
              untrusted={untrustedOf(now.links[asking])}
              onCancel={() => setAsking(undefined)}
              onRemove={(discarding) => {
                setAsking(undefined);
                void removePool(asking, linkOnAnotherEngine(now.links[asking]), discarding);
              }}
            />
          )}
          {/* A project whose pool this machine cannot name is marked under the list. */}
          {marks(shown.filter((one) => rowOf(one) === undefined))}
          {/* Not beside a setup that runs: a press there would start it over. */}
          {!onSetup && (
            <div className="pools-add">
              <ButtonRow>
                <Button onPress={() => startAddingAPool()}>Add a pool…</Button>
                <Button onPress={() => startAddingAPool("cluster")}>Add a cluster pool…</Button>
              </ButtonRow>
            </div>
          )}
        </div>
      ),
    };
  },
});
