// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { conflictOver, endResolveStep } from "./resolvePress";
import { SavingView } from "./SavingView";
import type { PlaneSaving, SaveSettled } from "./bindings";
import { tellSaved } from "./saving";

afterEach(() => {
  cleanup();
  clearMocks();
  // The press outlives the tab, so it would outlive the test too.
  endResolveStep(PLANE, {});
  conflictOver(PLANE);
});

const PLANE = "/home/dev/plane";

/** A project whose last save's bring-in conflicted, with no resolve open yet. */
const OFFERED: PlaneSaving = {
  stage: "blocked",
  changed: [],
  ahead: 1,
  pr: null,
  request: "pull request",
  blocked: "the remote's commits conflict with this project's own",
  branch: "main",
  pushes: true,
  behind: 1,
  pushFailed: null,
  live: [],
  conflicts: ["notes.md"],
  conflictKeys: {},
  notice: null,
  mode: "pr-merge",
  modeFrom: "charter.toml",
  journal: [],
  toResolve: "Press Resolve.",
};

/** The same project once its resolve folder is there. */
const READY: PlaneSaving = {
  ...OFFERED,
  toResolve: null,
  stoppedBy: "resolve",
  resolving: {
    folder: "/home/dev/plane/resolve",
    keys: [],
    behind: 0,
    since: 1_800_000_000,
    remade: null,
    waitsOn: [],
    settled: false,
    edited: false,
    chatOpen: false,
  },
};

/** The core, with Resolve still on its way: it fetches, then checks a folder out, and the
 *  standing goes on offering Resolve until the folder's record is written. */
function resolveOnItsWay() {
  const steps: string[] = [];
  let answer: (got: SaveSettled) => void = () => undefined;
  mockIPC((cmd, args) => {
    if (cmd === "plane_saving") return OFFERED;
    if (cmd === "settle_save_conflict") {
      steps.push((args as { step: string }).step);
      return new Promise<SaveSettled>((resolve) => {
        answer = resolve;
      });
    }
    return null;
  });
  return {
    steps,
    refuse: (said: string) => answer({ outcome: "refused", said, files: [], lines: [] }),
  };
}

/** Presses Resolve, and waits for the core to have been asked. */
async function pressResolve(steps: string[]) {
  await userEvent.click(await screen.findByRole("button", { name: "Resolve" }));
  await waitFor(() => expect(steps).toEqual(["start"]));
}

describe("Resolve, from the press until the core answers (#10581)", () => {
  it("says it is making the resolve folder, in the Notice's own words", async () => {
    const { steps } = resolveOnItsWay();
    render(<SavingView plane={PLANE} />);
    const before = (await screen.findByRole("button", { name: "Resolve" })).closest(
      "[data-cause]",
    )?.textContent;

    await pressResolve(steps);

    const notice = document.querySelector('[data-cause^="saving-resolv"]');
    expect(notice, "the conflict's Notice still stands").not.toBeNull();
    expect(notice?.textContent, "the Notice reads as it did before the press").not.toBe(before);
  });

  it("shows the work under way, how many commits come in, and that saves wait", async () => {
    const { steps } = resolveOnItsWay();
    render(<SavingView plane={PLANE} />);

    await pressResolve(steps);

    const notice = await screen.findByText(
      "Making the resolve folder and bringing 1 commit from main into it… You can go on working meanwhile; saves wait.",
    );
    expect(notice.querySelector(".spinning"), "the working mark").not.toBeNull();
    expect(screen.getByRole("button", { name: "Resolve" })).toHaveAttribute("aria-busy", "true");
  });

  it("goes on saying so while the standing already calls the resolve open", async () => {
    let recorded = false;
    mockIPC((cmd) => {
      if (cmd === "plane_saving") return recorded ? READY : OFFERED;
      if (cmd === "settle_save_conflict") return new Promise(() => undefined);
      return null;
    });
    render(<SavingView plane={PLANE} />);
    await userEvent.click(await screen.findByRole("button", { name: "Resolve" }));
    await screen.findByText(/^Making the resolve folder/);

    recorded = true;
    let read = 0;
    mockIPC((cmd) => {
      if (cmd !== "plane_saving") return null;
      read += 1;
      return READY;
    });
    tellSaved();
    await waitFor(() => expect(read).toBeGreaterThan(0));

    expect(screen.queryByRole("button", { name: "Continue" })).toBeNull();
    expect(screen.getByText(/^Making the resolve folder/)).toBeTruthy();
  });

  it("shows the files and the next step once the folder is there", async () => {
    let made = false;
    mockIPC((cmd) => {
      if (cmd === "plane_saving") return made ? READY : OFFERED;
      if (cmd === "settle_save_conflict") {
        made = true;
        return { outcome: "stopped", said: "", files: ["notes.md"], lines: [] };
      }
      return null;
    });
    render(<SavingView plane={PLANE} />);

    await userEvent.click(await screen.findByRole("button", { name: "Resolve" }));

    expect(await screen.findByRole("button", { name: "Continue" })).toBeTruthy();
    expect(screen.getByRole("list", { name: "Where it conflicts" }).textContent).toBe("notes.md");
  });

  it("is still under way in a Saving tab closed and opened again", async () => {
    const { steps } = resolveOnItsWay();
    const first = render(<SavingView plane={PLANE} />);
    await pressResolve(steps);

    first.unmount();
    render(<SavingView plane={PLANE} />);

    await screen.findByText(/resolve folder/);
    expect(
      document.querySelector('[data-cause^="saving-resolv"] [aria-busy="true"]'),
      "Resolve is offered afresh, as if it had not been pressed",
    ).not.toBeNull();
  });

  it("shows which step is under way, and the others off, in a tab closed and opened again", async () => {
    const steps: string[] = [];
    mockIPC((cmd, args) => {
      if (cmd === "plane_saving") return READY;
      if (cmd === "settle_save_conflict") {
        steps.push((args as { step: string }).step);
        return new Promise(() => undefined);
      }
      return null;
    });
    const first = render(<SavingView plane={PLANE} />);
    await userEvent.click(await screen.findByRole("button", { name: "Continue" }));
    await waitFor(() => expect(steps).toEqual(["continue"]));

    first.unmount();
    render(<SavingView plane={PLANE} />);

    expect(await screen.findByRole("button", { name: /^Continue/ })).toHaveAttribute(
      "aria-busy",
      "true",
    );
    const abort = screen.getByRole("button", { name: "Abort" });
    expect(abort).toHaveAttribute("aria-disabled", "true");
    expect(abort).not.toHaveAttribute("aria-busy");
  });

  it("says a refusal that arrives after the Saving tab was closed and opened again", async () => {
    const { steps, refuse } = resolveOnItsWay();
    const first = render(<SavingView plane={PLANE} />);
    await pressResolve(steps);
    first.unmount();
    render(<SavingView plane={PLANE} />);
    await screen.findByText(/resolve folder/);

    refuse("Nothing was started: the resolve folder could not be made.");

    expect(await screen.findByText(/the resolve folder could not be made/)).toBeTruthy();
  });

  it("forgets what was said once the save is not blocked any more", async () => {
    const { steps, refuse } = resolveOnItsWay();
    const first = render(<SavingView plane={PLANE} />);
    await pressResolve(steps);
    refuse("Nothing was started: the resolve folder could not be made.");
    await screen.findByText(/could not be made/);
    first.unmount();

    // Settled another way, then a new conflict: the old refusal is not about it.
    mockIPC((cmd) =>
      cmd === "plane_saving"
        ? { ...OFFERED, stage: "saved", blocked: null, toResolve: null }
        : null,
    );
    const settled = render(<SavingView plane={PLANE} />);
    await screen.findByText(/^Saved/);
    settled.unmount();
    resolveOnItsWay();
    render(<SavingView plane={PLANE} />);

    await screen.findByRole("button", { name: "Resolve" });
    expect(screen.queryByText(/could not be made/)).toBeNull();
  });
});
