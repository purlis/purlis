// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import {
  REPOS_GLANCE,
  REPOS_MODEL_CHANGED,
  type Disk,
  type DiskPressure,
  type LowDisks,
  type Pressure,
} from "./bindings";
import App from "./App";
import { forgetLowDisks } from "./lowDisk";
import { forgetRailMode } from "./railMode";
import { aModel, anEvent, aWorkspace } from "./ReposView.fixtures";
import { showNotices } from "./test-strips";

/**
 * **The title bar says when the disk is low** (#10747, D-DISK-13, R-258), on the real window with
 * the core mocked: a notice on the chip of each workspace with a folder on the disk, and one line
 * in the Notices centre, both from what the core says of the disks. The numbers are the core's:
 * the window holds no limit.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const PLANE = "/home/dev/plane";
const GB = 1e9;
const ON: Pressure = { kind: "on", threshold: 50 * GB };
const FLOOR: Pressure = { kind: "floor" };

const aLowDisk = (free: number, over: Partial<DiskPressure> = {}): DiskPressure => ({
  mount: "/",
  pressure: ON,
  free_bytes: free * GB,
  hysteresis: 5 * GB,
  named: false,
  ...over,
});

/** What the core says: these disks low, each holding a folder of each of `workspaces`. */
const low = (pressure: DiskPressure[], workspaces: string[] = ["alpha"]): LowDisks => ({
  pressure,
  notices:
    pressure.length === 0
      ? []
      : workspaces.map((workspace) => ({
          workspace,
          notices: pressure.map(({ mount }) => ({ mount })),
        })),
});

const ROOMY = low([]);

/** One project with `alpha` and `beta` pinned; `low_disks` answers `answer`. */
function core(answer: LowDisks | Promise<LowDisks>) {
  const asked: string[] = [];
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      asked.push(cmd);
      if (cmd === "low_disks") return answer;
      if (cmd === "repos_model") return aModel([aWorkspace([], undefined, "alpha")]);
      if (cmd === "open_plane") return { plane: a.path, ask: null };
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: ["steward"],
          persona: "steward",
          unfiled: [],
          workspaces: ["alpha", "beta"].map((name) => ({
            name,
            path: `${PLANE}/workspaces/${name}`,
            vision: "",
            todos: [],
            chats: [],
          })),
        };
      if (cmd === "plane_pins")
        return {
          project: false,
          workspaces: ["alpha", "beta"],
          missing: [],
          order: ["alpha", "beta"],
          certain: true,
        };
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      if (cmd === "alerts_everywhere") return [{ plane: PLANE, alerts: [], stopped: null }];
      if (
        [
          "opened_chats",
          "chat_states",
          "chats_that_would_not_start",
          "running_sessions",
          "extensions_on",
          "reopened_focuses",
          "worktree_list",
        ].includes(cmd)
      )
        return [];
      return null;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

const opened = () =>
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );

/** What a window that does not hold the Repos view is sent. */
const glance = async (now: LowDisks, plane = PLANE) =>
  act(async () => {
    await emit(REPOS_GLANCE, { plane, badge: 0, ...now });
  });

/** What one that does is sent: the head, whose disks and notices are the same. */
let generation = 0;
const head = async (disks: Disk[], noticed: string[]) =>
  act(async () => {
    const model = {
      ...aModel(
        ["alpha", "beta"].map((name) => ({
          ...aWorkspace([], undefined, name),
          notices: noticed.includes(name) ? [{ mount: disks[0].mount }] : [],
        })),
      ),
      disks,
    };
    await emit(REPOS_MODEL_CHANGED, { ...anEvent(++generation, model), plane: PLANE });
  });

const aDisk = (mount: string, free: number, pressure: Pressure): Disk => ({
  mount,
  free_bytes: free * GB,
  size_bytes: 400 * GB,
  read_at: "2026-12-27T12:00:00Z",
  pressure,
  waiting_for_disk: [],
  hysteresis: 5 * GB,
  cleared: null,
});

const bar = () => screen.getByTestId("title-bar");
const queryDot = (workspace: string) =>
  within(bar()).queryByRole("button", {
    name: new RegExp(`^Show the (\\d+ )?notices? on ${workspace}`),
  });
const findDot = (workspace: string) =>
  waitFor(() => {
    const dot = queryDot(workspace);
    if (dot === null) throw new Error(`no dot on ${workspace}'s chip yet`);
    return dot;
  });
const findCard = (workspace: string) =>
  screen.findByRole("region", { name: `Notices for ${workspace}` });
/** The card of `workspace`'s chip, brought up by its dot. */
async function openCard(workspace: string) {
  await userEvent.click(await findDot(workspace));
  return findCard(workspace);
}
/** The window is up, and has heard what the core answered. */
const untilAsked = (asked: string[]) => waitFor(() => expect(asked).toContain("low_disks"));

beforeEach(() => {
  generation = 0;
  globalThis.localStorage.clear();
  forgetLowDisks();
});

afterEach(() => {
  cleanup();
  clearMocks();
  forgetRailMode();
});

describe("a low disk on the workspace's chip (#10747)", () => {
  it("says what is free on the chip of each workspace with a folder there, by its shape too", async () => {
    core(low([aLowDisk(38)]));
    opened();
    const dot = await findDot("alpha");
    // Never by colour alone: a triangle, and "warning" in its name.
    expect(dot).toHaveAttribute("data-kind", "warning");
    const card = await openCard("alpha");
    expect(card).toHaveTextContent("Disk is low: 38 GB free.");
    expect(queryDot("beta")).toBeNull();
  });

  it("offers Dismiss and nothing else, since no view it could open is there", async () => {
    core(low([aLowDisk(38)]));
    opened();
    const card = await openCard("alpha");
    expect(
      within(card)
        .getAllByRole("button")
        .map((one) => one.getAttribute("aria-label") ?? one.textContent),
    ).toEqual(["Dismiss"]);
  });

  it("says the disk is almost full under the floor, then goes once there is room", async () => {
    const asked = core(ROOMY);
    opened();
    await untilAsked(asked);
    await glance(low([aLowDisk(12, { pressure: FLOOR })]));
    const card = await openCard("alpha");
    expect(card).toHaveTextContent("Disk is almost full: 12 GB free.");

    // Under the threshold again, it is only low.
    await glance(low([aLowDisk(17.6)]));
    await waitFor(() => expect(card).toHaveTextContent("Disk is low: 18 GB free."));
    await glance(ROOMY);
    await waitFor(() => expect(queryDot("alpha")).toBeNull());
    expect(screen.queryByRole("region", { name: "Notices for alpha" })).toBeNull();
  });

  it("names each disk where more than one holds folders", async () => {
    core(
      low([
        aLowDisk(38, { named: true, mount: "/data" }),
        aLowDisk(9.25, { named: true, pressure: FLOOR }),
      ]),
    );
    opened();
    const card = await openCard("alpha");
    expect(card).toHaveTextContent("Disk is low: 38 GB free on /data.");
    expect(card).toHaveTextContent("Disk is almost full: 9.3 GB free on /.");
  });

  it("follows the Repos model's head in a window that holds the view", async () => {
    const asked = core(ROOMY);
    opened();
    await untilAsked(asked);
    await head([aDisk("/", 38, ON)], ["beta"]);
    expect(await openCard("beta")).toHaveTextContent("Disk is low: 38 GB free.");
    expect(queryDot("alpha")).toBeNull();
    await head([aDisk("/data", 38, ON), aDisk("/", 300, { kind: "off" })], ["beta"]);
    await waitFor(async () =>
      expect(await findCard("beta")).toHaveTextContent("Disk is low: 38 GB free on /data."),
    );
    await head([aDisk("/", 60, { kind: "off" })], []);
    await waitFor(() => expect(queryDot("beta")).toBeNull());
  });

  it("keeps what an event said over an answer that was already on its way", async () => {
    let answers: (now: LowDisks) => void = () => {};
    const asked = core(new Promise<LowDisks>((done) => (answers = done)));
    opened();
    await untilAsked(asked);
    await glance(low([aLowDisk(38)]));
    await findDot("alpha");
    await act(async () => answers(ROOMY));
    expect(queryDot("alpha")).not.toBeNull();
  });

  it("draws nothing for another project's disks", async () => {
    const asked = core(ROOMY);
    opened();
    await untilAsked(asked);
    await glance(low([aLowDisk(12)]), "/home/dev/other");
    expect(queryDot("alpha")).toBeNull();
  });
});

describe("dismissing it (#10747)", () => {
  it("stays away until free space falls a further step, on every chip and in the centre", async () => {
    core(low([aLowDisk(38)], ["alpha", "beta"]));
    opened();
    await showNotices();
    const inCentre = () => document.querySelectorAll('[data-cause="disk-low:/"]');
    const card = await openCard("alpha");
    // One line in the centre, whatever the number of workspaces, beside the card's.
    await waitFor(() => expect(inCentre()).toHaveLength(2));
    await userEvent.click(within(card).getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(inCentre()).toHaveLength(0));
    expect(queryDot("alpha")).toBeNull();
    expect(queryDot("beta")).toBeNull();

    await glance(low([aLowDisk(33.5)], ["alpha", "beta"]));
    expect(queryDot("alpha")).toBeNull();
    await glance(low([aLowDisk(33)], ["alpha", "beta"]));
    expect(await openCard("alpha")).toHaveTextContent("Disk is low: 33 GB free.");
    expect(queryDot("beta")).not.toBeNull();
    // Back, it stays back: a little room more is not a second dismissal.
    await glance(low([aLowDisk(34)], ["alpha", "beta"]));
    expect(await findCard("alpha")).toHaveTextContent("Disk is low: 34 GB free.");
    expect(queryDot("beta")).not.toBeNull();
  });

  it("is forgotten once the disk has room, so the next time it is low is said", async () => {
    core(low([aLowDisk(38)]));
    opened();
    const card = await openCard("alpha");
    await userEvent.click(within(card).getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(queryDot("alpha")).toBeNull());
    await glance(ROOMY);
    await glance(low([aLowDisk(49)]));
    expect(await openCard("alpha")).toHaveTextContent("Disk is low: 49 GB free.");
  });
});
