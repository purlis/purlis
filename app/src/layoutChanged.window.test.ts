// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { waitFor } from "@testing-library/react";
import { emit, listen } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { DEFAULT_NOTIFICATIONS, NOTIFICATIONS } from "./notificationPrefs";
import { RAIL_MODE } from "./railMode";
import { onScreenReaderMode } from "./screenReader";
import {
  forgetThisLaunch,
  LAYOUT_CHANGED,
  listenForLayoutChanges,
  type LayoutChanged,
} from "./regions";
import { onTextSizes, setTextSize, textSizes } from "./textSize";
import { GLOBAL } from "./windowprefs";

/**
 * **Two windows never put back each other's preferences** (#9988). A window writes only the
 * keys it changed, and tells every window which keys those were and what they hold now; each
 * other window takes them into its own copy and the stores that read them, writing nothing.
 */

const PATH = "/home/op/.config/purlis/layout.json";

/** Every patch the window asked the core to write, parsed. */
let written: Record<string, unknown>[] = [];
/** Every "layout changed" this window told. */
let told: LayoutChanged[] = [];
let stop: (() => void) | undefined;

beforeEach(() => {
  (globalThis as Record<string, unknown>)[GLOBAL] = {
    layout: {
      path: PATH,
      found: true,
      document: { version: 2, regions: [], rail: "auto", text: { window: 14, terminal: 13 } },
      trouble: null,
    },
    theme: { path: "", found: false, document: null, trouble: null },
  };
  forgetThisLaunch();
  written = [];
  told = [];
  mockIPC(
    (cmd, args) => {
      if (cmd === "write_layout") written.push(JSON.parse((args as { text: string }).text));
      return null;
    },
    { shouldMockEvents: true },
  );
});
afterEach(() => {
  stop?.();
  stop = undefined;
  clearMocks();
  vi.useRealTimers();
});

describe("a preference changed in this window", () => {
  it("is written as the one key it changed, and every window is told it", async () => {
    const unlisten = await listen<LayoutChanged>(LAYOUT_CHANGED, ({ payload }) => {
      told.push(payload);
    });
    stop = unlisten;
    RAIL_MODE.set("shown");
    await waitFor(() => expect(written).toHaveLength(1));
    // The rail back at its default is taken out of the file: null, and nothing else sent.
    expect(written[0]).toEqual({ version: 2, rail: null });
    await waitFor(() => expect(told).toHaveLength(1));
    expect(told[0]).toEqual({ from: "main", patch: { version: 2, rail: null } });
  });

  it("is written as the text sizes alone when a size changed", async () => {
    vi.useFakeTimers();
    setTextSize("window", 18);
    await vi.runAllTimersAsync();
    expect(written).toEqual([{ version: 2, text: { window: 18, terminal: 13 } }]);
  });
});

describe("a layout changed in another window", () => {
  it("updates this window's copy and the stores that read it, and writes nothing", async () => {
    stop = listenForLayoutChanges();
    const sized: number[] = [];
    const unsize = onTextSizes((sizes) => sized.push(sizes.window));
    expect(RAIL_MODE.value()).toBe("auto");

    await emit(LAYOUT_CHANGED, {
      from: "split-1",
      patch: {
        version: 2,
        rail: null,
        text: { window: 20, terminal: 13 },
        notifications: { ...DEFAULT_NOTIFICATIONS, finishedAfter: 12 },
      },
    } satisfies LayoutChanged);

    await waitFor(() => expect(RAIL_MODE.value()).toBe("shown"));
    expect(textSizes().window).toBe(20);
    expect(sized).toEqual([20]);
    expect(NOTIFICATIONS.value().finishedAfter).toBe(12);
    unsize();
    // Nothing this window holds was changed by it, so nothing is written back.
    await new Promise((settled) => setTimeout(settled, 400));
    expect(written).toEqual([]);
  });

  it("reaches what listens for a preference, such as every chat's terminal", async () => {
    stop = listenForLayoutChanges();
    const heard: boolean[] = [];
    const unheard = onScreenReaderMode((on) => heard.push(on));

    await emit(LAYOUT_CHANGED, {
      from: "split-1",
      patch: { version: 2, screenReader: true },
    } satisfies LayoutChanged);

    await waitFor(() => expect(heard).toEqual([true]));
    unheard();
    await new Promise((settled) => setTimeout(settled, 0));
    expect(written).toEqual([]);
  });

  it("is not taken in again by the window that told it", async () => {
    stop = listenForLayoutChanges();
    await emit(LAYOUT_CHANGED, {
      from: "main",
      patch: { version: 2, rail: null },
    } satisfies LayoutChanged);
    await new Promise((settled) => setTimeout(settled, 0));
    expect(RAIL_MODE.value()).toBe("auto");
  });
});
