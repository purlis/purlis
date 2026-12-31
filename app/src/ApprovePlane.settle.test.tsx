// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { ApprovePlane } from "./ApprovePlane";
import { SETTLE_MS } from "./noticeSettle";
import { ProjectShownProvider } from "./projectShown";
import type { Ask } from "./bindings";

/**
 * **The approval question settles like an ask does** (#11035, ADR 0097): its granting answer takes
 * no press until the question has stood for {@link SETTLE_MS}, and it says so beside the answers.
 * Cancel answers at once.
 */

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date", "performance"] });
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

/** What an early press says: the whole of it fits beside the answers. */
const TOO_SOON = "Too soon. Read it, then press again.";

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
    expect(within(question).getByRole("status")).toHaveTextContent(TOO_SOON);

    passes(1);
    await press(by);
    expect(onApprove).toHaveBeenCalledExactlyOnceWith(ask("/a", first));
    expect(within(question).getByRole("status")).toBeEmptyDOMElement();
  });
});

it.each([
  ["pointer", "[MouseLeft>]", "[/MouseLeft]"],
  ["keyboard", "{Enter>}", "{/Enter}"],
] as const)("counts no press by the %s that began before it had stood", async (by, down, up) => {
  const { onApprove } = drawn(ask("/a"));
  const user = userEvent.setup();
  passes(SETTLE_MS - 1);
  if (by === "pointer") await user.pointer({ keys: down, target: yes() });
  else {
    act(() => yes().focus());
    await user.keyboard(down);
  }
  passes(1_000);
  if (by === "pointer") await user.pointer({ keys: up, target: yes() });
  else await user.keyboard(up);
  expect(onApprove).not.toHaveBeenCalled();
  expect(screen.getByRole("status")).toHaveTextContent(TOO_SOON);

  // The next press, begun once it had stood, counts.
  await press(by);
  expect(onApprove).toHaveBeenCalledOnce();
});

it("says it again at a second early press, so a screen reader hears it again", async () => {
  const { onApprove } = drawn(ask("/a"));
  const question = screen.getByRole("dialog");
  await press("pointer");
  const first = within(question).getByText(TOO_SOON);
  await press("pointer");
  expect(within(question).getByText(TOO_SOON)).not.toBe(first);
  expect(onApprove).not.toHaveBeenCalled();
});

it("waits anew when another project's question takes its place, which says nothing yet", async () => {
  const { onApprove, becomes } = drawn(ask("/a"));
  await press("pointer");
  passes(SETTLE_MS);
  becomes(ask("/b"));
  expect(screen.getByRole("status")).toBeEmptyDOMElement();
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

it("lets the keyboard scroll what it lists, where that is taller than its room", async () => {
  const tall = (of: "scrollHeight" | "clientHeight", px: number) =>
    vi.spyOn(HTMLElement.prototype, of, "get").mockImplementation(function (this: HTMLElement) {
      return this.dataset.part === "body" ? px : 0;
    });
  const heights = [tall("scrollHeight", 800), tall("clientHeight", 200)];
  drawn(ask("/a"));
  await userEvent.tab({ shift: true });
  expect(screen.getByRole("group", { name: "Open this project?" })).toHaveFocus();
  for (const height of heights) height.mockRestore();
});

it("starts on Cancel, which answers at once", async () => {
  const { onApprove, onCancel } = drawn(ask("/a"));
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  await userEvent.keyboard("{Enter}");
  expect(onCancel).toHaveBeenCalledOnce();
  expect(onApprove).not.toHaveBeenCalled();
});
