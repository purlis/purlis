// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupStanding } from "../bindings";
import { PoolStatusBar } from "./PoolStatusBar";
import { poolStateOf, POOL_STATES } from "./poolState";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const bar = (
  state: (typeof POOL_STATES)[number],
  more: Partial<Parameters<typeof PoolStatusBar>[0]> = {},
) => {
  const on = {
    onTryNow: vi.fn(),
    onCheckPool: vi.fn(),
    onCheckKey: vi.fn(),
    onRemake: vi.fn(),
    onForget: vi.fn(),
  };
  render(
    <PoolStatusBar
      pool="build-box"
      where={{ kind: "machine", host: "build-box.local" }}
      status={{ state }}
      {...on}
      {...more}
    />,
  );
  return on;
};

describe("PoolStatusBar (#7191)", () => {
  it("says an unreachable pool is being retried, and offers Try now", async () => {
    const on = bar("unreachable");
    expect(screen.getByText(/Unreachable: pool build-box/)).toBeInTheDocument();
    expect(screen.getByText(/can't reach build-box\.local and keeps trying/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Try now" }));
    expect(on.onTryNow).toHaveBeenCalled();
  });

  it("says a refusal's reason, and that purlis stopped trying", async () => {
    const on = bar("refused", { status: { state: "refused", reason: "the disk is full" } });
    expect(screen.getByText("Not added: pool build-box")).toBeInTheDocument();
    expect(
      screen.getByText(
        "build-box.local answered, and the pool was not added: the disk is full. purlis stopped trying.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/refused/i)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Check pool" }));
    expect(on.onCheckPool).toHaveBeenCalled();
  });

  it("names a cluster's context, not a machine that answered, for a cluster pool", () => {
    bar("refused", {
      where: { kind: "cluster", context: "gke-team" },
      status: { state: "refused", reason: "the operator is not installed" },
    });
    expect(
      screen.getByText(
        "The cluster (context gke-team) did not take the pool: the operator is not installed. purlis stopped trying.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/answered/)).not.toBeInTheDocument();
  });

  it("says an unreachable cluster by its context", () => {
    bar("unreachable", { where: { kind: "cluster", context: "gke-team" } });
    expect(
      screen.getByText("purlis can't reach the cluster (context gke-team) and keeps trying."),
    ).toBeInTheDocument();
  });

  it("stops at a changed host key and offers only to check the new one", async () => {
    const on = bar("host-key-changed");
    expect(screen.getByText(/shows a different host key/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Check the new key" }));
    expect(on.onCheckKey).toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Try now" })).not.toBeInTheDocument();
  });

  it("says the volume with the sign-ins is still there where the runner is gone", async () => {
    const on = bar("runner-gone");
    expect(screen.getByText(/home volume, with your sign-ins, is still there/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Make the runner again" }));
    expect(on.onRemake).toHaveBeenCalled();
  });

  it("offers Forget pool… in every state", async () => {
    for (const state of ["unreachable", "refused", "host-key-changed", "runner-gone"] as const) {
      const on = bar(state);
      await userEvent.click(screen.getByRole("button", { name: "Forget pool…" }));
      expect(on.onForget).toHaveBeenCalled();
      cleanup();
    }
  });

  it("draws nothing for a forgotten pool, which has no state to hold", () => {
    bar("pool-forgotten");
    expect(screen.queryByRole("region")).not.toBeInTheDocument();
  });
});

const RETRYING: PoolSetupStanding = {
  state: "unreachable",
  cause: "unreachable",
  attempt: 4,
  next_try_in_ms: 8000,
  last_link: [
    { step: "link_check", outcome: "done", ms: 40 },
    { step: "link_dial", outcome: "refused", ms: 3 },
  ],
  rtt_ms: null,
  last_found: "passed",
};

const LINKED: PoolSetupStanding = {
  state: "linked",
  cause: null,
  attempt: 0,
  next_try_in_ms: null,
  last_link: [{ step: "link_dial", outcome: "done", ms: 182 }],
  rtt_ms: 38,
  last_found: "passed",
};

/** The bar of a pool the window keeps a link to, with Pool setup's own state where given. */
const linked = (standing: PoolSetupStanding, status?: { state: (typeof POOL_STATES)[number] }) => {
  const onTryNow = vi.fn();
  render(
    <PoolStatusBar
      pool="lab"
      where={{ kind: "machine", host: "lab.local" }}
      status={status}
      standing={standing}
      onTryNow={onTryNow}
      onCheckPool={vi.fn()}
      onCheckKey={vi.fn()}
      onRemake={vi.fn()}
      onForget={vi.fn()}
    />,
  );
  return onTryNow;
};

describe("PoolStatusBar, where a kept link says where it stands (#7865)", () => {
  it("is one bar: one state, one Try now, its try and the next, and the last try's cause", async () => {
    const onTryNow = linked(RETRYING, { state: "unreachable" });

    expect(screen.getAllByRole("region")).toHaveLength(1);
    expect(screen.getByText("Unreachable: pool lab")).toBeInTheDocument();
    expect(screen.getAllByText(/^Unreachable/)).toHaveLength(1);
    expect(screen.getByText("Try 4")).toBeInTheDocument();
    expect(screen.getByText("Next try in 8 s")).toBeInTheDocument();
    // A check that passed beside a try that failed, each said as what it is.
    expect(screen.getByText("Last try: couldn't reach it")).toBeInTheDocument();
    expect(screen.getByText("Last check passed")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Try now" })).toHaveLength(1);
    await userEvent.click(screen.getByRole("button", { name: "Try now" }));
    expect(onTryNow).toHaveBeenCalled();
  });

  it("reads its state from the kept link, over Pool setup's", () => {
    linked(LINKED, { state: "unreachable" });

    expect(screen.getByText("Linked: pool lab")).toBeInTheDocument();
    expect(screen.getByText("Round trip 38 ms")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try now" })).toBeNull();
  });

  it("reads Pool setup's state where the window keeps no link, and says no link's numbers", () => {
    linked(
      { ...RETRYING, state: "not-linked", attempt: 0, next_try_in_ms: null, last_link: [] },
      {
        state: "runner-gone",
      },
    );

    expect(screen.getByText("Runner gone: pool lab")).toBeInTheDocument();
    expect(screen.queryByText(/^Try \d/)).toBeNull();
  });

  it("says a made pool's refused link was refused, in the link's own cause, never not added", () => {
    linked({ ...RETRYING, state: "refused", cause: "handshake", next_try_in_ms: null });

    expect(screen.getByText("Turned away: pool lab")).toBeInTheDocument();
    expect(
      screen.getByText(
        "lab.local answered and turned the link away: the link's greeting failed. purlis stopped trying.",
      ),
    ).toBeInTheDocument();
    expect(document.body.textContent).not.toMatch(/not added|no reason was given/i);
  });

  it("counts down to the next try from the first second, and says it is due at none left", () => {
    vi.useFakeTimers();
    linked(RETRYING);

    act(() => vi.advanceTimersByTime(3000));
    expect(screen.getByText("Next try in 5 s")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(6000));
    expect(screen.getByText("Trying again now")).toBeInTheDocument();
  });

  it("folds the last link's steps, each in words with its time", async () => {
    linked(RETRYING);
    const fold = screen.getByRole("button", { name: "Last link" });
    expect(fold).toHaveAttribute("aria-expanded", "false");

    await userEvent.click(fold);

    expect(screen.getByText("Checking the link to lab: 40 ms")).toBeInTheDocument();
    expect(screen.getByText("Reaching lab: failed after 3 ms")).toBeInTheDocument();
  });

  it("shows a step's or a cause's name it has no words for as it is, never a guess", async () => {
    linked({
      ...RETRYING,
      cause: "a_cause_from_a_newer_purlis",
      last_found: "a-check-from-a-newer-purlis",
      last_link: [{ step: "a_step_from_a_newer_purlis", outcome: "done", ms: 1 }],
    });
    await userEvent.click(screen.getByRole("button", { name: "Last link" }));

    expect(screen.getByText("Last try: a_cause_from_a_newer_purlis")).toBeInTheDocument();
    expect(screen.getByText("Last check: a-check-from-a-newer-purlis")).toBeInTheDocument();
    expect(screen.getByText("a_step_from_a_newer_purlis: 1 ms")).toBeInTheDocument();
  });
});

describe("poolStateOf, the one place the core's state is read (#7180)", () => {
  it("reads nothing where the core says nothing of the pool's state", () => {
    expect(poolStateOf({})).toBeUndefined();
  });
  it("reads a state and its reason as the core names them", () => {
    expect(poolStateOf({ pool_state: { state: "refused", reason: "image missing" } })).toEqual({
      state: "refused",
      reason: "image missing",
    });
  });
  it("ignores a state it doesn't know", () => {
    expect(poolStateOf({ pool_state: { state: "sleeping" } })).toBeUndefined();
  });
});
