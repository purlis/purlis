// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import type { Painting } from "../drawn";
import { paintingWindow } from "./painting";

const PAINTS: Painting = { frames: 2, waitedMs: 34, visibility: "visible" };
const PAINTS_NOTHING: Painting = { frames: 0, waitedMs: 5000, visibility: "visible" };

/** The window's answers in turn, and whether it was asked to come forward. */
function windowThat(...answers: Painting[]) {
  const asked = { forward: 0 };
  return {
    asked,
    painted: async () => answers.shift() ?? PAINTS_NOTHING,
    forward: (how: () => Promise<string>) => async () => {
      asked.forward += 1;
      return how();
    },
  };
}

describe("the bench's window is ready once it paints frames (#7737)", () => {
  it("measures a window that paints, and never asks who is in front", async () => {
    // The benchmark Mac (run 46311226246): LaunchServices names no app in front, yet the
    // window paints every frame, as the paint check before every spec had just seen.
    const window = windowThat(PAINTS);
    const said = await paintingWindow({
      painted: window.painted,
      bringForward: window.forward(async () => {
        throw new Error("no app was in front");
      }),
    });
    expect(said).toBe("it paints frames");
    expect(window.asked.forward).toBe(0);
  });

  it("brings a window that paints nothing forward, and measures it once it paints", async () => {
    const window = windowThat(PAINTS_NOTHING, PAINTS);
    const said = await paintingWindow({
      painted: window.painted,
      bringForward: window.forward(async () => "activated itself"),
    });
    expect(said).toBe("it paints frames once it activated itself");
    expect(window.asked.forward).toBe(1);
  });

  it("refuses a window that paints nothing even once it is in front, with the paint check's cause", async () => {
    const window = windowThat(PAINTS_NOTHING, PAINTS_NOTHING);
    await expect(
      paintingWindow({
        painted: window.painted,
        bringForward: window.forward(async () => "already in front"),
      }),
    ).rejects.toThrow(
      /the window painted 0 frames in 5000 ms .*behind the lock screen.*\. Asked to come forward, it was already in front, and still painted nothing/,
    );
  });

  it("refuses a window that paints nothing and cannot come forward, naming the app in front", async () => {
    const window = windowThat(PAINTS_NOTHING, PAINTS_NOTHING);
    await expect(
      paintingWindow({
        painted: window.painted,
        bringForward: window.forward(async () => {
          throw new Error(
            "the app (pid 33003) is not in front, so its window draws nothing (pid 845 (Finder) was in front): it asked to be activated",
          );
        }),
      }),
    ).rejects.toThrow(
      /the window painted 0 frames in 5000 ms .*\. Asked to come forward, it could not: the app \(pid 33003\) is not in front.*pid 845 \(Finder\) was in front/,
    );
  });

  it("measures a window that paints by the time bringing it forward has failed", async () => {
    const window = windowThat(PAINTS_NOTHING, PAINTS);
    expect(
      await paintingWindow({
        painted: window.painted,
        bringForward: window.forward(async () => {
          throw new Error("System Events did not answer in 10 s");
        }),
      }),
    ).toBe(
      "it paints frames, though bringing it forward failed: System Events did not answer in 10 s",
    );
  });

  it("counts a single frame as painting nothing, as the paint check does", async () => {
    const window = windowThat({ frames: 1, waitedMs: 5000, visibility: "visible" }, PAINTS);
    expect(
      await paintingWindow({
        painted: window.painted,
        bringForward: window.forward(async () => "brought forward by System Events"),
      }),
    ).toBe("it paints frames once it was brought forward by System Events");
  });
});
