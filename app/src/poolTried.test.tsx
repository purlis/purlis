// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, expect, it } from "vitest";
import { POOL_TRIED } from "./poolSetupAsked";
import { forgetPools, usePools } from "./pools";

afterEach(() => {
  cleanup();
  clearMocks();
  forgetPools();
});

/** #9952: any chat's start proves its pool, not only Try it's, and Pools may be open then. */
it("reads the pools again as one gains its proof, so its row stops saying no chat has started", async () => {
  let unfinished = true;
  mockIPC(
    (cmd) =>
      cmd === "docker_pools" ? { pools: [{ name: "builds", unfinished }], clusters: [] } : null,
    { shouldMockEvents: true },
  );
  const { result } = renderHook(() => usePools());
  const offered = () => {
    const read = result.current.read;
    return read.state === "read" ? read.shown.pools.map((pool) => pool.unfinished) : undefined;
  };
  await waitFor(() => expect(offered()).toEqual([true]));

  unfinished = false;
  await act(() => emit(POOL_TRIED, null));

  await waitFor(() => expect(offered()).toEqual([false]));
});
