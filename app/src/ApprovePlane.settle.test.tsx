// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { ApprovePlane } from "./ApprovePlane";
import { MOVED_JUST_NOW } from "./InboxAsks";
import { SETTLE_MS } from "./noticeSettle";
import { ProjectShownProvider } from "./projectShown";
import type { Ask } from "./bindings";

/**
 * **The approval question settles like an ask does** (#11035, ADR 0097): its granting answer takes
 * no press until the question has stood for {@link SETTLE_MS}, and it says so in an ask's words.
 * Cancel answers at once.
 */

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const passes = (ms: number) => act(() => vi.advanceTimersByTime(ms));

const ask = (path: string, first = true): Ask => ({
  path,
  contributes: { plugins: [], env: [], starts: [], profiles: [], grants: [], fonts: [] },
  changes: [],
  first,
});

function drawn(of: Ask, shown = true) {
  const onApprove = vi.fn();
  const onCancel = vi.fn();
  const question = (one: Ask, inFront: boolean) => (
    <ProjectShownProvider value={inFront}>
      <ApprovePlane ask={one} onApprove={onApprove} onCancel={onCancel} />
    </ProjectShownProvider>
  );
  const { rerender } = render(question(of, shown));
  return {
    onApprove,
    onCancel,
    becomes: (one: Ask, inFront = true) => rerender(question(one, inFront)),
  };
}

const yes = () => screen.getByRole("button", { name: /^Open (project|it anyway)$/ });

/** Presses the granting answer as the person would: with the pointer, or with Enter on it. */
async function press(by: "pointer" | "keyboard") {
  if (by === "pointer") return userEvent.click(yes());
  act(() => yes().focus());
  await userEvent.keyboard("{Enter}");
}

describe.each(["pointer", "keyboard"] as const)("the granting answer, by the %s", (by) => {
  it.each([
    ["Open this project?", true],
    ["This project has changed since you approved it", false],
  ])("of “%s” waits until the question has stood, and says so", async (title, first) => {
    const { onApprove } = drawn(ask("/a", first));
    const question = screen.getByRole("dialog", { name: title });
    passes(SETTLE_MS - 1);
    await press(by);

    expect(onApprove).not.toHaveBeenCalled();
    expect(within(question).getByRole("status")).toHaveTextContent(MOVED_JUST_NOW);

    passes(1);
    await press(by);
    expect(onApprove).toHaveBeenCalledExactlyOnceWith(ask("/a", first));
    expect(within(question).queryByRole("status")).toBeNull();
  });
});

it("waits anew when another project's question takes its place, which says nothing yet", async () => {
  const { onApprove, becomes } = drawn(ask("/a"));
  await press("pointer");
  passes(SETTLE_MS);
  becomes(ask("/b"));
  expect(screen.queryByRole("status")).toBeNull();
  await press("pointer");
  expect(onApprove).not.toHaveBeenCalled();

  passes(SETTLE_MS);
  await press("pointer");
  expect(onApprove).toHaveBeenCalledExactlyOnceWith(ask("/b"));
});

it("waits from when it can be seen, not while its project is behind another", async () => {
  const { onApprove, becomes } = drawn(ask("/a"), false);
  passes(SETTLE_MS);
  becomes(ask("/a"));
  await press("pointer");
  expect(onApprove).not.toHaveBeenCalled();

  passes(SETTLE_MS);
  await press("pointer");
  expect(onApprove).toHaveBeenCalledOnce();
});

it("does not wait again when the same question is drawn again", async () => {
  const { onApprove, becomes } = drawn(ask("/a"));
  passes(SETTLE_MS);
  becomes(ask("/a"));
  await press("pointer");
  expect(onApprove).toHaveBeenCalledOnce();
});

it("answers at once about font files, which the person's own press asked about", async () => {
  const onApprove = vi.fn();
  render(
    <ApprovePlane
      ask={ask("/a", false)}
      fonts={[]}
      yes="Allow these fonts"
      onApprove={onApprove}
      onCancel={vi.fn()}
    />,
  );
  await userEvent.click(screen.getByRole("button", { name: "Allow these fonts" }));
  expect(onApprove).toHaveBeenCalledOnce();
});

it("starts on Cancel, which answers at once", async () => {
  const { onApprove, onCancel } = drawn(ask("/a"));
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(onCancel).toHaveBeenCalledOnce();
  expect(onApprove).not.toHaveBeenCalled();
});
