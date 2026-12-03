// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { ProjectPolicyNotice } from "./ProjectPolicyNotice";
import { PREREQUISITES_CHANGED, type PolicyPress, type PolicyState } from "./bindings";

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
  not_in_force: [],
  orphaned: [],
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
  press: null,
};

const LOOSENED: PolicyState = {
  ...QUIET,
  waiting: [{ family: "guards.merge", accepted: "enforce", committed: "log" }],
};

const PRESS: PolicyPress = {
  reason: "loosening",
  rules: [
    { id: "guards-merge-ban", kind: "loosens", what: "removed" },
    { id: "guards-merge-new", kind: "tightens", what: "added" },
    { id: "guards-merge-edit", kind: "changes", what: "edited" },
  ],
  modes: [{ key: "guards.merge", before: "enforce", after: "log", kind: "loosens" }],
  limits: [{ key: "dispatch.running-per-chat", before: "3", after: "9", kind: "loosens" }],
  local: [{ key: "template", was: "strict", now: "open" }],
  other: ["policy.sets.protected-branches"],
  commit: { sha: "0123abcd".repeat(5), subject: "Drop the merge ban", author: "Ada <ada@x>" },
  lost: null,
};
const PRESSED: PolicyState = { ...QUIET, press: PRESS };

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

  it("project_policy_notice_offers_accept_and_not_now", async () => {
    const asked = core(PRESSED);
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Accept" })).toBeTruthy());
    // Not now puts the line away and asks the core nothing.
    await userEvent.click(screen.getByRole("button", { name: "Not now" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Accept" })).toBeNull());
    expect(asked("accept_project_policy")).toEqual([]);
    // "Use it" and "Keep mine" are gone, and so is "Project recommends".
    expect(screen.queryByText(/Use it|Keep mine|Project recommends/)).toBeNull();
  });

  it("draws the press: each rule as loosens, tightens or changes, each mode, limit and your own file's tightening", async () => {
    core(PRESSED);
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByText(/guards-merge-ban/)).toBeTruthy());
    expect(screen.getByText("loosens: removed")).toBeTruthy();
    expect(screen.getByText("tightens: added")).toBeTruthy();
    expect(screen.getByText("changes: edited")).toBeTruthy();
    expect(screen.getByText("loosens: enforce to log")).toBeTruthy();
    expect(screen.getByText("loosens: 3 to 9")).toBeTruthy();
    expect(screen.getByText("your own file loosens: strict to open")).toBeTruthy();
    expect(screen.getByText("0123abcd")).toBeTruthy();
    expect(screen.getByText(/Drop the merge ban/)).toBeTruthy();
  });

  it("the_author_is_shown_as_the_commit_claims_it_and_never_vouched_for", async () => {
    core(PRESSED);
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    // The author is the commit's own claim, and the window says it cannot be checked.
    await waitFor(() =>
      expect(screen.getByText(/The commit names its author as Ada <ada@x>\./)).toBeTruthy(),
    );
    expect(screen.getByText(/purlis can't check who wrote it/)).toBeTruthy();
    expect(screen.queryByText(/verified on/)).toBeNull();
  });

  it("names a part no typed row covers as a change that waits", async () => {
    core(PRESSED);
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByText("policy.sets.protected-branches")).toBeTruthy());
    expect(screen.getAllByText("changes").length).toBeGreaterThan(0);
  });

  it("says Accept starts the policy afresh, not that earlier acceptances hold, where nothing is allowed until it", async () => {
    core({ ...QUIET, press: { ...PRESS, reason: "past-the-cap" } });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByText(/A commit went past the most/)).toBeTruthy());
    expect(screen.queryByText(/they keep what you accepted before/)).toBeNull();
  });

  it("raises the press for an update of the shipped default with no commit and no author", async () => {
    core({
      ...QUIET,
      press: { ...PRESS, reason: "shipped-default", local: [], commit: null },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/This version of purlis changed its shipped default/)).toBeTruthy(),
    );
    expect(screen.queryByText(/The commit names its author/)).toBeNull();
  });

  it("says a project rule that replaced a removed shipped rule stays as a plain rule", async () => {
    core({ ...QUIET, orphaned: ["guards-merge-old"] });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByText(/no longer ships guards-merge-old/)).toBeTruthy());
    expect(screen.getByText(/runs as a plain rule of the project/)).toBeTruthy();
  });

  it("raises the press for a removal from your own file, with no commit and no author", async () => {
    core({
      ...QUIET,
      press: {
        reason: "local-removal",
        rules: [],
        modes: [],
        limits: [],
        local: [{ key: "template", was: "strict", now: "open" }],
        other: [],
        commit: null,
        lost: null,
      },
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/A tightening is gone from your own/)).toBeTruthy(),
    );
    expect(screen.getByText("your own file loosens: strict to open")).toBeTruthy();
    expect(screen.queryByText(/Author/)).toBeNull();
    expect(screen.getByRole("button", { name: "Accept" })).toBeTruthy();
  });

  it("withholds the press's Accept while a loosening waits, and says the dialog comes first", async () => {
    // The press's Accept accepts the settings too, so while the prerequisite's dialog has rows
    // to show, Accept is the dialog's alone: the press still stands, with its diff.
    const asked = core({ ...LOOSENED, press: PRESS, digest: "d1+p1" });
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(container.querySelector('[data-cause="policy-press"]')).not.toBeNull(),
    );
    expect(screen.getByText(/waits for you in its own dialog first/)).toBeTruthy();
    expect(screen.getByText(/guards-merge-ban/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
    // The families that wait are the prerequisite's Notice's to name, never said twice.
    expect(container.querySelector('[data-cause="policy-loosened"]')).toBeNull();
    expect(screen.queryByText(/guards\.merge from enforce to log/)).toBeNull();
    expect(asked("accept_project_policy")).toEqual([]);
  });

  it("withholds the press's Accept where this machine's acceptance does not hold", async () => {
    core({ ...QUIET, unsealed: true, press: PRESS, digest: "d1+p1" });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/waits for you in its own dialog first/)).toBeTruthy(),
    );
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
  });

  it("where nothing waits, the press's Accept names the digest it was shown with", async () => {
    const asked = core({ ...QUIET, press: PRESS, digest: "d1+p1" });
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Accept" })).toBeTruthy());
    expect(screen.queryByText(/waits for you in its own dialog first/)).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Accept" }));
    await waitFor(() =>
      expect(asked("accept_project_policy")).toEqual([{ plane: PLANE, shown: "d1+p1" }]),
    );
    await waitFor(() => expect(container.querySelector('[data-cause="policy-press"]')).toBeNull());
  });

  it("after Not now, a different press shows", async () => {
    let state: PolicyState = { ...PRESSED, digest: "d1+p1" };
    mockIPC((cmd) => (cmd === "project_policy_state" ? state : null), {
      shouldMockEvents: true,
    });
    render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Not now" })).toBeTruthy());
    await userEvent.click(screen.getByRole("button", { name: "Not now" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Not now" })).toBeNull());
    // The same press read again stays put away.
    await act(() => emit(PREREQUISITES_CHANGED, { plane: PLANE, list: [] }));
    await act(async () => {});
    expect(screen.queryByRole("button", { name: "Not now" })).toBeNull();
    // A commit past the cap is a new press: it shows.
    state = { ...QUIET, press: { ...PRESS, reason: "past-the-cap" }, digest: "d1+p2" };
    await act(() => emit(PREREQUISITES_CHANGED, { plane: PLANE, list: [] }));
    await waitFor(() => expect(screen.getByText(/A commit went past the most/)).toBeTruthy());
    expect(screen.getByRole("button", { name: "Not now" })).toBeTruthy();
  });

  it("a press dismissed while its Accept was withheld shows again, with its Accept, once nothing waits", async () => {
    // The dialog's Accept changes neither half of the digest, so the hide is keyed on whether
    // the press's Accept is offered too: the move from withheld to offered shows it again.
    let state: PolicyState = { ...LOOSENED, press: PRESS, digest: "d1+p1" };
    mockIPC((cmd) => (cmd === "project_policy_state" ? state : null), {
      shouldMockEvents: true,
    });
    const { container } = render(<ProjectPolicyNotice plane={PLANE} canAccept />);
    await waitFor(() =>
      expect(screen.getByText(/waits for you in its own dialog first/)).toBeTruthy(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(container.querySelector('[data-cause="policy-press"]')).toBeNull());
    // The dialog's Accept: nothing waits now, and the digest is the same.
    state = { ...QUIET, press: PRESS, digest: "d1+p1" };
    await act(() => emit(PREREQUISITES_CHANGED, { plane: PLANE, list: [] }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Accept" })).toBeTruthy());
    expect(container.querySelector('[data-cause="policy-press"]')).not.toBeNull();
  });

  it("never offers the press's Accept to a page that is not the window", async () => {
    core({ ...QUIET, press: { ...PRESS, reason: "past-the-cap" } });
    render(<ProjectPolicyNotice plane={PLANE} canAccept={false} />);
    await waitFor(() =>
      expect(screen.getByText(/Accept it from purlis's own window/)).toBeTruthy(),
    );
    expect(screen.getByText(/A commit went past the most/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Accept" })).toBeNull();
  });
});
