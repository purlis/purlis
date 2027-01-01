// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupShown, PoolSetupStep } from "../src/bindings";
import { ConnectStep } from "../src/poolsetup/ConnectStep";
import { beginAWalk, pickTheMachine, tabsAdded, typeTheMachinesAddress } from "./poolsetup";
import { leaveSettings } from "./settings";

/**
 * **Pool setup's walks against the page they walk**: the helpers of `poolsetup.ts`, with the driver
 * stood in for by this page. Two moments of CI job 164391445282 are held here: Connect's list of
 * machines coming after the walk looked for it, and a walk begun under the Settings a failed walk
 * left up.
 */

/** What `aria/<name>` finds here: a box by its label, or a button by its words. */
const named = (name: string) =>
  screen.queryByRole("textbox", { name }) ?? screen.queryByRole("button", { name });

/** Waits as the driver does. */
async function until(look: () => unknown, said = "timed out"): Promise<void> {
  for (const end = Date.now() + 10_000; ;) {
    if (await look()) return;
    if (Date.now() > end) throw new Error(said);
    await act(() => new Promise((done) => setTimeout(done, 20)));
  }
}

// Longer than `until` waits, so a wait that runs out says what it waited for.
vi.setConfig({ testTimeout: 20_000 });

vi.mock("@wdio/globals", () => ({
  browser: {
    execute: (run: (...args: unknown[]) => unknown, ...args: unknown[]) =>
      act(() => Promise.resolve(run(...args))),
    waitUntil: (look: () => unknown, of?: { timeoutMsg?: string }) => until(look, of?.timeoutMsg),
    pause: () => Promise.resolve(),
  },
  $: (selector: string) => {
    const find = () => named(selector.replace(/^aria\//, ""));
    const there = () => Promise.resolve(find() !== null);
    return {
      isExisting: there,
      isDisplayed: there,
      isClickable: there,
      getValue: () => Promise.resolve((find() as HTMLInputElement).value),
      setValue: (value: string) => {
        fireEvent.change(find() as HTMLElement, { target: { value } });
        return Promise.resolve();
      },
      waitForDisplayed: () => until(there, `element ("${selector}") still not displayed`),
    };
  },
}));

afterEach(() => {
  cleanup();
  clearMocks();
  document.body.replaceChildren();
});

const ADDRESS = "pool@127.0.0.1:2222";
const PODMAN = { name: "parity-podman", route: "ssh://pool@127.0.0.1:2223", identity: null };

/**
 * Connect with no machine picked yet, over a core that lists one Podman connection `after` ms from
 * now and keeps the machine that is picked. Answers with what reads the route it kept.
 */
function connectListingAMachine(after: number): () => string | null {
  const stepOn = (route: string | null) =>
    ({
      id: "connect",
      name: "Connect",
      state: "current",
      findings: [],
      checks: [],
      parts: [],
      machine: route === null ? null : { route, identity: null, context: null, host: "127.0.0.1" },
    }) as unknown as PoolSetupStep;
  let kept: string | null = null;
  mockIPC((cmd, args) => {
    if (cmd === "pool_setup_podman_connections")
      return new Promise((done) => setTimeout(() => done([PODMAN]), after));
    if (cmd === "pool_setup_machine") kept = (args as { route: string | null }).route;
    return cmd === "pool_setup_ssh_hosts" || cmd === "pool_setup_docker_contexts" ? [] : null;
  });
  function Page() {
    const [step, setStep] = useState(() => stepOn(null));
    return (
      <ConnectStep
        step={step}
        shown={{ kind: "remote-docker", pool: null, steps: [step] } as unknown as PoolSetupShown}
        plane="p"
        onShown={() => {}}
        changed={() => setStep(stepOn(kept))}
        onNext={() => {}}
      />
    );
  }
  render(<Page />);
  return () => kept;
}

describe("a walk on Connect", () => {
  it.each([0, 100, 600])(
    "types the machine's address, where the machines are listed %i ms after it looks",
    async (after) => {
      const kept = connectListingAMachine(after);
      await typeTheMachinesAddress(ADDRESS, "127.0.0.1");
      await until(() => named("Connect to 127.0.0.1"), "no Connect to 127.0.0.1");
      expect(kept()).toBe(`ssh://${ADDRESS}`);
    },
  );

  it("waits for a machine it names to be listed", async () => {
    connectListingAMachine(100);
    await pickTheMachine(PODMAN.name);
    expect(screen.getByRole<HTMLInputElement>("radio", { name: /parity-podman/ }).checked).toBe(
      true,
    );
  });
});

describe("a walk begun after one that failed", () => {
  it("leaves the Settings it left up first, so the strip's own empty tab is none it added", async () => {
    // Settings covers the work, whose strip is drawn again as Done leaves it.
    const cover = document.createElement("section");
    cover.setAttribute("aria-label", "Settings");
    cover.setAttribute("data-settings-cover", "");
    const done = document.createElement("button");
    done.textContent = "Done";
    done.onclick = () => {
      cover.remove();
      document.body.insertAdjacentHTML(
        "beforeend",
        '<div data-strip="Tabs"><div role="tab"><span class="tab-name">Empty tab</span></div></div>',
      );
    };
    cover.append(done);
    document.body.append(cover);

    expect(await beginAWalk([])).toEqual(["Empty tab"]);
    await leaveSettings();
    expect(await tabsAdded()).toEqual([]);
  });
});
