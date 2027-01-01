// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AddDockerPoolHost } from "./AddDockerPool";
import type { PoolSetupAdded, PoolSetupLeft, PoolSetupShown, PoolSetupStep } from "./bindings";
import { PoolSetup } from "./PoolSetup";
import { POOL_SETUP_STARTED } from "./poolSetupAsked";
import {
  forgetPools,
  forgetPoolSetupStarts,
  goOnSettingUpAPool,
  startAddingAPool,
  startPoolSetupOn,
  stopAddingAPool,
} from "./pools";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => undefined) }));

const step = (id: string, name: string, state: string, more: Partial<PoolSetupStep> = {}) =>
  ({
    id,
    name,
    state,
    line: null,
    findings: [],
    next: null,
    skippable: false,
    see: null,
    checks: [],
    ...more,
  }) as PoolSetupStep;

const action = (id: string, label: string) => ({
  id,
  label,
  does: `${label}: what it does.`,
  command: null,
  url: null,
});

/** Setup ended on dev-box: every step done, as the core reads it once Try it passed. */
const FINISHED: PoolSetupShown = {
  kind: "docker",
  pool: "dev-box",
  name: null,
  at: null,
  noticed: false,
  others: [],
  recommended: "docker",
  contexts: {
    names: [],
    recommended: null,
    chosen: null,
    pools: [],
    joining: false,
    pinned: null,
    key_changed: false,
    signs_in: null,
    kubeconfig: null,
  },
  steps: [
    step("where", "Where chats run", "done", { line: "Docker on this Mac" }),
    step("pool", "Pool", "done", { line: "dev-box" }),
    step("signins", "Sign-ins", "done"),
    step("identity", "Agent identity", "skipped"),
    step("try", "Try it", "done"),
  ],
};

/** A new pool's setup, from its first step, with dev-box kept. */
const NEW: PoolSetupShown = {
  kind: "docker",
  pool: null,
  name: null,
  at: "where",
  noticed: false,
  others: ["dev-box"],
  recommended: "docker-2",
  contexts: {
    names: [],
    recommended: null,
    chosen: null,
    pools: [],
    joining: false,
    pinned: null,
    key_changed: false,
    signs_in: null,
    kubeconfig: null,
  },
  steps: [
    step("where", "Where chats run", "current", {
      findings: ["Docker is ready."],
      next: action("use-docker", "Continue with Docker"),
    }),
    step("pool", "Pool", "later"),
    step("signins", "Sign-ins", "later"),
    step("identity", "Agent identity", "later"),
    step("try", "Try it", "later"),
  ],
};

const NAMING: PoolSetupShown = {
  ...NEW,
  at: "pool",
  steps: [
    step("where", "Where chats run", "done", { line: "Docker on this Mac" }),
    step("pool", "Pool", "current", { next: action("create-pool", "Create the pool") }),
    step("signins", "Sign-ins", "later"),
    step("identity", "Agent identity", "later"),
    step("try", "Try it", "later"),
  ],
};

/** A new pool's setup left on the Pool step with a name typed. */
const UNFINISHED: PoolSetupShown = { ...NAMING, name: "builds" };

/** The core as Pool setup's commands reach it: what it reads, and what Add does. */
function core(
  start: PoolSetupShown,
  left: PoolSetupLeft | null = null,
  unpicked: string | null = null,
) {
  let now = start;
  const calls: string[] = [];
  const added: unknown[] = [];
  const answer = (cmd: string, args: unknown) => {
    calls.push(cmd);
    if (cmd === "pool_setup") return now;
    if (cmd === "pool_setup_add") {
      // Add always starts a new pool, whatever setup was left unfinished (#9925).
      now = NEW;
      added.push(args);
      return { left, unpicked } satisfies PoolSetupAdded;
    }
    if (cmd === "pool_setup_choose_docker") {
      now = NAMING;
      return null;
    }
    if (cmd === "runner_image_of_this_version") return { state: "ours", image: "img@sha256:a" };
    return null;
  };
  mockIPC(answer, { shouldMockEvents: true });
  return Object.assign(calls, {
    /** What each Add was asked with. */
    added,
    /** Add pressed in another window: the setup on file is started again, and each window told. */
    addedIn: async (window: string) => {
      now = NEW;
      await act(() => emit(POOL_SETUP_STARTED, { window, left }));
    },
  });
}

/** The window as Add a pool… reaches it: the host that routes it, and a new pool's setup. */
function Window({ open = false }: { open?: boolean }) {
  return (
    <>
      <AddDockerPoolHost plane="/p" />
      {open && <PoolSetup plane="/p" />}
    </>
  );
}

afterEach(() => {
  act(() => {
    stopAddingAPool();
    forgetPools();
    forgetPoolSetupStarts();
  });
  cleanup();
  clearMocks();
});

describe("Add a pool… with a pool already made (#6256)", () => {
  it("opens step 1 of a new pool, not the last pool's finished setup", async () => {
    const calls = core(FINISHED);
    render(<Window open />);
    expect(await screen.findByRole("heading", { name: "dev-box is ready" })).toBeTruthy();

    act(() => startAddingAPool());

    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
    expect(calls).toContain("pool_setup_add");
  });

  it("leaves the name empty and recommends one no pool has", async () => {
    core(FINISHED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "dev-box is ready" });
    act(() => startAddingAPool());
    await userEvent.click(await screen.findByRole("button", { name: "Continue with Docker" }));

    const name = await screen.findByRole("textbox", { name: "Name" });
    expect((name as HTMLInputElement).value).toBe("");
    expect(name.getAttribute("placeholder")).toBe("docker-2");
    expect(screen.getByText(/Recommended: docker-2\./)).toBeTruthy();
  });

  it("opens step 1 even while another setup is unfinished, never that setup (#9925)", async () => {
    const calls = core(UNFINISHED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "Name your pool" });

    act(() => startAddingAPool());

    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
    expect(calls).toContain("pool_setup_add");
    expect(screen.queryByRole("button", { name: "Start over" })).toBeNull();
  });

  it("ends a finished setup with Add another pool, which starts a new one", async () => {
    const calls = core(FINISHED);
    render(<Window open />);
    await userEvent.click(await screen.findByRole("button", { name: "Add another pool" }));

    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
    expect(calls).toContain("pool_setup_add");
  });

  it("is started over by Pool setup… once the setup kept has made its pool (#10265)", async () => {
    const calls = core(FINISHED);
    render(<Window />);

    await act(() => goOnSettingUpAPool("/p"));
    render(<PoolSetup plane="/p" />);

    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
    expect(calls).toContain("pool_setup_add");
  });

  it("is gone on with by Pool setup… while the setup kept has made none (#10265)", async () => {
    const calls = core(UNFINISHED);
    render(<Window />);

    await act(() => goOnSettingUpAPool("/p"));
    render(<PoolSetup plane="/p" />);

    expect(await screen.findByRole("heading", { name: "Name your pool" })).toBeTruthy();
    expect(calls).not.toContain("pool_setup_add");
  });
});

/** A setup with a name typed and Docker chosen, which made no pool. */
const HALF_TYPED: PoolSetupLeft = { pool: null, name: "builds", kind: "docker" };

/** The notice titled `title`, its sentence with it. */
async function saidUnder(title: string): Promise<HTMLElement> {
  const status = (await screen.findByText(title)).closest<HTMLElement>('[role="status"]');
  if (status === null) throw new Error(`"${title}" is not in a notice`);
  return status;
}

describe("Add says what it replaced (#9952)", () => {
  it("says which half-typed setup it dropped, until dismissed", async () => {
    core(UNFINISHED, HALF_TYPED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "Name your pool" });

    act(() => startAddingAPool());

    const said = await saidUnder("Your unfinished setup was dropped");
    expect(said).toHaveTextContent(
      "It had made no pool, so there is none to finish. Its name was builds, and it was to run in Docker on this machine.",
    );
    expect(screen.getByRole("heading", { name: "Where should your chats run?" })).toBeTruthy();
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(screen.queryByText("Your unfinished setup was dropped")).toBeNull();
  });

  it("says a setup with only a kind chosen was dropped", async () => {
    core(NAMING, { pool: null, name: null, kind: "cluster" });
    render(<Window open />);
    await screen.findByRole("heading", { name: "Name your pool" });

    act(() => startAddingAPool());

    expect(await saidUnder("Your unfinished setup was dropped")).toHaveTextContent(
      "It was to run on a Kubernetes cluster.",
    );
  });

  it("says nothing here of a setup whose pool stays: its row in Pools offers it", async () => {
    core(FINISHED, { pool: "dev-box", name: null, kind: "docker" });
    render(<Window open />);
    await screen.findByRole("heading", { name: "dev-box is ready" });

    act(() => startAddingAPool());

    await screen.findByRole("heading", { name: "Where should your chats run?" });
    expect(screen.queryByText(/dropped|started over/)).toBeNull();
  });

  it("starts another window's open setup from the new one, and says so", async () => {
    const theCore = core(UNFINISHED, HALF_TYPED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "Name your pool" });

    await theCore.addedIn("window-2");

    expect(await saidUnder("Pool setup was started over in another window")).toHaveTextContent(
      "Its name was builds",
    );
    expect(screen.getByRole("heading", { name: "Where should your chats run?" })).toBeTruthy();
    expect(theCore).not.toContain("pool_setup_add");
  });

  it("names the pool another window's open setup was on, which stays", async () => {
    const theCore = core(FINISHED, { pool: "dev-box", name: null, kind: "docker" });
    render(<Window open />);
    await screen.findByRole("heading", { name: "dev-box is ready" });

    await theCore.addedIn("window-2");

    expect(await saidUnder("Pool setup was started over in another window")).toHaveTextContent(
      "Pool dev-box is kept, in Settings › Pools.",
    );
  });

  it("says nothing in a Pool setup opened only after another window's Add", async () => {
    const theCore = core(UNFINISHED, HALF_TYPED);
    const { rerender } = render(<Window />);

    await theCore.addedIn("window-2");
    rerender(<Window open />);

    await screen.findByRole("heading", { name: "Where should your chats run?" });
    expect(screen.queryByText("Pool setup was started over in another window")).toBeNull();
  });

  it("says it no more once the tab it was said in is closed", async () => {
    const theCore = core(UNFINISHED, HALF_TYPED);
    const { rerender } = render(<Window open />);
    await screen.findByRole("heading", { name: "Name your pool" });
    await theCore.addedIn("window-2");
    await saidUnder("Pool setup was started over in another window");

    rerender(<Window />);
    rerender(<Window open />);

    await screen.findByRole("heading", { name: "Where should your chats run?" });
    expect(screen.queryByText("Pool setup was started over in another window")).toBeNull();
  });

  it("does not take its own Add for another window's", async () => {
    const theCore = core(NEW, HALF_TYPED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "Where should your chats run?" });

    await theCore.addedIn("main");

    expect(screen.queryByText("Pool setup was started over in another window")).toBeNull();
  });
});

describe("Connect again, on the machine a pool's Docker context names now (#6268, #9952)", () => {
  const prefill = { route: "ssh://me@build-box", context: "build-box" };

  it("has Add keep the machine itself, so no window hears of the setup before it is whole", async () => {
    const theCore = core(FINISHED);
    render(<Window open />);
    await screen.findByRole("heading", { name: "dev-box is ready" });

    await act(() => startPoolSetupOn(prefill));

    expect(theCore.added).toEqual([{ on: prefill }]);
    expect(theCore).not.toContain("pool_setup_docker_context");
    expect(theCore).not.toContain("pool_setup_machine");
  });

  it("starts the new setup all the same where the machine could not be kept, and says why", async () => {
    core(FINISHED, null, "Your Docker has no context named build-box now.");
    render(<Window open />);
    await screen.findByRole("heading", { name: "dev-box is ready" });

    const why = await act(() => startPoolSetupOn(prefill));

    expect(why).toBe("Your Docker has no context named build-box now.");
    expect(
      await screen.findByRole("heading", { name: "Where should your chats run?" }),
    ).toBeTruthy();
  });
});
