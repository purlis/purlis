// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, renderHook, screen, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import { AddDockerPoolHost } from "./AddDockerPool";
import { forgetPools, POOLS, startAddingAPool, usePools } from "./pools";
import { hearSettingsShown, type SettingsAt } from "./settings/show";

afterEach(() => {
  act(() => forgetPools());
  stop?.();
  cleanup();
  clearMocks();
});

const core = () =>
  mockIPC((cmd) =>
    cmd === "docker_pools"
      ? { pools: [], clusters: [], defaults: null, suspend_after: null, yours: true }
      : null,
  );

let stop: (() => void) | undefined;

/** What Settings was asked to show, and what its Pools page shows. */
function settingsAsked() {
  const asked: SettingsAt[] = [];
  stop = hearSettingsShown((at) => asked.push(at));
  const { result } = renderHook(() => usePools().page);
  return { asked, page: result };
}

describe("Add a pool… (#4484, #10265)", () => {
  it("sets a Docker pool up in Settings › Pools for the project in front, and draws no form", async () => {
    core();
    const { asked, page } = settingsAsked();
    render(<AddDockerPoolHost plane="/p" />);
    act(() => startAddingAPool());
    await waitFor(() =>
      expect(asked).toEqual([{ level: "you", plane: "/p", link: { group: POOLS } }]),
    );
    expect(page.current).toMatchObject({ settingUp: true, onSetup: true });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("sets a cluster pool up there on the cluster path, keeping the kind first, and draws no form (#4492)", async () => {
    const asked: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      asked.push({ cmd, args });
      return cmd === "docker_pools"
        ? { pools: [], clusters: [], defaults: null, suspend_after: null, yours: true }
        : null;
    });
    const { page } = settingsAsked();
    render(<AddDockerPoolHost plane="/p" />);
    act(() => startAddingAPool("cluster"));
    await waitFor(() => expect(page.current.onSetup).toBe(true));
    expect(asked).toContainEqual({
      cmd: "pool_setup_choose_cluster",
      args: { context: null, kubeconfig: null },
    });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("keeps its dialog for a cluster pool only where no project can hold Pool setup", async () => {
    core();
    render(<AddDockerPoolHost />);
    act(() => startAddingAPool("cluster"));
    expect(await screen.findByRole("dialog")).toBeTruthy();
  });
});
