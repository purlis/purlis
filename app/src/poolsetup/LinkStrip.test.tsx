// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { PoolSetupStanding } from "../bindings";
import { LinkStrip } from "./LinkStrip";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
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
  last_found: "no-answer",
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

describe("LinkStrip (#7865 part 1)", () => {
  it("says a pool that keeps failing, its try, when the next is, and offers Try now", async () => {
    const onTryNow = vi.fn();
    render(<LinkStrip pool="lab" standing={RETRYING} onTryNow={onTryNow} />);

    expect(screen.getByText("Unreachable")).toBeInTheDocument();
    expect(screen.getByText("Try 4")).toBeInTheDocument();
    expect(screen.getByText("Next try in 8 s")).toBeInTheDocument();
    expect(screen.getByText("Last check: The machine didn't answer")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Try now" }));
    expect(onTryNow).toHaveBeenCalled();
  });

  it("counts down to the next try from the first second, and says it is due at none left", () => {
    vi.useFakeTimers();
    render(<LinkStrip pool="lab" standing={RETRYING} onTryNow={() => {}} />);

    act(() => vi.advanceTimersByTime(3000));
    expect(screen.getByText("Next try in 5 s")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(6000));
    expect(screen.getByText("Trying again now")).toBeInTheDocument();
  });

  it("says a linked pool's round trip and offers no Try now", () => {
    render(<LinkStrip pool="lab" standing={LINKED} onTryNow={() => {}} />);

    expect(screen.getByText("Linked")).toBeInTheDocument();
    expect(screen.getByText("Round trip 38 ms")).toBeInTheDocument();
    expect(screen.getByText("Last check: passed")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try now" })).toBeNull();
    expect(screen.queryByText(/^Try \d/)).toBeNull();
  });

  it("folds the last link's steps, each in words with its time", async () => {
    render(<LinkStrip pool="lab" standing={RETRYING} onTryNow={() => {}} />);
    const fold = screen.getByRole("button", { name: "Last link" });
    expect(fold).toHaveAttribute("aria-expanded", "false");

    await userEvent.click(fold);

    expect(screen.getByText("Checking the link to lab: 40 ms")).toBeInTheDocument();
    expect(screen.getByText("Reaching lab: failed after 3 ms")).toBeInTheDocument();
  });

  it("never shows a step's or a cause's name from the log", () => {
    render(
      <LinkStrip
        pool="lab"
        standing={{ ...RETRYING, last_found: "a-cause-from-a-newer-purlis" }}
        onTryNow={() => {}}
      />,
    );

    expect(document.body.textContent).not.toMatch(/link_|_dial|a-cause-from/);
  });
});
