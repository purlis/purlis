// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { ProjectPolicyNotice } from "./ProjectPolicyNotice";
import { PREREQUISITES_CHANGED, type PolicyState } from "./bindings";

/**
 * **What the project's `[policy]` says that purlis could not read** (Q308a), each value enforced
 * meanwhile, and the never-dispatch list's own presses (#7714, #7852). A loosening that waits and
 * an acceptance that does not hold are the policy prerequisite's Notice's since #7720
 * (`PrerequisiteDialog.test.tsx`, "the prerequisite's Notice").
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const PLANE = "/home/dev/plane";

const QUIET: PolicyState = {
  waiting: [],
  refused: [],
  merge_lineage_refused: null,
  merge_lineage: "off",
  merges_accepted: false,
  lineage_allowed: true,
  lineage_locked: false,
  merges_queued: 0,
  not_in_force: [],
  unsealed: false,
  key_foreign: false,
  new_key: false,
  nevers_new_key: false,
  nevers_to_keep: null,
  nevers_unshowable: false,
  nevers_unvouched: false,
  nevers_to_seal: null,
  digest: "d1",
  template: "watch",
  template_default: true,
  overrides: [],
  locked: [],
};

const LOOSENED: PolicyState = {
  ...QUIET,
  waiting: [{ family: "guards.merge", accepted: "enforce", committed: "log" }],
};

function core(state: PolicyState, after: PolicyState = QUIET) {
  const asked: { cmd: string; args: unknown }[] = [];
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args });
      if (cmd === "project_policy_state") return state;
      if (cmd === "accept_project_policy") return after;
      if (cmd === "keep_project_nevers") return after;
      if (cmd === "seal_unvouched_project_nevers") return after;
      return null;
    },
    { shouldMockEvents: true },
  );
  return (cmd: string) => asked.filter((one) => one.cmd === cmd).map((one) => one.args);
}

describe("the project's policy (Q308a)", () => {
  it("draws nothing, and never breaks the window, for an answer of another shape", async () => {
    const asked: string[] = [];
    mockIPC((cmd) => {
      asked.push(cmd);
      return null;
    });
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(asked).toContain("project_policy_state"));
    expect(container.querySelector("[data-cause]")).toBeNull();
  });

  it("says nothing where nothing waits and every value reads", async () => {
    const asked = core(QUIET);
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(asked("project_policy_state")).toHaveLength(1));
    expect(container.querySelector("[data-cause]")).toBeNull();
  });

  it("after a new seal key, shows the never-dispatch pairs and keeps exactly those", async () => {
    // #7714, H1 of #7734's round 3: its own press, never Accept's, naming the pairs shown.
    const asked = core({
      ...QUIET,
      nevers_new_key: true,
      nevers_to_keep: { pairs: [{ asking: "steward", target: "devops" }], digest: "n1" },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/Keep these nevers seals exactly the pair below\./)).toBeTruthy(),
    );
    const pairs = screen.getByRole("list", { name: "The pairs Keep these nevers seals" });
    expect(
      within(pairs)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual(["steward never dispatches to devops"]);
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Keep these nevers" }));
    await waitFor(() =>
      expect(asked("keep_project_nevers")).toEqual([{ plane: PLANE, shown: "n1" }]),
    );
    expect(asked("accept_project_policy")).toEqual([]);
    await waitFor(() => expect(screen.queryByRole("list")).toBeNull());
  });

  it("draws each pair as an item of its own, so no name reads as several pairs", async () => {
    // #7734's round 4, M1: a name with ", " or " to " inside it stays one item.
    core({
      ...QUIET,
      nevers_new_key: true,
      nevers_to_keep: {
        pairs: [
          { asking: "steward", target: "devops" },
          { asking: "ops", target: "steward" },
        ],
        digest: "n2",
      },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    const pairs = await screen.findByRole("list", { name: "The pairs Keep these nevers seals" });
    expect(within(pairs).getAllByRole("listitem")).toHaveLength(2);
    expect(pairs.querySelectorAll("code")).toHaveLength(4);
  });

  it("where the list holds a name purlis cannot show, says so and offers no press", async () => {
    // #7734's round 4, M1: the core shows no pairs of a list with a name no persona can have.
    core({ ...QUIET, nevers_new_key: true, nevers_to_keep: null, nevers_unshowable: true });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/It holds a name no persona can have/)).toBeTruthy(),
    );
    expect(screen.queryByRole("button", { name: "Keep these nevers" })).toBeNull();
    expect(screen.queryByRole("list")).toBeNull();
  });

  it("where purlis cannot vouch for the list, says so, and Seal these nevers seals exactly the pairs shown", async () => {
    // #7852, the person's ruling: its words say purlis cannot vouch the list is whole and that
    // something other than purlis may have changed it, and that the press clears the grants.
    const asked = core({
      ...QUIET,
      nevers_unvouched: true,
      nevers_to_seal: { pairs: [{ asking: "steward", target: "devops" }], digest: "u1" },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/cannot vouch that your never-dispatch list is whole/)).toBeTruthy(),
    );
    expect(screen.getByText(/something other than purlis may have changed it/)).toBeTruthy();
    expect(screen.getByText(/clears this project's dispatch grants on this machine/)).toBeTruthy();
    const pairs = screen.getByRole("list", { name: "The pairs Seal these nevers seals" });
    expect(
      within(pairs)
        .getAllByRole("listitem")
        .map((one) => one.textContent),
    ).toEqual(["steward never dispatches to devops"]);
    expect(screen.queryByRole("button", { name: "Keep these nevers" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Seal these nevers" }));
    await waitFor(() =>
      expect(asked("seal_unvouched_project_nevers")).toEqual([{ plane: PLANE, shown: "u1" }]),
    );
    expect(asked("keep_project_nevers")).toEqual([]);
    await waitFor(() => expect(screen.queryByRole("list")).toBeNull());
  });

  it("never offers Seal these nevers to a page that is not the window", async () => {
    // #7852: the press clears grants and seals a list purlis cannot vouch for, so it is the
    // window's alone, as Keep these nevers is.
    const asked = core({
      ...QUIET,
      nevers_unvouched: true,
      nevers_to_seal: { pairs: [{ asking: "steward", target: "devops" }], digest: "u1" },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept={false} />);
    await waitFor(() =>
      expect(screen.getByText(/Seal them from purlis's own window/)).toBeTruthy(),
    );
    expect(screen.queryByRole("button", { name: "Seal these nevers" })).toBeNull();
    expect(asked("seal_unvouched_project_nevers")).toEqual([]);
  });

  it("never offers Keep these nevers to a page that is not the window", async () => {
    core({
      ...QUIET,
      nevers_new_key: true,
      nevers_to_keep: { pairs: [], digest: "n0" },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept={false} />);
    await waitFor(() =>
      expect(screen.getByText(/Keep them from purlis's own window/)).toBeTruthy(),
    );
    expect(screen.queryByRole("button", { name: "Keep these nevers" })).toBeNull();
  });

  it("says each value it could not read, enforced meanwhile", async () => {
    core({
      ...QUIET,
      refused: ["policy.network is not off, log or enforce, so it is enforced"],
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/policy\.network is not off, log or enforce/)).toBeTruthy(),
    );
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
  });

  for (const [what, state] of [
    ["Waiting", LOOSENED],
    ["Broken", { ...QUIET, unsealed: true, digest: "d2" }],
  ] as const)
    it(`draws no policy-loosened Notice and no Accept under ${what}: the prerequisite's Notice says it`, async () => {
      const asked = core(state);
      const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
      await waitFor(() => expect(asked("project_policy_state")).toHaveLength(1));
      await act(async () => {});
      expect(container.querySelector('[data-cause="policy-loosened"]')).toBeNull();
      expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
    });

  it("still says a value it could not read beside a loosening that waits", async () => {
    core({
      ...LOOSENED,
      refused: ["policy.network is not off, log or enforce, so it is enforced"],
    });
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(container.querySelector('[data-cause="policy-unreadable"]')).not.toBeNull(),
    );
    expect(container.querySelector('[data-cause="policy-loosened"]')).toBeNull();
  });

  it("reads again when the core tells this project's new list, never because the window was focused", async () => {
    const asked = core(QUIET);
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(asked("project_policy_state")).toHaveLength(1));
    fireEvent.focus(window);
    await act(async () => {});
    expect(asked("project_policy_state")).toHaveLength(1);
    await act(() => emit(PREREQUISITES_CHANGED, { plane: "/home/dev/other", list: [] }));
    await act(() => emit(PREREQUISITES_CHANGED, { plane: PLANE, list: [] }));
    await waitFor(() => expect(asked("project_policy_state")).toHaveLength(2));
  });
});
