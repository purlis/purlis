// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { SavingView } from "./SavingView";
import type { PlaneSaving, SaveSettled } from "./bindings";

afterEach(() => {
  cleanup();
  clearMocks();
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

  it("shows the files and the next step once the folder is there", async () => {
    let made = false;
    mockIPC((cmd) => {
      if (cmd === "plane_saving")
        return made
          ? {
              ...OFFERED,
              toResolve: null,
              stoppedBy: "resolve",
              resolving: { folder: "/home/dev/plane/resolve", keys: [] },
            }
          : OFFERED;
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
});
