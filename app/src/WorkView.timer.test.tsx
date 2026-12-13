// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { commands, type SlowMoment } from "./bindings";
import { ProjectShownProvider } from "./projectShown";
import { WorkView } from "./WorkView";
import { forgetWorkOpenings, workChatStarted } from "./workStart";
import { SOME_WORK } from "./workRows.fixtures";

/**
 * **The Work view's outcome bar restarts its timer where the person comes back to it** (#9523):
 * a window left with the Work view in front for hours, then a chat started, is not an hours-long
 * sample. Its project back in front, or the window focused again, starts the timer again.
 */

const PLANE = "/home/dev/plane";

let now: number;
let written: SlowMoment[];

beforeEach(() => {
  now = 0;
  written = [];
  vi.spyOn(performance, "now").mockImplementation(() => now);
  vi.spyOn(commands, "recordSlow").mockImplementation((moment) => {
    written.push(moment);
    return Promise.resolve({ status: "ok", data: null });
  });
  mockIPC((cmd) => (cmd === "work_model" ? SOME_WORK : null));
});

afterEach(() => {
  cleanup();
  clearMocks();
  forgetWorkOpenings();
  vi.restoreAllMocks();
});

const view = (shown: boolean) => (
  <ProjectShownProvider value={shown}>
    <WorkView plane={PLANE} workspace="alpha" changed={0} onShowChat={() => {}} />
  </ProjectShownProvider>
);

/** Lets the frame be painted, so what runs behind the paint has run. */
const painted = () => act(() => new Promise((done) => setTimeout(done, 30)));

const startedAfter = () =>
  written.filter((one) => one.kind === "work_start").map((one) => (one as { ms: number }).ms);

describe("the Work view's timer", () => {
  it("starts again when its project is shown again", async () => {
    const { rerender } = render(view(true));
    await painted();

    now = 3_600_000;
    rerender(view(false));
    await painted();
    now = 7_200_000;
    rerender(view(true));
    await painted();
    now = 7_205_000;
    workChatStarted(PLANE, "alpha");

    expect(startedAfter()).toEqual([5_000]);
  });

  it("starts again when the window is focused again, after hours away", async () => {
    render(view(true));
    await painted();

    now = 3 * 3_600_000;
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await painted();
    now += 12_000;
    workChatStarted(PLANE, "alpha");

    expect(startedAfter()).toEqual([12_000]);
  });
});
