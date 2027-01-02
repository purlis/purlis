// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { questionSettles } from "../approvePlane.testkit";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "../App";
import type {
  ClusterPoolRow,
  NativeHostRow,
  PoolChangeAt,
  PoolLimitsPage,
  PoolLink,
  PoolNamedBy,
  PoolProfileRow,
  PoolRemoval,
  PoolRow,
  PoolVersion,
  PoolsShown,
  RunnerImageOffered,
} from "../bindings";
import { doneWithTheAddedPool, forgetPools, rereadPools, stopAddingAPool } from "../pools";
import { forgetThisLaunch } from "../regions";
import { endedUnseen, memorySaid, olderRunners, owedSaid, stateOf } from "./pools";
import { GLOBAL } from "../windowprefs";
import { findGrid } from "../ui/table/table.testkit";

/**
 * **Settings › You › This machine › Pools** (#2679), in the whole window: the group is always
 * listed (the person's ruling of 2026-10-30), and says what a pool is until one is added; Add a
 * pool…, there and in the palette, adds the first, with the limits typed and the defaults for the
 * rest, its image the one this version's release names, or a newer one's where an update is
 * waiting; and a pool whose runner answered with another key has a Notice whose Remove removes
 * it. A runner of another version than this machine's says so, and what follows (#2749). Adding
 * a pool ends with this machine's profiles, each to sign in on its runner (#2049).
 */

vi.mock("../SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const IMAGE = `ghcr.io/purlis/purlis-runner@sha256:${"0".repeat(64)}`;
const DEFAULTS = { cpus: "2", memory_mib: 4096, processes: 1024, tmp_mib: 1024 };

const a_pool = (name: string, suspend_after = "24h"): PoolRow => ({
  name,
  image: IMAGE,
  limits: { ...DEFAULTS },
  suspend_after,
});

const OPERATOR_KEY = `ed25519:${"ab".repeat(32)}`;

const a_cluster_pool = (name: string): ClusterPoolRow => ({
  name,
  context: "team",
  pool: "default",
  namespace: "op",
  operator_key: OPERATOR_KEY,
  owned: false,
  network: {
    about: "network",
    verdict: "ok",
    title: "Network policies are enforced",
    more: "Checked from a runner 5 minutes ago.",
    took_ms: null,
    waiting_on: null,
  },
});

let pools: PoolRow[];
let clusters: ClusterPoolRow[];
let natives: NativeHostRow[];
/** What `pool_limits` answers for every pool, where a test says. */
let poolLimits: PoolLimitsPage | undefined;
let clustersAdded: unknown[];
/** What `add_cluster_pool` refuses with, where a test says. */
let addRefused: unknown;
/** Whether the context picked signs in with a program the person hasn't said yes to. */
let signsInUnasked = false;
let opened: string[];
let link: PoolLink;
let version: PoolVersion;
let added: unknown[];
let removed: unknown[];
let madeAgain: string[];
let madeAgainOldHome: string;
let notHeld: { root: string; name: string; why: string; pools: string[] }[];
let profilesAsked: unknown[];
/** The runner image a new pool is offered, or why it could not be read. */
let releaseImage: RunnerImageOffered | { trouble: string };
/** The profiles chosen for each pool, by its name, and what Add and Remove asked (#4047). */
let chosen: string[];
let profileChanges: unknown[];
/** What `pool_profiles` keeps, in turn, where a test says; the last again once the rest are. */
let profileAnswers: PoolProfileRow[][] | undefined;
/** Whether `pool_profiles` says the runner is on a fresh claim (#3819). */
let freshClaim: boolean;
/** What `pool_named_by` says names a pool (#4678). */
let namedBy: PoolNamedBy[];
/** The held runners `pool_held_runners` names (#4860). */
let heldRunners: string[];
/** What each removal was told to discard (#4860). */
let discarded: unknown[];
let despiteChecks: boolean[] = [];
/** What Remove answers, where a test says: a `throw`n refusal or a PoolRemoval. */
let removeCame: { refused: string } | PoolRemoval | undefined;
let forgotten: unknown[];
/** What Update runner comes to, where a test holds it back (#10265). */
let moving: Promise<unknown> | undefined;

/** The Code group's largest code, as the core hands it to a pool's page. */
const CODE_LIMITS: PoolLimitsPage = {
  groups: [
    {
      label: "Code",
      help: "What purlis sends to the runner.",
      applies: "Applies from the next attempt.",
      code_file: null,
      settings: [],
      limits: [
        {
          key: "codeSize",
          plain: "Largest code sent to a runner",
          unit: "MiB",
          default: 2048,
          default_said: "2048 MiB",
          set: null,
          applies: null,
          refused: null,
          highest_said: null,
          default_by_team: false,
          suggested: null,
          suggested_said: null,
        },
      ],
    },
  ],
  advanced: [],
  waiting: [],
};
/** Every command the window sent, in order (#6271). */
let calls: { cmd: string; args: unknown }[];

const a_profile = (name: string, standing: string): PoolProfileRow => ({
  name,
  kind: "claude",
  harness: "Claude Code",
  standing,
  not_kept: null,
  limit: null,
  plans: [],
});

beforeEach(() => {
  forgetThisLaunch();
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: { path: "/home/op/.config/charter/layout.json", found: false, document: null },
    theme: { path: "", found: false, document: null, trouble: null },
  };
  pools = [];
  calls = [];
  clusters = [];
  natives = [];
  poolLimits = undefined;
  clustersAdded = [];
  addRefused = undefined;
  signsInUnasked = false;
  opened = [];
  link = { state: "linked" };
  version = {
    runner: "0.4.2",
    why: null,
    desktop: "0.4.2",
    follows: true,
    draining: 0,
    held: 0,
    named: null,
    newer: false,
    waiting: 0,
    owed: [],
    owed_why: null,
    left: [],
    not_checked: [],
    older: [],
  };
  added = [];
  removed = [];
  madeAgain = [];
  madeAgainOldHome = "removed";
  notHeld = [];
  profilesAsked = [];
  releaseImage = { state: "local_build" };
  chosen = ["work", "claude"];
  profileChanges = [];
  freshClaim = false;
  profileAnswers = undefined;
  namedBy = [];
  heldRunners = [];
  discarded = [];
  despiteChecks = [];
  removeCame = undefined;
  forgotten = [];
  moving = undefined;
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      if (cmd === "runner_image_of_this_version") {
        if ("trouble" in releaseImage) throw releaseImage.trouble;
        return releaseImage;
      }
      if (cmd === "plane_at_launch") return { plane: null, from: null, why: "no plane here" };
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      if (cmd === "planes_to_restore") return { windows: [], dropped: [], gone: [] };
      if (cmd === "this_machine") return { projects: [], dropped: [], forgetful: null };
      if (cmd === "plugin:opener|open_url") opened.push(String(a.url));
      if (cmd === "update_channel") return "stable";
      if (cmd === "pool_connection")
        return {
          route: "ssh://me@lab",
          identity: null,
          ca: null,
          cert: null,
          key: null,
          key_vault: null,
          key_name: null,
          context: null,
        };
      if (cmd === "docker_pools")
        return {
          pools: structuredClone(pools),
          defaults: { ...DEFAULTS },
          suspend_after: "24h",
          frames: 15,
          width: 1280,
          clusters: structuredClone(clusters),
          native: structuredClone(natives),
        } satisfies PoolsShown;
      if (cmd === "cluster_contexts")
        return { kubeconfig: "/home/op/.kube/config", contexts: ["team", "kind"], current: "team" };
      if (cmd === "sign_in_program")
        return {
          asks: signsInUnasked
            ? {
                id: "q1",
                context: a.context,
                kubeconfig: "/work/team.yaml",
                program: "/opt/bin/team-login",
                arguments: [],
                variables: [],
                server: null,
                proxy: null,
                certificate_file: null,
                certificate: null,
                certificate_name: null,
                unencrypted: false,
                unchecked: false,
                acts_as: [],
                interactive_mode: null,
                cluster_details: null,
                changed: [],
              }
            : null,
        };
      if (cmd === "sign_in_program_confirm") {
        signsInUnasked = false;
        return null;
      }
      // Shown only once the key pasted is the Pool's (#4495).
      if (cmd === "cluster_pool_key") {
        const pasted = a.pasted as string | null;
        const matches = pasted === null ? null : pasted.trim() === OPERATOR_KEY;
        return { key: matches ? OPERATOR_KEY : null, made_here: false, matches, namespace: "op" };
      }
      if (cmd === "add_cluster_pool") {
        if (addRefused !== undefined) throw addRefused;
        clustersAdded.push(a.adding);
        const row = a_cluster_pool((a.adding as { name: string }).name);
        clusters = [...clusters, row];
        return row;
      }
      if (cmd === "docker_pool_remove_older_runner") {
        version = {
          ...version,
          draining: 0,
          older: version.older.filter((one) => one.runner !== a.runner),
        };
        return { state: "removed", left: null };
      }
      if (cmd === "set_remote_pool_owned") {
        pools = pools.map((one) =>
          one.name === a.name ? { ...one, owned: a.owned as boolean } : one,
        );
        return null;
      }
      if (cmd === "set_docker_pool_image_kind") {
        pools = pools.map((one) =>
          one.name === a.name
            ? { ...one, image_kind: a.kind === "dev_lane" ? ("dev_lane" as const) : null }
            : one,
        );
        return null;
      }
      if (cmd === "set_docker_pool_own_image") {
        pools = pools.map((one) =>
          one.name === a.name ? { ...one, image: a.image as string, image_kind: null } : one,
        );
        return null;
      }
      if (cmd === "set_pool_warms_on_open") {
        pools = pools.map((one) =>
          one.name === a.name ? { ...one, warms_on_open: a.on as boolean } : one,
        );
        return null;
      }
      if (cmd === "set_cluster_pool_context") {
        clusters = clusters.map((one) =>
          one.name === a.name ? { ...one, context: a.context as string } : one,
        );
        return null;
      }
      if (cmd === "set_cluster_pool_owned") {
        clusters = clusters.map((one) =>
          one.name === a.name ? { ...one, owned: a.owned as boolean } : one,
        );
        return null;
      }
      if (cmd === "pool_setup_move_runner" && moving !== undefined) return moving;
      if (cmd === "docker_pool_link") return link;
      if (cmd === "pool_limits" && poolLimits !== undefined) return structuredClone(poolLimits);
      if (cmd === "pool_limit_check") return Number(a.typed);
      if (cmd === "docker_pool_make_again") {
        madeAgain.push(a.name as string);
        link = { state: "linked" };
        return { sign_ins_kept: true, old_home: madeAgainOldHome };
      }
      if (cmd === "docker_pool_version") return version;
      if (cmd === "pool_named_by") return structuredClone(namedBy);
      if (cmd === "pool_held_runners") return structuredClone(heldRunners);
      if (cmd === "projects_not_held") return structuredClone(notHeld);
      if (cmd === "pool_profiles") {
        profilesAsked.push(a.pool);
        if (profileAnswers !== undefined)
          return {
            kept: profileAnswers.length > 1 ? profileAnswers.shift() : profileAnswers[0],
            addable: [],
            fresh_claim: freshClaim,
          };
        const here = [a_profile("work", "signed-out"), a_profile("claude", "signed-in")];
        const home = { ...a_profile("home", "signed-out"), kind: "codex", harness: "Codex" };
        const all = [...here, home];
        return {
          kept: chosen.flatMap((name) => all.filter((one) => one.name === name)),
          addable: all
            .filter((one) => !chosen.includes(one.name))
            .map((one) => ({ name: one.name, harness: one.harness })),
          fresh_claim: freshClaim,
        };
      }
      if (cmd === "pool_profile_add") {
        profileChanges.push(["add", a.pool, a.name]);
        chosen = [...chosen, a.name as string];
        return null;
      }
      if (cmd === "pool_profile_remove") {
        profileChanges.push(["remove", a.pool, a.name]);
        chosen = chosen.filter((one) => one !== a.name);
        return null;
      }
      if (cmd === "add_docker_pool") {
        added.push(a.adding);
        const row = a_pool((a.adding as { name: string }).name);
        pools = [...pools, row];
        return row;
      }
      if (cmd === "remove_docker_pool") {
        removed.push(a.name);
        discarded.push(a.discarding);
        despiteChecks.push(a.despiteItsCheck as boolean);
        if (removeCame !== undefined && "refused" in removeCame) throw removeCame.refused;
        if (removeCame !== undefined) return removeCame;
        pools = pools.filter((one) => one.name !== a.name);
        clusters = clusters.filter((one) => one.name !== a.name);
        natives = natives.filter((one) => one.name !== a.name);
        return { state: "removed", left: null };
      }
      if (cmd === "forget_docker_pool") {
        forgotten.push(a.name);
        pools = pools.filter((one) => one.name !== a.name);
        return "Runner build-box's container c0ffee and its home volume purlis-home-build-box stay on lab.";
      }
      return null;
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  cleanup();
  // The dialogs' open state is the window's, kept across renders: a test that leaves the add
  // dialog, or the sign-in that adding ends with, open must not leave it over the next test's
  // window.
  stopAddingAPool();
  doneWithTheAddedPool();
  // So is the pool the page shows, and its tab.
  forgetPools();
  clearMocks();
  Reflect.deleteProperty(globalThis, GLOBAL);
});

async function palette(row: string) {
  await userEvent.keyboard("{F2}");
  await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.keyboard(row);
  await userEvent.keyboard("{Enter}");
}

async function yourSettings() {
  await palette("Your settings…");
  return screen.findByRole("navigation", { name: "Groups" });
}

/** Shows a tab of the pool shown: its Settings, its Profiles, its Older runners. */
async function openTab(group: HTMLElement, name: "Settings" | "Profiles" | "Older runners") {
  await userEvent.click(await within(group).findByRole("tab", { name }));
}

/** Your settings at Pools: its page. */
async function poolsPage() {
  render(<App />);
  const nav = await yourSettings();
  await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
  return screen.findByRole("region", { name: "Pools" });
}

/** The pools' list, and the line of pool `name` in it. */
const inTheList = (group: HTMLElement, name: string) =>
  within(within(group).getByRole("navigation", { name: "Your pools" })).getByRole("button", {
    name,
  });

describe("You › This machine › Pools", () => {
  it("is listed while this machine keeps no pool, says what a pool is, and adds the first", async () => {
    // The person's ruling of 2026-10-30: shown, it announces pools; in the palette alone it hid
    // them.
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /No pool yet\. A pool is a runner on your Docker, one claimed in your team's cluster, or a Linux machine you reach over SSH, that chats and browsers can move to/,
      ),
    ).toBeInTheDocument();
    expect(within(group).queryByText(/There is no undo/)).toBeNull();
    await userEvent.click(within(group).getByRole("button", { name: "Add a pool…" }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add a pool" })).toBeNull());
  });

  it("offers no setup on a pool that is there, finished or not (#10265)", async () => {
    pools = [{ ...a_pool("builds"), unfinished: true }, a_pool("tests")];
    const group = await poolsPage();
    expect(
      await within(group).findByText(/No chat has started on builds yet\./),
    ).toBeInTheDocument();
    for (const name of ["builds", "tests"]) {
      await userEvent.click(inTheList(group, name));
      for (const tab of ["Overview", "Settings", "Profiles"]) {
        await userEvent.click(within(group).getByRole("tab", { name: tab }));
        expect(within(group).queryByRole("button", { name: /setup/i })).toBeNull();
      }
    }
  });

  it("offers a pool whose runner is gone only to make it again, and says nothing of updating it (#10265)", async () => {
    pools = [a_pool("builds")];
    link = { state: "removed", home_kept: true };
    version = { ...version, newer: true };
    const group = await poolsPage();
    expect(
      await within(group).findByRole("button", { name: "Make the runner again" }),
    ).toBeInTheDocument();
    expect(within(group).queryByRole("button", { name: /Update runner/ })).toBeNull();
    expect(within(group).queryByText(/still works/)).toBeNull();
  });

  it("changes a pool's price and its browsers' frames in place, and says why one is refused (#10265)", async () => {
    pools = [{ ...a_pool("builds"), frames: 15, width: 1280 }];
    const group = await poolsPage();
    await openTab(group, "Settings");
    const price = within(group).getByRole("textbox", { name: "Price per hour" });
    await userEvent.type(price, "cheap{Enter}");
    expect(await within(group).findByText(/Write an amount, then a currency's code/)).toBeVisible();
    await userEvent.clear(price);
    await userEvent.type(price, "0.40 eur{Enter}");
    await waitFor(() =>
      expect(
        calls.filter((call) => call.cmd === "set_pool_price").map((call) => call.args),
      ).toEqual([{ name: "builds", price: { amount: "0.40", currency: "EUR" } }]),
    );

    await userEvent.type(
      within(group).getByRole("textbox", { name: "Frames a second, at most" }),
      "30{Enter}",
    );
    await waitFor(() =>
      expect(calls.find((call) => call.cmd === "set_pool_link_frames")?.args).toEqual({
        name: "builds",
        frames: 30,
        width: null,
      }),
    );
  });

  it("lists a pool made in another window or a terminal once the person is back, its setup finished or not (#10265)", async () => {
    const group = await poolsPage();
    expect(await within(group).findByText(/No pool yet\./)).toBeInTheDocument();
    pools = [{ ...a_pool("docker-2"), unfinished: true }];
    fireEvent.focus(window);
    expect(await within(group).findByRole("region", { name: "docker-2" })).toBeInTheDocument();
    expect(inTheList(group, "docker-2")).toBeInTheDocument();
    expect(within(group).getByText(/No chat has started on docker-2 yet\./)).toBeInTheDocument();
  });

  it("reads its pools again each time it is opened (#10265)", async () => {
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    expect(await screen.findByText(/No pool yet\./)).toBeInTheDocument();
    await userEvent.click(within(nav).getByRole("button", { name: "Density and fonts" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Pools" })).toBeNull());
    pools = [a_pool("docker-2")];
    await userEvent.click(within(nav).getByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(await within(group).findByRole("region", { name: "docker-2" })).toBeInTheDocument();
  });

  it("lists its pools with Add a pool… beside them", async () => {
    pools = [a_pool("builds")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    expect(
      await within(group).findByRole("button", { name: "Remove pool builds" }),
    ).toBeInTheDocument();
    expect(within(group).queryByText(/No pool yet/)).toBeNull();
    expect(
      within(group).getByText(
        /Removing the pool deletes its runner, with everything chats left there/,
      ),
    ).toBeInTheDocument();
    expect(within(group).getByRole("button", { name: "Add a pool…" })).toBeInTheDocument();
  });

  it("lists the pools beside one pool's detail, the first until another is picked (#10265)", async () => {
    pools = [a_pool("builds"), a_pool("tests")];
    clusters = [a_cluster_pool("team")];
    chosen = ["claude"];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(await within(group).findByRole("region", { name: "builds" })).toBeInTheDocument();
    expect(inTheList(group, "builds")).toHaveAttribute("aria-current", "page");
    expect(inTheList(group, "tests")).not.toHaveAttribute("aria-current");
    // What each needs is in its line, whichever is shown.
    await waitFor(() => expect(inTheList(group, "tests")).toHaveAccessibleDescription("Linked"));
    expect(inTheList(group, "team")).toHaveAccessibleDescription("Linked");

    await userEvent.click(inTheList(group, "tests"));

    const detail = within(group).getByRole("region", { name: "tests" });
    expect(within(group).queryByRole("region", { name: "builds" })).toBeNull();
    expect(inTheList(group, "tests")).toHaveAttribute("aria-current", "page");
    expect(
      within(detail)
        .getAllByRole("tab")
        .map((one) => one.querySelector('[data-part="label"]')?.textContent),
    ).toEqual(["Overview", "Settings", "Profiles"]);
    expect(within(detail).getByText("2 CPUs · 4 GB of memory")).toBeInTheDocument();
    await openTab(group, "Profiles");
    expect(await findGrid(within(detail), "Profiles on pool tests")).toBeInTheDocument();

    await userEvent.click(inTheList(group, "team"));
    expect(within(group).getByText("Cluster pool in team, namespace op")).toBeInTheDocument();
  });

  it("says a profile is signed out in the pool's line and on its Overview, which leads to it (#10240)", async () => {
    pools = [a_pool("builds")];
    chosen = ["work"];
    const group = await poolsPage();
    await within(group).findByText(/^work is signed out on pool builds\./);
    expect(inTheList(group, "builds")).toHaveAccessibleDescription("Sign-in needed");
    expect(within(group).getByRole("tab", { name: "Profiles" })).toHaveAccessibleDescription(
      "1 signed out",
    );
    await userEvent.click(within(group).getByRole("button", { name: "Show profiles" }));
    // The button went with its panel: the keyboard is on the tab it showed (WCAG 2.4.3).
    await waitFor(() => expect(within(group).getByRole("tab", { name: "Profiles" })).toHaveFocus());
    expect(
      await within(group).findByRole("button", { name: "Sign in: work on pool builds" }),
    ).toBeInTheDocument();
  });

  it("says an update was refused, whichever tab or pool was looked at meanwhile (#10265)", async () => {
    pools = [a_pool("builds"), a_pool("tests")];
    chosen = ["claude"];
    version = { ...version, newer: true };
    const update = async (group: HTMLElement) => {
      let refuse: (why: string) => void = () => undefined;
      moving = new Promise((_, reject) => (refuse = reject));
      await userEvent.click(await within(group).findByRole("button", { name: "Update runner…" }));
      const asked = await screen.findByRole("alertdialog");
      await userEvent.click(within(asked).getByRole("button", { name: "Replace the runner" }));
      return refuse;
    };
    const group = await poolsPage();

    const refuse = await update(group);
    await openTab(group, "Profiles");
    expect(inTheList(group, "builds")).toHaveAccessibleDescription("Changing its runner…");
    refuse("no space left on device");
    await waitFor(() =>
      expect(inTheList(group, "builds")).toHaveAccessibleDescription("Update failed"),
    );
    expect(within(group).getByText("Pool builds: Update failed.")).toBeInTheDocument();
    await userEvent.click(within(group).getByRole("tab", { name: "Overview" }));
    expect(
      within(group).getByText(
        "purlis couldn't update pool builds's runner: no space left on device",
      ),
    ).toBeInTheDocument();

    const again = await update(group);
    await userEvent.click(inTheList(group, "tests"));
    again("Docker did not answer.");
    await waitFor(() =>
      expect(inTheList(group, "builds")).toHaveAccessibleDescription("Update failed"),
    );
    await userEvent.click(inTheList(group, "builds"));
    expect(
      within(group).getByText(
        "purlis couldn't update pool builds's runner: Docker did not answer.",
      ),
    ).toBeInTheDocument();
  });

  it("keeps a choice not saved yet as another tab is looked at (#10265)", async () => {
    pools = [a_pool("builds")];
    const group = await poolsPage();
    await openTab(group, "Settings");
    await userEvent.click(
      await within(group).findByRole("radio", { name: "Runs chats and builds code" }),
    );
    await userEvent.click(within(group).getByRole("tab", { name: "Overview" }));
    await openTab(group, "Settings");
    expect(within(group).getByRole("radio", { name: "Runs chats and builds code" })).toBeChecked();
    expect(within(group).getByRole("button", { name: "Change runner" })).toBeInTheDocument();
  });

  it("says an older runner holds work, and lists it folded under its count (#10240)", async () => {
    pools = [a_pool("builds")];
    chosen = ["claude"];
    version = { ...version, draining: 1, left: ["in project alpha: refs/stash of the web", "b"] };
    const group = await poolsPage();
    await waitFor(() =>
      expect(inTheList(group, "builds")).toHaveAccessibleDescription("Holds work"),
    );
    // It names the work before anything is pressed (#10265).
    expect(within(group).getByText(/holds work that is only there/)).toHaveTextContent(
      "An older runner of pool builds holds work that is only there: in project alpha: refs/stash of the web. And 1 more.",
    );
    await userEvent.click(within(group).getByRole("button", { name: "Show older runners" }));
    await waitFor(() =>
      expect(within(group).getByRole("tab", { name: "Older runners" })).toHaveFocus(),
    );
    // Devices is a project's view, and no project is open here.
    expect(within(group).queryByRole("button", { name: "Show devices" })).toBeNull();
    expect(
      await within(group).findByText(/purlis can't bring 2 items back on its own/),
    ).toHaveTextContent(/Remove… above removes only that runner, and deletes the work/);
    const fold = within(group).getByRole("button", { name: "What it holds: 2 items" });
    expect(fold).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(fold);
    expect(within(group).getByText("in project alpha: refs/stash of the web")).toBeVisible();
  });

  it("asks before the row's Remove removes a pool", async () => {
    pools = [a_pool("builds")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    expect(removed).toEqual([]);
    // Remove pool is pressed once the question names what goes back (#4678).
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));
    await waitFor(() => expect(removed).toEqual(["builds"]));
  });

  it("names the project and the workspace that name the pool before anything is removed", async () => {
    pools = [a_pool("builds")];
    namedBy = [{ path: "/home/op/shop", name: "shop", project: true, workspaces: ["api"] }];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    const list = await within(asked).findByRole("list", { name: "These go back to this machine:" });
    expect(
      within(list)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual(["Project shop, and the workspaces that follow it", "Workspace api in shop"]);
    expect(removed).toEqual([]);
  });

  it("names the held runners whose conversations go with the pool, and asks again before they do (#4860)", async () => {
    pools = [a_pool("builds")];
    heldRunners = ["builds-0a0b0c0d"];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    const list = await within(asked).findByRole("list", {
      name: /These older runners may still hold conversations from chats that ran on them/,
    });
    expect(
      within(list)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual(["Runner builds-0a0b0c0d"]);

    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool…" }));

    const again = await screen.findByRole("alertdialog", {
      name: "Delete the conversations on runner builds-0a0b0c0d?",
    });
    expect(again).toHaveTextContent(
      "They are deleted with pool builds and cannot be brought back. To keep them, cancel and keep the pool.",
    );
    // The second ask opens on Cancel, so two presses on one spot remove nothing.
    await waitFor(() =>
      expect(within(again).getByRole("button", { name: "Cancel" })).toHaveFocus(),
    );
    expect(removed).toEqual([]);
    await userEvent.click(
      within(again).getByRole("button", { name: "Remove pool and conversations" }),
    );
    await waitFor(() => expect(removed).toEqual(["builds"]));
    expect(discarded).toEqual([["builds-0a0b0c0d"]]);
  });

  it("removes nothing when the second ask about the held runners is cancelled (#4860)", async () => {
    pools = [a_pool("builds")];
    heldRunners = ["builds-0a0b0c0d"];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    await userEvent.click(await within(asked).findByRole("button", { name: "Remove pool…" }));
    const again = await screen.findByRole("alertdialog", {
      name: "Delete the conversations on runner builds-0a0b0c0d?",
    });

    await userEvent.click(within(again).getByRole("button", { name: "Cancel" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(removed).toEqual([]);
  });

  it("says nothing of workspaces or projects where none name the pool", async () => {
    pools = [a_pool("builds")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    // Once the question has read what names the pool, it says nothing of any.
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    expect(within(asked).queryByText(/go back to this machine/)).toBeNull();
    expect(within(asked).queryByText(/may still hold conversations/)).toBeNull();
    expect(within(asked).getByText(/There is no undo\./)).toBeInTheDocument();
  });

  it("adds the first pool from the palette, with the limits typed and the defaults for the rest", async () => {
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "builds");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Image" }), IMAGE);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "CPUs" }), "1.5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));

    await waitFor(() =>
      expect(added).toEqual([
        {
          name: "builds",
          image: IMAGE,
          cpus: "1.5",
          memory_mib: null,
          processes: null,
          tmp_mib: null,
          suspend_after: null,
          frames: null,
          width: null,
        },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add a pool" })).toBeNull());
    // Adding it ends with choosing the profiles that sign in on its runner (#2049, #4048).
    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool builds",
    });
    const choose = await within(signIn).findByRole("group", {
      name: "Profiles that sign in on pool builds",
    });
    expect(within(choose).getByRole("checkbox", { name: "work" })).toBeChecked();
    expect(within(choose).getByRole("checkbox", { name: "home" })).not.toBeChecked();
    await userEvent.click(within(signIn).getByRole("button", { name: "Not now" }));
    const list = await findGrid(within(signIn), "Profiles on pool builds");
    expect(within(list).getByText(/Not signed in on pool builds/)).toBeInTheDocument();
    expect(within(list).getByText("Signed in on pool builds.")).toBeInTheDocument();
    expect(profilesAsked).toEqual(["builds"]);
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool builds" }),
      ).toBeNull(),
    );
    const nav = await yourSettings();
    expect(await within(nav).findByRole("button", { name: "Pools" })).toBeInTheDocument();
  });

  it("keeps only the profiles chosen for a pool, and Add a profile… and Remove change them (#4047)", async () => {
    pools = [a_pool("builds")];
    chosen = ["work"];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Profiles");
    const list = await findGrid(within(group), "Profiles on pool builds");
    expect(within(list).getByText("work")).toBeInTheDocument();
    expect(within(list).queryByText("claude")).toBeNull();

    await userEvent.click(within(group).getByRole("button", { name: "Add a profile…" }));
    const menu = await screen.findByRole("menu", { name: "Add a profile…" });
    expect(within(menu).queryByRole("menuitem", { name: /work/ })).toBeNull();
    await userEvent.click(within(menu).getByRole("menuitem", { name: /home/ }));
    await waitFor(() => expect(profileChanges).toEqual([["add", "builds", "home"]]));
    expect(
      await within(group).findByRole("button", { name: "Remove home from pool builds" }),
    ).toBeInTheDocument();

    // Remove asks first, and says the sign-in there goes with it.
    await userEvent.click(
      within(group).getByRole("button", { name: "Remove work from pool builds" }),
    );
    expect(within(group).getByText(/its sign-in there goes with it/)).toBeInTheDocument();
    expect(profileChanges).toHaveLength(1);
    await userEvent.click(within(group).getByRole("button", { name: "Keep work on pool builds" }));
    expect(profileChanges).toHaveLength(1);
    await userEvent.click(
      within(group).getByRole("button", { name: "Remove work from pool builds" }),
    );
    await userEvent.click(
      within(group).getByRole("button", { name: "Yes, remove work from pool builds" }),
    );
    await waitFor(() =>
      expect(profileChanges).toEqual([
        ["add", "builds", "home"],
        ["remove", "builds", "work"],
      ]),
    );
    await waitFor(() =>
      expect(
        within(group).queryByRole("button", { name: "Remove work from pool builds" }),
      ).toBeNull(),
    );
  });

  it("says a profile's harness is being fetched, and asks again until it is (#4008)", async () => {
    profileAnswers = [[a_profile("work", "fetching")], [a_profile("work", "signed-in")]];
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "builds");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Image" }), IMAGE);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));

    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool builds",
    });
    await within(signIn).findByRole("group", { name: "Profiles that sign in on pool builds" });
    await userEvent.click(within(signIn).getByRole("button", { name: "Not now" }));
    const list = await findGrid(within(signIn), "Profiles on pool builds");
    expect(within(list).getByText("Fetching Claude Code for this runner…")).toBeInTheDocument();
    expect(
      await within(list).findByText("Signed in on pool builds.", {}, { timeout: 6000 }),
    ).toBeInTheDocument();
    expect(profilesAsked).toEqual(["builds", "builds"]);
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool builds" }),
      ).toBeNull(),
    );
  }, 10000);

  it("adds a pool with its own time before its runner suspends, and its row says it (#3471)", async () => {
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const after = within(dialog).getByRole("textbox", { name: "Suspends after" });
    expect(after).toHaveAttribute("placeholder", "24h");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "nightly");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Image" }), IMAGE);
    await userEvent.type(after, "12h");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));
    await waitFor(() =>
      expect(added).toEqual([
        {
          name: "nightly",
          image: IMAGE,
          cpus: null,
          memory_mib: null,
          processes: null,
          tmp_mib: null,
          suspend_after: "12h",
          frames: null,
          width: null,
        },
      ]),
    );
    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool nightly",
    });
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool nightly" }),
      ).toBeNull(),
    );
  });

  it("adds a pool whose runner's browsers are watched at frames and a width of its own", async () => {
    // #3297: a pool's browser frame limits over the link are its own settings.
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "fast");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Image" }), IMAGE);
    const frames = within(dialog).getByRole("textbox", { name: "Browser frames a second" });
    const width = within(dialog).getByRole("textbox", { name: "Browser width in pixels" });
    expect(frames).toHaveAttribute("placeholder", "15");
    expect(width).toHaveAttribute("placeholder", "1280");
    await userEvent.type(frames, "30");
    await userEvent.type(width, "1920");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));

    await waitFor(() =>
      expect(added).toEqual([
        {
          name: "fast",
          image: IMAGE,
          cpus: null,
          memory_mib: null,
          processes: null,
          tmp_mib: null,
          suspend_after: null,
          frames: 30,
          width: 1920,
        },
      ]),
    );
    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool fast",
    });
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool fast" }),
      ).toBeNull(),
    );
  });

  it("adds a pool of the runner image this version's release names when Image is left empty", async () => {
    releaseImage = { state: "ours", image: IMAGE };
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() => expect(image).toHaveAttribute("placeholder", IMAGE));
    expect(image).toHaveAccessibleDescription(/Empty is the default/);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "builds");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));
    await waitFor(() =>
      expect(added).toEqual([expect.objectContaining({ name: "builds", image: IMAGE })]),
    );
    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool builds",
    });
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool builds" }),
      ).toBeNull(),
    );
  });

  it("offers a newer release's runner image where an update of purlis is waiting, and says so", async () => {
    // A dev machine is behind its channel after every merge: the channel's newest names a newer
    // version's image, signed for that version.
    releaseImage = { state: "newer", image: IMAGE, version: "0.4.3-dev.9" };
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() => expect(image).toHaveAttribute("placeholder", IMAGE));
    expect(image).toHaveAccessibleDescription(
      /Empty is the default: the runner image of purlis 0\.4\.3-dev\.9, the newest release on your update channel\. An update of purlis to 0\.4\.3-dev\.9 is waiting: update first/,
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "builds");
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));
    await waitFor(() =>
      expect(added).toEqual([expect.objectContaining({ name: "builds", image: IMAGE })]),
    );
    const signIn = await screen.findByRole("dialog", {
      name: "Sign your profiles in on pool builds",
    });
    await userEvent.click(within(signIn).getByRole("button", { name: "Done" }));
    await waitFor(() =>
      expect(
        screen.queryByRole("dialog", { name: "Sign your profiles in on pool builds" }),
      ).toBeNull(),
    );
  });

  it("says a local build names no runner image, and asks for one by its digest", async () => {
    releaseImage = { state: "local_build" };
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() =>
      expect(image).toHaveAccessibleDescription(
        /This is a local build of purlis, with no update channel, so it names no runner image\. Name one by its digest/,
      ),
    );
    expect(image).toHaveAttribute("placeholder", "ghcr.io/purlis/purlis-runner@sha256:…");
  });

  it("says a release that names no runner image names none", async () => {
    releaseImage = { state: "none_named" };
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() =>
      expect(image).toHaveAccessibleDescription(
        /This version's release names no runner image, as a release whose runner image was not built does\. Name one by its digest/,
      ),
    );
    expect(image).toHaveAttribute("placeholder", "ghcr.io/purlis/purlis-runner@sha256:…");
  });

  it("says why the runner image to offer could not be read, and offers none", async () => {
    releaseImage = {
      trouble: "the runner image's signature is not the updater key's over its line",
    };
    render(<App />);
    await palette("Add a pool…");
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    const image = within(dialog).getByRole("textbox", { name: "Image" });
    await waitFor(() =>
      expect(image).toHaveAccessibleDescription(
        /purlis could not read which runner image to offer, so name one by its digest: the runner image's signature is not the updater key's over its line/,
      ),
    );
    expect(image).toHaveAttribute("placeholder", "ghcr.io/purlis/purlis-runner@sha256:…");
  });

  it("says of each pool how long its runner is left without a link before it suspends", async () => {
    pools = [a_pool("nightly", "12h"), a_pool("builds")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText("After 12h without a link from this machine"),
    ).toBeInTheDocument();
    await userEvent.click(inTheList(group, "builds"));
    expect(
      within(group).getByText("After 24h without a link from this machine"),
    ).toBeInTheDocument();
  });

  it("says a runner made before purlis suspended runners never suspends (#3717)", async () => {
    pools = [a_pool("builds")];
    version = { ...version, suspends: { made: "never" } };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText("Never: its runner was made before purlis suspended runners"),
    ).toBeInTheDocument();
    expect(within(group).queryByText(/^After .* without a link/)).toBeNull();
  });

  it("says the time a runner was made with where it is not the pool's (#3717)", async () => {
    pools = [a_pool("nightly", "12h")];
    version = { ...version, suspends: { made: "after", after: "24h" } };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        "After 24h without a link from this machine, as its runner was made (the pool says 12h)",
      ),
    ).toBeInTheDocument();
    expect(within(group).queryByText("After 12h without a link from this machine")).toBeNull();
  });

  it("says a runner whose key changed in a Notice, whose Remove removes the pool", async () => {
    pools = [a_pool("builds")];
    link = { state: "key_changed" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    const notice = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-key-changed:builds"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent(/answered with another key/);

    await userEvent.click(within(notice).getByRole("button", { name: "Remove" }));
    // It asks first, and Cancel changes nothing.
    let asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    expect(asked).toHaveTextContent(/There is no undo/);
    await userEvent.click(within(asked).getByRole("button", { name: "Cancel" }));
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog", { name: "Remove pool builds?" })).toBeNull(),
    );
    expect(removed).toEqual([]);

    await userEvent.click(within(notice).getByRole("button", { name: "Remove" }));
    asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    // Remove pool is pressed once the question names what goes back (#4678).
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));

    await waitFor(() => expect(removed).toEqual(["builds"]));
    // With none left, the group stays, and says what a pool is (the person's ruling of
    // 2026-10-30), with nothing more about Remove.
    expect(await within(group).findByText(/^No pool yet\./)).toBeInTheDocument();
    expect(within(group).queryByText(/There is no undo/)).toBeNull();
    expect(within(nav).getByRole("button", { name: "Pools" })).toBeInTheDocument();
  });

  it("says a runner removed outside purlis, and Make the runner again makes it and keeps its profiles (#4149)", async () => {
    pools = [a_pool("builds")];
    link = { state: "removed", home_kept: true };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("Removed outside purlis");
    const notice = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-runner-removed:builds"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent(/Its home is still there/);
    profilesAsked = [];

    await userEvent.click(within(notice).getByRole("button", { name: "Make the runner again" }));

    await waitFor(() => expect(madeAgain).toEqual(["builds"]));
    await within(group).findAllByText("Linked");
    expect(group.querySelector('[data-cause="pool-runner-removed:builds"]')).toBeNull();
    expect(group).toHaveTextContent(/made again, with its sign-ins/);
    // Its profiles are kept there again, as after Add a pool.
    await waitFor(() => expect(profilesAsked).toContain("builds"));
  });

  it("says where the old runner's conversations are once the runner is made again beside its kept home (#4859)", async () => {
    pools = [a_pool("builds")];
    link = { state: "removed", home_kept: true };
    madeAgainOldHome = "held";
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    const notice = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-runner-removed:builds"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });

    await userEvent.click(within(notice).getByRole("button", { name: "Make the runner again" }));

    await waitFor(() =>
      expect(group).toHaveTextContent(
        /still holds its chats' conversations, so purlis kept it\. Bring them back to the new runner or discard them in Devices\./,
      ),
    );
  });

  it("says the old runner's home is kept when purlis could not read it (#4859)", async () => {
    pools = [a_pool("builds")];
    link = { state: "removed", home_kept: true };
    madeAgainOldHome = "unread";
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    const notice = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-runner-removed:builds"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });

    await userEvent.click(within(notice).getByRole("button", { name: "Make the runner again" }));

    await waitFor(() =>
      expect(group).toHaveTextContent(
        /purlis could not read the old runner's home, so it kept it in case it holds conversations\. Bring back or discard what it holds in Devices\./,
      ),
    );
  });

  it("says a runner removed with its home that its sign-ins went too (#4149)", async () => {
    pools = [a_pool("builds")];
    link = { state: "removed", home_kept: false };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findByText(/sign-ins kept there/);
  });

  it("says a runner on another engine is not removed, and offers nothing to make again (#4166)", async () => {
    pools = [a_pool("builds")];
    link = { state: "on_another_engine" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("On another Docker engine");
    expect(group).toHaveTextContent(/Point Docker back at that engine/);
    expect(group).not.toHaveTextContent(/removed outside purlis/i);
    expect(within(group).queryByRole("button", { name: "Make the runner again" })).toBeNull();
  });

  it("offers to make the runner again where another machine's engine has none (#10265)", async () => {
    pools = [{ ...a_pool("far"), machine: "lab", owned: true, over: "ssh", pin: "{}" }];
    link = { state: "on_another_engine" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findByText(/^Pool far has no runner on the Docker engine at lab/);
    expect(group).not.toHaveTextContent(/Point Docker back at that engine/);
    await userEvent.click(within(group).getByRole("button", { name: "Make the runner again" }));
    await waitFor(() => expect(madeAgain).toEqual(["far"]));
  });

  it("asks Remove in words that say a runner on another engine stays there (#4325)", async () => {
    pools = [a_pool("builds")];
    link = { state: "on_another_engine" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await within(group).findAllByText("On another Docker engine");
    await userEvent.click(within(group).getByRole("button", { name: "Remove pool builds" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool builds?" });
    expect(asked).toHaveTextContent(/stay there/);
    expect(asked).not.toHaveTextContent(/removed from your Docker/);
  });

  it("says a suspended runner is suspended, not that it would not link (#2051)", async () => {
    pools = [a_pool("builds")];
    link = { state: "suspended" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("Suspended");
    expect(group).not.toHaveTextContent(/not linked/i);
  });

  it("says nothing of a runner of this machine's version", async () => {
    pools = [a_pool("builds")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findAllByText("Linked");
    expect(group).not.toHaveTextContent(/runs purlis/);
  });

  it("says a runner of purlis's own image is behind, and that its older runner drains", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.16",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 1,
      held: 0,
      named: null,
      newer: false,
      waiting: 2,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /Its runner runs purlis 0\.4\.2-dev\.16, and this machine runs 0\.4\.2-dev\.17\. The pool stays on its runner, with its sign-ins, until 0\.4\.2-dev\.17 needs a newer one\./,
      ),
    ).toBeInTheDocument();
    await openTab(group, "Older runners");
    expect(within(group).getByRole("tab", { name: "Older runners" })).toHaveAccessibleDescription(
      "1 older runner",
    );
    expect(
      within(group).getByText(
        /1 older runner keeps its chats until they end, then purlis removes it once their work and conversations are brought back\./,
      ),
    ).toBeInTheDocument();
    expect(within(group).getByText("2 chats still run there.")).toBeInTheDocument();
  });

  it("says how many runners on its engine belong to another desktop, and says nothing where none do (#7192)", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2",
      why: null,
      desktop: "0.4.2",
      follows: true,
      draining: 0,
      held: 0,
      named: true,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
      other_desktops: "2 runners belong to another desktop",
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");
    expect(
      await within(group).findByText("2 runners belong to another desktop."),
    ).toBeInTheDocument();
  });

  it("says nothing of other desktops' runners where its version names none (#7192)", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.16",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 0,
      held: 0,
      named: null,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
      other_desktops: null,
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findByText(/Its runner runs purlis 0\.4\.2-dev\.16/);
    expect(group).not.toHaveTextContent(/another desktop/);
  });

  it("names each older runner kept unchecked in a line of its own, saying what is left of it and what lets it go", async () => {
    pools = [a_pool("builds")];
    version = {
      ...version,
      draining: 2,
      not_checked: [
        { runner: "builds-0a1b2c3d", left: "stopped" },
        { runner: "builds-4e5f6a7b", left: "home_only" },
      ],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");

    const stopped = await within(group).findByText(/^Older runner builds-0a1b2c3d stays/);
    expect(stopped).toHaveTextContent(
      "Its stopped container is still in Docker. Start it there and purlis checks it, or remove it here, which deletes whatever it holds.",
    );
    const homeOnly = within(group).getByText(/^Older runner builds-4e5f6a7b stays/);
    expect(homeOnly).toHaveTextContent("only its saved home is left");
    expect(homeOnly).toHaveTextContent("purlis can't check the home");
    // Neither says it holds work, which nobody knows, nor sends the person to a container that is gone.
    expect(group).not.toHaveTextContent(/holds work purlis can't bring back/);
    expect(homeOnly).not.toHaveTextContent(/container with Docker/);
  });

  it("lists its older runners one by one, and is read again once one is removed by hand (#10184)", async () => {
    pools = [a_pool("builds")];
    version = {
      ...version,
      draining: 1,
      older: [{ runner: "builds-0a1b2c3d", standing: { state: "draining", chats: 0 }, left: [] }],
    };
    const group = await poolsPage();
    await openTab(group, "Older runners");
    await userEvent.click(
      await within(group).findByRole("button", { name: "Remove runner builds-0a1b2c3d" }),
    );
    const asked = await screen.findByRole("alertdialog", {
      name: "Remove runner builds-0a1b2c3d?",
    });
    await userEvent.click(within(asked).getByRole("button", { name: "Remove runner" }));

    // Its tab goes with the last one, and the keyboard is on the pool's tab.
    await waitFor(() =>
      expect(within(group).queryByRole("tab", { name: "Older runners" })).toBeNull(),
    );
    await waitFor(() => expect(within(group).getByRole("tab", { name: "Overview" })).toHaveFocus());
    expect(calls.filter((one) => one.cmd === "docker_pool_remove_older_runner")).toHaveLength(1);
  });

  it("names the closed project an older runner waits on, and what lets the runner go", async () => {
    pools = [a_pool("builds")];
    const now = Date.now();
    version = {
      ...version,
      draining: 1,
      owed: [
        {
          path: "/projects/alpha",
          name: "alpha",
          opened: Math.floor(now / 1000) - 12 * 86_400 - 60,
          open_now: false,
        },
        { path: "/projects/beta", name: "beta", opened: Math.floor(now / 1000), open_now: true },
      ],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");
    const said = await within(group).findByText(
      /An older runner stays until 2 projects bring back the work their chats saved on that runner: alpha, beta\./,
    );
    expect(said).toHaveTextContent(
      "alpha is closed, and was last opened 12 days ago. Open alpha to bring its work back.",
    );
    expect(said).toHaveTextContent("beta is open, so purlis brings it back on its own.");
    expect(said).toHaveTextContent(
      "Removing the pool lets the runner go now too, but anything not brought back is deleted with it.",
    );
    expect(said.closest("section")).toHaveAccessibleName("builds");
  });

  it("says nothing of removing the pool when the one project waited on is open", async () => {
    pools = [a_pool("builds")];
    version = {
      ...version,
      draining: 1,
      owed: [
        {
          path: "/projects/alpha",
          name: "alpha",
          opened: Math.floor(Date.now() / 1000),
          open_now: true,
        },
      ],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");
    expect(
      await within(group).findByText(
        "An older runner stays until project alpha brings back the work its chats saved on that runner. alpha is open, so purlis brings it back on its own.",
      ),
    ).toBeInTheDocument();
    expect(group).not.toHaveTextContent(/Removing the pool lets the runner go/);
  });

  it("says why it can't name the projects an older runner waits on", async () => {
    pools = [a_pool("builds")];
    version = { ...version, draining: 1, owed_why: "machine.json is not valid JSON" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");
    expect(
      await within(group).findByText(
        "purlis could not read which projects still have work on an older runner, so the runner stays: machine.json is not valid JSON",
      ),
    ).toBeInTheDocument();
  });

  it("says an older runner held for its conversations stays until you bring them back or discard them", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.17",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 0,
      held: 1,
      named: null,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Older runners");
    expect(
      await within(group).findByText(/1 older runner holds its chats' conversations/),
    ).toHaveTextContent(/until you bring them back in Devices, or remove it here\./);
    expect(within(group).queryByText(/then purlis removes it/)).toBeNull();
  });

  it("tells you to build your own image again when its runner is behind", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.1",
      why: null,
      desktop: "0.4.2",
      follows: false,
      draining: 0,
      held: 0,
      named: null,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /Build your image from purlis 0\.4\.2, then give the pool its digest in its settings\./,
      ),
    ).toBeInTheDocument();
  });

  it("marks a project the runner would not hold on its pool's row, in the runner's words", async () => {
    pools = [a_pool("builds")];
    notHeld = [
      {
        root: "/projects/alpha",
        name: "alpha",
        why: "that folder is not there",
        pools: ["builds"],
      },
    ];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    const notice = await waitFor(() => {
      const found = group.querySelector('[data-cause="project-not-held:/projects/alpha"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(notice).toHaveTextContent(
      "The runner that alpha's chats run on does not hold alpha, so no chat starts or answers there.",
    );
    // On the row of the pool its chats run on, the runner's words set apart.
    expect(notice.closest("section.pool-detail")).toHaveAccessibleName("builds");
    expect(notice.querySelector("bdi")).toHaveTextContent("that folder is not there");

    await userEvent.click(within(notice).getByRole("button", { name: "Dismiss" }));
    await waitFor(() =>
      expect(group.querySelector('[data-cause="project-not-held:/projects/alpha"]')).toBeNull(),
    );
  });

  it("says a pool does not move to this version when its release has no runner image", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.16",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 0,
      held: 0,
      named: false,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /The release of 0\.4\.2-dev\.17 has no runner image, so the pool does not move to 0\.4\.2-dev\.17 and stays on its runner\./,
      ),
    ).toBeInTheDocument();
  });

  it("says the pool stays on its runner when purlis has said nothing of this version's release (#10066)", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.16",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 0,
      held: 0,
      named: null,
      newer: false,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /The pool stays on its runner, with its sign-ins, until 0\.4\.2-dev\.17 needs a newer one\./,
      ),
    ).toBeInTheDocument();
    expect(group).not.toHaveTextContent(/has no runner image/);
    expect(within(group).queryByRole("button", { name: "Update runner" })).toBeNull();
  });

  it("says a newer runner image is available, and Update runner asks first, then moves the pool to it (#10066)", async () => {
    pools = [a_pool("builds")];
    version = {
      runner: "0.4.2-dev.16",
      why: null,
      desktop: "0.4.2-dev.17",
      follows: true,
      draining: 0,
      held: 0,
      named: true,
      newer: true,
      waiting: 0,
      owed: [],
      owed_why: null,
      left: [],
      not_checked: [],
      older: [],
    };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(
      await within(group).findByText(
        /A newer runner image, of purlis 0\.4\.2-dev\.17, is available\. Pool builds's runner still works with this version, so it keeps its sign-ins\./,
      ),
    ).toBeInTheDocument();
    expect(group).not.toHaveTextContent(/until 0\.4\.2-dev\.17 needs a newer one/);

    await userEvent.click(within(group).getByRole("button", { name: "Update runner…" }));
    const asked = await screen.findByRole("alertdialog", { name: "Replace pool builds's runner?" });
    expect(asked).toHaveTextContent(/Chats running now carry on on the old runner until they end/);
    // When the sign-ins move, whose they are, and why not sooner, before the press (#10425).
    await waitFor(() =>
      expect(asked).toHaveTextContent(
        /Sign-ins \(claude\) move once nothing on the old runner is left to finish or bring back\. Until then, new chats ask you to sign in, because only one runner holds a sign-in at a time\./,
      ),
    );
    expect(asked).not.toHaveTextContent(/Signed in there now/);
    expect(calls).not.toContainEqual({ cmd: "pool_setup_move_runner", args: { pool: "builds" } });

    await userEvent.click(within(asked).getByRole("button", { name: "Replace the runner" }));

    await vi.waitFor(() =>
      expect(calls).toContainEqual({ cmd: "pool_setup_move_runner", args: { pool: "builds" } }),
    );
  });
});

describe("The guide to setting a pool up on a cluster (#4537)", () => {
  const GUIDE = "https://github.com/purlis/purlis/blob/main/docs/cluster-pool-setup.md";

  it("opens from where a cluster pool is added, and stays there when the check fails", async () => {
    render(<App />);
    await palette("Add a pool…");
    const first = await screen.findByRole("dialog", { name: "Add a pool" });
    expect(within(first).queryByRole("button", { name: "Here's how" })).toBeNull();
    await userEvent.click(within(first).getByRole("radio", { name: /Cluster/ }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Here's how" }));
    await waitFor(() => expect(opened).toEqual([GUIDE]));
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Here's how" })).toBeInTheDocument();
  });

  it("is no longer offered in the pools settings, where Add a cluster pool… leads to Pool setup (#4492)", async () => {
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await within(group).findByRole("button", { name: "Add a cluster pool…" });
    expect(within(group).queryByRole("button", { name: "Here's how" })).toBeNull();
  });
});

describe("The limits an error sends the person to a pool's page for (#10847)", () => {
  it.each([
    ["Docker", () => (pools = [a_pool("box")])],
    ["cluster", () => (clusters = [a_cluster_pool("box")])],
    [
      "native SSH",
      () => (natives = [{ name: "box", route: "ssh://ada@build-box", fingerprint: "SHA256:abc" }]),
    ],
  ])("are in a %s pool's Settings, and one set there is saved", async (_kind, kept) => {
    kept();
    poolLimits = CODE_LIMITS;
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    await userEvent.click(within(detail).getByRole("tab", { name: "Settings" }));
    await userEvent.click(within(detail).getByRole("button", { name: /^Limits of pool box/ }));
    const code = await within(detail).findByRole("region", { name: "Code" });
    const size = within(code).getByRole("textbox", { name: "Largest code sent to a runner MiB" });
    await userEvent.type(size, "2944{Enter}");
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "pool_limit_set",
        args: { pool: "box", key: "codeSize", value: 2944 },
      }),
    );
  });
});

describe("A machine that runs chats without Docker (#10266)", () => {
  const BOX: NativeHostRow = {
    name: "box",
    route: "ssh://ada@build-box",
    fingerprint: "SHA256:abc",
  };

  it("says where a signed-out profile is signed in, as a Docker pool does (#10267)", async () => {
    natives = [BOX];
    profileAnswers = [[a_profile("work", "signed-out")]];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    const tab = within(detail).getByRole("tab", { name: "Profiles" });
    await waitFor(() => expect(tab).toHaveAccessibleDescription("1 signed out"));
    await userEvent.click(tab);
    const profiles = await within(detail).findByRole("grid", { name: "Profiles on pool box" });
    expect(
      within(profiles).getByRole("button", { name: "Sign in: work on pool box" }),
    ).toBeEnabled();
  });

  it("is listed with where it is, its key and whether it answers", async () => {
    natives = [BOX];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    expect(within(detail).getByText("ssh://ada@build-box")).toBeInTheDocument();
    expect(within(detail).getByText("SHA256:abc")).toBeInTheDocument();
    expect(await within(detail).findByText("Linked")).toBeInTheDocument();
    // Every rule holds on a newer kernel, so nothing is said of them.
    expect(within(detail).queryByText("Sandbox")).toBeNull();
  });

  it("says which sandbox rules are off on an older kernel (#10268)", async () => {
    natives = [{ ...BOX, rules_off: "Network rules are off: an older kernel." }];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    expect(within(detail).getByText("Sandbox")).toBeInTheDocument();
    expect(within(detail).getByText("Network rules are off: an older kernel.")).toBeInTheDocument();
  });

  it("says an older version still runs and what it waits for, until it has gone (#10451)", async () => {
    natives = [
      {
        ...BOX,
        older: [
          { version: "0.5.0", chats: 1 },
          { version: "0.5.1", chats: 2 },
          { version: "0.5.2", chats: null },
        ],
      },
    ];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    expect(
      within(detail).getByText(/^purlis 0\.5\.0 still runs until its 1 chat ends\./),
    ).toBeInTheDocument();
    expect(
      within(detail).getByText(/^purlis 0\.5\.1 still runs until its 2 chats end\./),
    ).toBeInTheDocument();
    expect(
      within(detail).getByText(/^purlis 0\.5\.2 still runs until its chats end\./),
    ).toBeInTheDocument();

    natives = [BOX];
    await rereadPools();
    await waitFor(() => expect(within(detail).queryByText("Older version")).toBeNull());
  });

  it("offers how it is reached in its Settings, to change in place (#10265)", async () => {
    natives = [BOX];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    await userEvent.click(within(detail).getByRole("tab", { name: "Settings" }));
    await within(detail).findByRole("textbox", { name: "The machine's address" });
    expect(within(detail).getByText(/It has to be the same machine/)).toBeInTheDocument();
  });

  it("is removed once the person agrees, told that its chats stop and its files stay", async () => {
    natives = [BOX];
    const group = await poolsPage();
    const detail = await within(group).findByRole("region", { name: "box" });
    await userEvent.click(within(detail).getByRole("tab", { name: "Settings" }));
    await userEvent.click(within(detail).getByRole("button", { name: "Remove pool box" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool box?" });
    expect(within(asked).getByText(/Files chats left there stay/)).toBeInTheDocument();
    const remove = within(asked).getByRole("button", { name: "Remove pool" });
    await waitFor(() => expect(remove).toBeEnabled());
    await userEvent.click(remove);
    await waitFor(() => expect(natives).toEqual([]));
  });
});

describe("A cluster pool (#3292)", () => {
  const refusedAdd = async () => {
    render(<App />);
    await palette("Add a pool…");
    const first = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(first).getByRole("radio", { name: /Cluster/ }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "team");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Pool" }), "default");
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Key from your admin" }),
      OPERATOR_KEY,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    await within(dialog).findByText(OPERATOR_KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));
    return dialog;
  };

  it("asks about the program its context signs in with before its key is checked", async () => {
    signsInUnasked = true;
    render(<App />);
    await palette("Add a pool…");
    const first = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(first).getByRole("radio", { name: /Cluster/ }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Pool" }), "default");
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Key from your admin" }),
      OPERATOR_KEY,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    const yes = await within(dialog).findByRole("button", { name: "Run this program" });
    expect(calls.some((one) => one.cmd === "cluster_pool_key")).toBe(false);
    await questionSettles();
    await userEvent.click(yes);
    expect(await within(dialog).findByText(OPERATOR_KEY)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Run this program" })).toBeNull();
  });

  it("offers what its refusal came with, beside its words (spec #4275)", async () => {
    addRefused = {
      words: "the cluster operator did not vouch.",
      limit: {
        pool: "team",
        hits: [
          {
            key: "vouchWait",
            plain: "Longest wait for a runner",
            unit: "minutes",
            in_force: 5,
            team_suggests: false,
            needed: 5,
            suggested: 10,
          },
        ],
      },
    };
    const dialog = await refusedAdd();
    expect(await within(dialog).findByText(/did not vouch/)).toBeInTheDocument();
    const box = await within(dialog).findByRole("textbox", { name: /Longest wait for a runner/ });
    expect(box).toHaveValue("10");
  });

  it("says a refusal in a bare sentence, and offers nothing beside it", async () => {
    addRefused = "the command was not allowed";
    const dialog = await refusedAdd();
    expect(await within(dialog).findByText(/was not allowed/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: /Longest wait/ })).toBeNull();
  });

  it("is added from the same dialog once the key pasted from the admin is the Pool's (#4495)", async () => {
    render(<App />);
    await palette("Add a pool…");
    const first = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(first).getByRole("radio", { name: /Cluster/ }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Name" }), "team");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Pool" }), "default");
    // Nothing is added before its key is confirmed, and nothing of it is shown before the paste.
    expect(within(dialog).queryByRole("button", { name: "Add pool" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    expect(
      await within(dialog).findByText(/Paste the key your cluster's admin gave you/),
    ).toBeInTheDocument();
    const box = within(dialog).getByRole("textbox", { name: "Key from your admin" });
    await userEvent.type(box, "ed25519:" + "cd".repeat(32));
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    expect(await within(dialog).findByText(/isn't the one pool default names/)).toBeInTheDocument();
    expect(within(dialog).queryByText(OPERATOR_KEY)).toBeNull();
    await userEvent.clear(box);
    await userEvent.type(box, OPERATOR_KEY);
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    expect(await within(dialog).findByText(OPERATOR_KEY, { selector: "code" })).toBeInTheDocument();
    expect(clustersAdded).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Add pool" }));
    await waitFor(() =>
      expect(clustersAdded).toEqual([
        {
          name: "team",
          kubeconfig: null,
          context: "team",
          pool: "default",
          pasted: OPERATOR_KEY,
          vouch_wait: null,
        },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add a pool" })).toBeNull());
    // Its runner keeps none of this machine's profiles: nothing to sign in there.
    expect(screen.queryByRole("dialog", { name: /Sign your profiles in/ })).toBeNull();
  });

  it("takes the key away when what names the cluster changes after it was checked", async () => {
    render(<App />);
    await palette("Add a pool…");
    const first = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.click(within(first).getByRole("radio", { name: /Cluster/ }));
    const dialog = await screen.findByRole("dialog", { name: "Add a pool" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Pool" }), "default");
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Key from your admin" }),
      OPERATOR_KEY,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Check its key" }));
    await within(dialog).findByText(OPERATOR_KEY, { selector: "code" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Pool" }), "s");
    expect(within(dialog).queryByText(OPERATOR_KEY, { selector: "code" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Check its key" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Add a pool" })).toBeNull());
  });

  const PIN = '{"engine":"ABCD","hostKey":"ssh-ed25519 AAAA"}';
  const MINE = "Only me, and people I trust with my logins";
  const onAnother = (owned: boolean): PoolRow => ({
    ...a_pool("build-box"),
    machine: "lab",
    owned,
    over: "ssh",
    pin: PIN,
  });
  const poolsGroup = async () => {
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    return screen.findByRole("region", { name: "Pools" });
  };
  const marks = () => calls.filter((call) => call.cmd === "set_remote_pool_owned");

  it("on another machine asks who can sign in there, not sure until the person says otherwise and saves (#6271)", async () => {
    pools = [onAnother(false)];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await within(group).findByRole("radiogroup", { name: "Who can sign in to lab?" });
    expect(
      within(group).getByRole("radio", { name: /Others might, or I.m not sure/ }),
    ).toBeChecked();
    await userEvent.click(within(group).getByRole("radio", { name: MINE }));
    expect(marks()).toEqual([]);
    await userEvent.click(
      within(group).getByRole("button", { name: "Save who can sign in to lab" }),
    );
    await waitFor(() => expect(pools[0]?.owned).toBe(true));
    expect(marks()[0]?.args).toEqual({ name: "build-box", owned: true, pin: PIN });
    await waitFor(() => expect(within(group).getByRole("radio", { name: MINE })).toBeChecked());
    expect(within(group).queryByRole("switch", { name: "This is my own" })).toBeNull();
  });

  it("says before a change of image when the sign-ins move, and why not sooner (#10174, #10410)", async () => {
    pools = [a_pool("build-box")];
    const group = await poolsGroup();
    // Its runner has said where each stands: claude is signed in there, and work is not.
    await openTab(group, "Profiles");
    await within(group).findByText(/^Signed in on pool build-box\.$/);
    await openTab(group, "Settings");
    await userEvent.click(
      await within(group).findByRole("radio", { name: "Runs chats and builds code" }),
    );
    const said = within(group).getByText(/^New chats start on a new runner/);
    expect(said).toHaveTextContent(
      "Sign-ins (claude) move once nothing on the old runner is left to finish or bring back.",
    );
    expect(said).toHaveTextContent(
      "Until then, new chats ask you to sign in, because only one runner holds a sign-in at a time.",
    );
    expect(said).toHaveTextContent(
      "If a chat ran without the sandbox, sign-ins don't move, and you sign in again.",
    );
  });

  it("changes what a pool runs on a press, to the image that builds code (#9610)", async () => {
    pools = [a_pool("build-box")];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    const kinds = await within(group).findByRole("radiogroup", {
      name: "What pool build-box runs",
    });
    expect(within(kinds).getByRole("radio", { name: "Runs chats" })).toBeChecked();
    expect(within(kinds).getByText(/About 2 GB/)).toBeTruthy();
    await userEvent.click(within(kinds).getByRole("radio", { name: "Runs chats and builds code" }));
    // Nothing changes until the press: a new runner is made for it.
    expect(calls.some((call) => call.cmd === "set_docker_pool_image_kind")).toBe(false);
    await userEvent.click(within(group).getByRole("button", { name: "Change runner" }));
    await waitFor(() => expect(pools[0]?.image_kind).toBe("dev_lane"));
    expect(calls.filter((call) => call.cmd === "set_docker_pool_image_kind")[0]?.args).toEqual({
      name: "build-box",
      kind: "dev_lane",
    });
    await waitFor(() =>
      expect(within(group).queryByRole("button", { name: "Change runner" })).toBeNull(),
    );
  });

  const TEAM = `registry.example.com/team/runner@sha256:${"1".repeat(64)}`;

  it("moves a pool to a team's own image by its digest, and back (#10265)", async () => {
    pools = [a_pool("build-box")];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    const own = await within(group).findByRole("radio", { name: "My team's own image" });
    expect(within(group).queryByRole("textbox", { name: "Image, by digest" })).toBeNull();
    await userEvent.click(own);
    const change = within(group).getByRole("button", { name: "Change runner" });
    // Without an image there is nothing to change to.
    expect(change).toHaveAttribute("aria-disabled", "true");
    await userEvent.click(change);
    expect(calls.some((call) => call.cmd === "set_docker_pool_own_image")).toBe(false);
    await userEvent.type(within(group).getByRole("textbox", { name: "Image, by digest" }), TEAM);
    await userEvent.click(change);
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "set_docker_pool_own_image",
        args: { name: "build-box", image: TEAM },
      }),
    );
    await waitFor(() =>
      expect(within(group).queryByRole("button", { name: "Change runner" })).toBeNull(),
    );
    expect(within(group).getByRole("textbox", { name: "Image, by digest" })).toHaveValue(TEAM);

    await userEvent.click(within(group).getByRole("radio", { name: "Runs chats" }));
    await userEvent.click(within(group).getByRole("button", { name: "Change runner" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "set_docker_pool_image_kind",
        args: { name: "build-box", kind: "runner" },
      }),
    );
  });

  it("moves to a team's own image on Enter, and never loads the window anew (#10265)", async () => {
    pools = [a_pool("build-box")];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await userEvent.click(await within(group).findByRole("radio", { name: "My team's own image" }));
    const sent: boolean[] = [];
    const heard = (event: Event) => {
      sent.push(!event.defaultPrevented);
      event.preventDefault();
    };
    window.addEventListener("submit", heard);
    try {
      const image = within(group).getByRole("textbox", { name: "Image, by digest" });
      await userEvent.type(image, `${TEAM}{Enter}`);
    } finally {
      window.removeEventListener("submit", heard);
    }
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "set_docker_pool_own_image",
        args: { name: "build-box", image: TEAM },
      }),
    );
    expect(sent).toEqual([false]);
  });

  it("tries the team's own image again where the change to it failed (#10265)", async () => {
    pools = [
      {
        ...a_pool("build-box"),
        changing: {
          id: 7,
          kind: "runner",
          image: TEAM,
          at: { state: "failed", why: "the image is missing what a runner needs. It has no git." },
        },
      },
    ];
    const group = await poolsGroup();
    expect(await within(group).findByText(/It has no git\./)).toBeInTheDocument();
    await userEvent.click(within(group).getByRole("button", { name: "Try again" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "set_docker_pool_own_image",
        args: { name: "build-box", image: TEAM },
      }),
    );
  });

  /** The pool `build-box`, its runner being changed to build code, as far as `at` says. */
  const changingTo = (at: PoolChangeAt, id = 1): PoolRow => ({
    ...a_pool("build-box"),
    ...(at.state === "done" ? { image_kind: "dev_lane" as const } : {}),
    changing: { id, kind: "dev_lane", at },
  });

  it("says where a runner's change has got to, and its end, however long it takes (#10241)", async () => {
    // Settings opened while it runs: the window asked for it earlier, and waits on no answer.
    pools = [changingTo({ state: "pulling" })];
    version = { ...version, newer: true };
    const group = await poolsGroup();
    const said = await within(group).findByText(/Changing pool build-box's runner/);
    expect(said).toHaveTextContent(/getting the image that builds code, about 2 GB/);
    // Nothing else changes its runner meanwhile.
    const update = await within(group).findByRole("button", { name: "Update runner…" });
    expect(update).toHaveAttribute("aria-disabled", "true");
    expect(inTheList(group, "build-box")).toHaveAccessibleDescription("Changing its runner…");
    const steps = within(group).getByRole("list", { name: "Steps of the change" });
    const now = () => steps.querySelector('[aria-current="step"]');
    expect(now()).toHaveTextContent("Get the image, about 2 GB");

    pools = [changingTo({ state: "making" })];
    await waitFor(() => expect(said).toHaveTextContent(/making the new runner/), { timeout: 4000 });
    expect(now()).toHaveTextContent("Make the new runner");
    await openTab(group, "Settings");
    const kinds = within(group).getByRole("radiogroup", { name: "What pool build-box runs" });
    for (const kind of within(kinds).getAllByRole("radio")) expect(kind).toBeDisabled();

    // The new runner is of this version's image, so nothing newer is offered once it is asked.
    version = { ...version, newer: false };
    pools = [changingTo({ state: "done" })];
    await within(group).findByText(/Pool build-box now runs chats and builds code/, undefined, {
      timeout: 4000,
    });
    expect(within(kinds).getByRole("radio", { name: "Runs chats and builds code" })).toBeChecked();
    expect(within(group).queryByRole("button", { name: /Chang(e runner|ing…)/ })).toBeNull();
    await userEvent.click(within(group).getByRole("tab", { name: "Overview" }));
    await within(group).findByText(/Pool build-box now runs chats and builds code/);
    await waitFor(() =>
      expect(within(group).queryByRole("button", { name: "Update runner…" })).toBeNull(),
    );
  }, 15_000);

  it("says why a runner's change failed until the person puts it away (#10241)", async () => {
    pools = [changingTo({ state: "failed", why: "Docker did not answer." })];
    const group = await poolsGroup();
    const said = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-image-not-changed:build-box"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(said).toHaveTextContent(
      "purlis couldn't change pool build-box's runner: Docker did not answer.",
    );
    await userEvent.click(within(said).getByRole("button", { name: "Try again" }));
    await waitFor(() =>
      expect(calls).toContainEqual({
        cmd: "set_docker_pool_image_kind",
        args: { name: "build-box", kind: "dev_lane" },
      }),
    );
    await userEvent.click(within(said).getByRole("button", { name: /Dismiss/ }));
    await waitFor(() =>
      expect(group.querySelector('[data-cause="pool-image-not-changed:build-box"]')).toBeNull(),
    );
    await openTab(group, "Settings");
    expect(within(group).getByRole("radio", { name: "Runs chats and builds code" })).toBeChecked();
  });

  it("over SSH connects when a project opens until the person turns it off (#7866)", async () => {
    pools = [{ ...onAnother(true), warms_on_open: true }];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    const warm = await within(group).findByRole("switch", {
      name: "Connect to lab when a project opens",
    });
    expect(warm).toBeChecked();
    expect(warm).toHaveAccessibleDescription(/purlis connects to lab and checks its engine/);
    await userEvent.click(warm);
    await waitFor(() => expect(pools[0]?.warms_on_open).toBe(false));
    expect(calls.filter((call) => call.cmd === "set_pool_warms_on_open")[0]?.args).toEqual({
      name: "build-box",
      on: false,
    });
    await waitFor(() => expect(warm).not.toBeChecked());
    expect(warm).toHaveAccessibleDescription(/only when a chat needs it/);
  });

  it("on this machine has no connection to make when a project opens (#7866)", async () => {
    pools = [a_pool("builds")];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await within(group).findByRole("button", { name: "Remove pool builds" });
    expect(within(group).queryByRole("switch", { name: /when a project opens/ })).toBeNull();
  });

  it("on another machine sends nothing while the keyboard moves through the answers (#6271)", async () => {
    pools = [onAnother(true)];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    const mine = await within(group).findByRole("radio", { name: MINE });
    mine.focus();
    await userEvent.keyboard("{ArrowUp}");
    await userEvent.keyboard("{ArrowDown}");
    await userEvent.keyboard("{ArrowUp}");
    expect(marks()).toEqual([]);
    expect(pools[0]?.owned).toBe(true);
  });

  it("on another machine asks before taking back the mark, which forgets the pool's logins (#6271)", async () => {
    pools = [onAnother(true)];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await userEvent.click(
      await within(group).findByRole("radio", { name: /Others might, or I.m not sure/ }),
    );
    await userEvent.click(
      within(group).getByRole("button", { name: "Save who can sign in to lab" }),
    );
    const asked = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-forget-logins:build-box"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(asked).toHaveTextContent(/forgets the logins you allowed on pool build-box/);
    expect(marks()).toEqual([]);
    // Dismissed, nothing changes and the answer kept is shown again.
    await userEvent.click(within(asked).getByRole("button", { name: /Dismiss/ }));
    await waitFor(() => expect(within(group).getByRole("radio", { name: MINE })).toBeChecked());
    expect(marks()).toEqual([]);
    await userEvent.click(
      within(group).getByRole("radio", { name: /Others might, or I.m not sure/ }),
    );
    await userEvent.click(
      within(group).getByRole("button", { name: "Save who can sign in to lab" }),
    );
    const again = await waitFor(() => {
      const found = group.querySelector('[data-cause="pool-forget-logins:build-box"]');
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    await userEvent.click(within(again).getByRole("button", { name: "Forget its logins" }));
    await waitFor(() => expect(pools[0]?.owned).toBe(false));
    expect(marks()[0]?.args).toEqual({ name: "build-box", owned: false, pin: PIN });
  });

  it("on another machine whose pin changed does not say only you sign in there (#6271)", async () => {
    pools = [onAnother(true)];
    link = {
      state: "pin_changed",
      change: {
        pool: "build-box",
        host: "lab",
        what: "key",
        pinned: "SHA256:old",
        now: "SHA256:new",
        title: "Pool build-box's machine changed",
        said: "Pool build-box's machine shows another key than the one you trusted.",
      },
    };
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await within(group).findByText(/shows another key than the one you trusted/);
    expect(within(group).queryByRole("radio", { name: MINE })).toBeNull();
    expect(within(group).queryByText(MINE)).toBeNull();
  });

  it("over TLS says its CA is what is pinned, not a key (#6271)", async () => {
    pools = [{ ...onAnother(false), over: "tls" }];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await within(group).findByRole("radiogroup", { name: "Who can sign in to lab?" });
    expect(within(group).getByText(/If lab's CA ever changes/)).toBeInTheDocument();
    expect(within(group).queryByText(/key ever changes/)).toBeNull();
  });

  const removeIt = async (group: HTMLElement, name: string) => {
    await userEvent.click(
      await within(group).findByRole("button", { name: `Remove pool ${name}` }),
    );
    const asked = await screen.findByRole("alertdialog", { name: `Remove pool ${name}?` });
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));
  };
  const NO_ANSWER =
    "lab didn't answer on port 22. Check that it's on and on this network, and connect your VPN if you use one.";

  it("on another machine that doesn't answer offers Forget it here, which forgets the pool here and says what stays there", async () => {
    pools = [onAnother(true)];
    removeCame = { state: "unreachable", why: NO_ANSWER, host: "lab" };
    const group = await poolsGroup();
    await openTab(group, "Settings");
    expect(within(group).queryByRole("button", { name: "Forget it here" })).toBeNull();
    await removeIt(group, "build-box");
    const forget = await within(group).findByRole("button", { name: "Forget it here" });
    expect(
      within(group).getByText(
        /lab didn.t answer on port 22\..*Nothing was removed\. Forget it here forgets pool build-box on this machine without contacting lab\. Whatever may be left on lab stays there: its runner.s container and home volume, the browsers it ran, and the logins given on it\. lab still lists this machine as the runner.s peer\./,
      ),
    ).toBeInTheDocument();
    expect(forgotten).toEqual([]);
    // A machine that doesn't answer is never contacted: Forget alone.
    expect(within(group).queryByRole("button", { name: "Remove" })).toBeNull();
    await userEvent.click(forget);
    await waitFor(() => expect(forgotten).toEqual(["build-box"]));
    await waitFor(() =>
      expect(within(group).queryByRole("button", { name: "Remove pool build-box" })).toBeNull(),
    );
    expect(
      await screen.findByText(
        /container c0ffee and its home volume purlis-home-build-box stay on lab/,
      ),
    ).toBeInTheDocument();
    expect(within(group).queryByRole("button", { name: "Forget it here" })).toBeNull();
  });

  it("on another machine that answers and refuses offers Remove beside Forget it here, and Remove goes on to clean it (#7187)", async () => {
    pools = [onAnother(true)];
    removeCame = {
      state: "refused",
      why: "lab didn't accept your sign-in.",
      host: "lab",
    };
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await removeIt(group, "build-box");
    expect(await within(group).findByRole("button", { name: "Forget it here" })).toBeEnabled();
    expect(despiteChecks).toEqual([false]);
    // Remove, beside Forget: asked again, it goes on instead of stopping at the check.
    removeCame = undefined;
    await userEvent.click(within(group).getByRole("button", { name: "Remove" }));
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool build-box?" });
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));
    await waitFor(() => expect(despiteChecks).toEqual([false, true]));
    expect(forgotten).toEqual([]);
  });

  it("on another machine that answers and refuses with no offer of Forget it here is only an error", async () => {
    pools = [onAnother(true)];
    removeCame = { refused: "lab didn't accept your sign-in." };
    const group = await poolsGroup();
    await openTab(group, "Settings");
    await removeIt(group, "build-box");
    expect(await screen.findByText(/lab didn.t accept your sign-in/)).toBeInTheDocument();
    expect(within(group).queryByRole("button", { name: "Forget it here" })).toBeNull();
    expect(forgotten).toEqual([]);
  });

  it("on this machine's own Docker asks nobody who can sign in (#6271)", async () => {
    pools = [a_pool("here")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    await within(group).findByRole("heading", { name: "here" });
    expect(within(group).queryByRole("radiogroup", { name: /Who can sign in/ })).toBeNull();
  });

  it("is off until the person says This is my own, which says who else can read it", async () => {
    clusters = [a_cluster_pool("team")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Settings");
    const mine = await within(group).findByRole("switch", { name: "This is my own" });
    expect(mine).not.toBeChecked();
    expect(mine).toHaveAccessibleDescription(/cluster's admins.*can read what it holds/);
    await userEvent.click(mine);
    await waitFor(() => expect(clusters[0].owned).toBe(true));
    await waitFor(() =>
      expect(within(group).getByRole("switch", { name: "This is my own" })).toBeChecked(),
    );
    await userEvent.click(within(group).getByRole("switch", { name: "This is my own" }));
    await waitFor(() => expect(clusters[0].owned).toBe(false));
  });

  it("lists no profile until it is marked, then its profiles with Sign in, as a Docker pool's (#3819)", async () => {
    clusters = [a_cluster_pool("team")];
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Profiles");
    expect(
      await within(group).findByText(
        /go to pool team's runner, and sign in there, only once you turn on This is my own/,
      ),
    ).toBeInTheDocument();
    expect(within(group).queryByRole("grid", { name: "Profiles on pool team" })).toBeNull();
    expect(profilesAsked).toEqual([]);
    await openTab(group, "Settings");
    await userEvent.click(within(group).getByRole("switch", { name: "This is my own" }));
    await waitFor(() => expect(profilesAsked).toContain("team"));
    await openTab(group, "Profiles");
    const profiles = await findGrid(within(group), "Profiles on pool team");
    expect(
      within(profiles).getByRole("button", { name: "Sign in: work on pool team" }),
    ).toBeInTheDocument();
    expect(within(group).queryByText(/lasts only for this claim/)).toBeNull();
  });

  it("on a fresh claim says a sign-in there lasts only for this claim (#3819)", async () => {
    clusters = [{ ...a_cluster_pool("team"), owned: true }];
    freshClaim = true;
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    await openTab(group, "Profiles");
    expect(
      await within(group).findByText(
        "Pool team's runner keeps nothing once it ends, so a sign-in there lasts only as long as the runner.",
      ),
    ).toBeInTheDocument();
  });

  it("takes a changed kubeconfig or context without being added again (#10265)", async () => {
    clusters = [a_cluster_pool("team")];
    const group = await poolsGroup();
    await openTab(group, "Settings");
    const context = await within(group).findByRole("textbox", { name: "Context" });
    expect(context).toHaveValue("team");
    await userEvent.type(within(group).getByRole("textbox", { name: "Kubeconfig" }), "~/new.yaml");
    await userEvent.clear(context);
    await userEvent.type(context, "team-renamed");
    await userEvent.click(within(group).getByRole("button", { name: "Check and save" }));
    await waitFor(() => expect(context).toHaveValue("team-renamed"));
    expect(calls).toContainEqual({
      cmd: "set_cluster_pool_context",
      args: { name: "team", kubeconfig: "~/new.yaml", context: "team-renamed" },
    });
    expect(await within(group).findByText(/It reaches the same cluster\./)).toBeInTheDocument();
  });

  it("whose cluster names another operator key has the key-changed Notice with Remove", async () => {
    clusters = [a_cluster_pool("team")];
    link = { state: "operator_key_changed" };
    render(<App />);
    const nav = await yourSettings();
    await userEvent.click(await within(nav).findByRole("button", { name: "Pools" }));
    const group = await screen.findByRole("region", { name: "Pools" });
    expect(await within(group).findByText(/another cluster operator key/)).toBeInTheDocument();
    await userEvent.click(within(group).getAllByRole("button", { name: "Remove" })[0]);
    const asked = await screen.findByRole("alertdialog", { name: "Remove pool team?" });
    expect(
      within(asked).getByText(/claim is deleted from your team's cluster/),
    ).toBeInTheDocument();
    // Remove pool is pressed once the question names what goes back (#4678).
    await waitFor(() =>
      expect(within(asked).getByRole("button", { name: "Remove pool" })).toBeEnabled(),
    );
    await userEvent.click(within(asked).getByRole("button", { name: "Remove pool" }));
    await waitFor(() => expect(removed).toEqual(["team"]));
  });
});

describe("owedSaid", () => {
  const now = Date.UTC(2026, 10, 6, 12);
  const opened = (secondsAgo: number) => Math.floor(now / 1000) - secondsAgo;
  const owing = (secondsAgo: number): PoolVersion => ({
    runner: "0.4.2",
    why: null,
    desktop: "0.4.2",
    follows: true,
    draining: 1,
    held: 0,
    named: null,
    newer: false,
    waiting: 0,
    owed: [{ path: "/p/alpha", name: "alpha", opened: opened(secondsAgo), open_now: false }],
    owed_why: null,
    left: [],
    not_checked: [],
    older: [],
  });

  it("says how many whole days ago a closed project was last opened", () => {
    expect(owedSaid(owing(3600), now)).toContain("was last opened less than a day ago.");
    expect(owedSaid(owing(-3600), now)).toContain("was last opened less than a day ago.");
    expect(owedSaid(owing(86_400 + 1), now)).toContain("was last opened 1 day ago.");
    expect(owedSaid(owing(2 * 86_400), now)).toContain("was last opened 2 days ago.");
  });

  it("tells two projects in folders of the same name apart by where they are", () => {
    const two = owing(0);
    two.owed = [
      { path: "/a/app", name: "app", opened: opened(0), open_now: true },
      { path: "/b/app", name: "app", opened: opened(0), open_now: true },
    ];
    expect(owedSaid(two, now)).toContain("on that runner: /a/app, /b/app.");
  });

  it("says nothing where no project is waited on", () => {
    expect(owedSaid({ ...owing(0), owed: [] }, now)).toBeUndefined();
    expect(owedSaid(undefined, now)).toBeUndefined();
  });
});

describe("a pool's line in the list", () => {
  const LINKED: PoolLink = { state: "linked" };
  const at = (over: Partial<PoolVersion>): PoolVersion => ({ ...version, ...over });
  const out = { kept: [a_profile("work", "signed-out")], addable: [], fresh_claim: false };

  it("says the first thing the pool needs, a runner's change before all", () => {
    const failed = { id: 1, kind: "runner" as const, at: { state: "failed" as const, why: "no" } };
    const all = { link: LINKED, version: at({ newer: true, held: 1 }), profiles: out };
    expect(stateOf({ ...all, change: { ...failed, at: { state: "pulling" } } }).says).toBe(
      "Changing its runner…",
    );
    expect(stateOf({ ...all, link: { state: "key_changed" }, change: failed }).says).toBe(
      "Key changed",
    );
    expect(stateOf({ ...all, change: failed }).says).toBe("Change failed");
    expect(stateOf(all).says).toBe("Sign-in needed");
    expect(stateOf({ ...all, profiles: undefined }).says).toBe("Holds work");
    expect(stateOf({ link: LINKED, version: at({ newer: true }) }).says).toBe("Update available");
    expect(stateOf({ link: LINKED, version: at({}) })).toEqual({ tone: "ok", says: "Linked" });
    expect(stateOf({ link: "asking" }).says).toBe("Asking its runner…");
  });

  it("says an update or a replacement that runs, or was refused, before a sign-in", () => {
    const all = { link: LINKED, version: at({ newer: true }), profiles: out };
    expect(stateOf({ ...all, work: { runs: true, failed: undefined } }).says).toBe(
      "Changing its runner…",
    );
    expect(stateOf({ ...all, work: { runs: false, failed: "Update failed" } }).says).toBe(
      "Update failed",
    );
  });

  it("says its sign-ins could not be read, where nothing else is needed", () => {
    const profiles = { trouble: "The runner did not answer." };
    expect(stateOf({ link: LINKED, version: at({}), profiles }).says).toBe("Sign-ins not read");
    expect(stateOf({ link: LINKED, version: at({ newer: true }), profiles }).says).toBe(
      "Update available",
    );
  });

  it("is heard how a change ended only where no Notice of it is on screen", () => {
    const failed = { id: 1, kind: "runner" as const, at: { state: "failed" as const, why: "no" } };
    const said = (tab: "overview" | "settings" | undefined, work?: string) =>
      endedUnseen("a", { change: work === undefined ? failed : undefined, failed: work, tab });
    expect(said(undefined)).toBe("Pool a: Change failed.");
    expect(said("settings")).toBeUndefined();
    expect(said("overview", "Update failed")).toBeUndefined();
    expect(said("settings", "Update failed")).toBe("Pool a: Update failed.");
    expect(said("overview", "Replace failed")).toBe("Pool a: Replace failed.");
  });

  it("counts an older runner once, however it is said of", () => {
    expect(olderRunners(undefined)).toBe(0);
    expect(olderRunners(at({}))).toBe(0);
    expect(olderRunners(at({ draining: 1, left: ["a", "b"] }))).toBe(1);
    expect(olderRunners(at({ draining: 2, held: 1 }))).toBe(3);
    expect(olderRunners(at({ owed_why: "machine.json is not valid JSON" }))).toBe(1);
  });
});

describe("memorySaid", () => {
  it("says gigabytes as a person does, and less than one in MiB", () => {
    expect(memorySaid(4096)).toBe("4 GB");
    expect(memorySaid(1536)).toBe("1.5 GB");
    expect(memorySaid(512)).toBe("512 MiB");
  });
});
