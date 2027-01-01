// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pressBegan } from "./pressBegan";

/**
 * **One place says when the press landing now began** (#11194): from the time its own event
 * carries. What the settle guards do with it is in `heldUpPress.settle.test.tsx`.
 */

let clock = 0;
beforeEach(() => {
  // Later than any press of the test before it, as a window's clock is.
  clock += 100_000;
  vi.spyOn(performance, "now").mockImplementation(() => clock);
  window.dispatchEvent(new FocusEvent("blur"));
});
afterEach(() => vi.restoreAllMocks());

/** An event the hand made at `at`, which the page comes to now. */
function sends(type: string, at: number, { key }: { key?: string } = {}) {
  const event = type.startsWith("key")
    ? new KeyboardEvent(type, { key, bubbles: true })
    : new MouseEvent(type, { bubbles: true });
  Object.defineProperty(event, "timeStamp", { value: at });
  document.body.dispatchEvent(event);
}

describe("when the press landing now began", () => {
  it("is when the pointer went down, however late the page comes to its release and its click", () => {
    const down = clock;
    clock += 9_000;
    sends("pointerdown", down);
    sends("pointerup", down + 2_000);
    clock += 3_000;
    sends("click", down + 2_000);
    expect(pressBegan()).toBe(down);
  });

  it("is the second press's own start, where two came apart on a busy page", () => {
    const first = clock;
    clock += 9_000;
    for (const at of [first, first + 150]) {
      sends("pointerdown", at);
      sends("pointerup", at + 50);
      sends("click", at + 50);
      expect(pressBegan()).toBe(at);
    }
  });

  it("is when a key went down, and not when another went down while it was held", () => {
    const down = clock;
    clock += 1_000;
    sends("keydown", down, { key: " " });
    sends("keydown", down + 400, { key: "Enter" });
    sends("keyup", down + 900, { key: " " });
    expect(pressBegan()).toBe(down);
  });

  it("is a key's own start where the release of the same key was never heard", () => {
    sends("keydown", clock, { key: "Enter" });
    clock += 5_000;
    sends("keydown", clock, { key: "Enter" });
    expect(pressBegan()).toBe(clock);
  });

  it("is a key's own start after a pointer whose release was never heard (#11192)", () => {
    sends("pointerdown", clock);
    clock += 5_000;
    sends("keydown", clock, { key: "Enter" });
    expect(pressBegan()).toBe(clock);
  });

  it("is not moved by a key that answers nothing", () => {
    const down = clock;
    sends("keydown", down, { key: " " });
    clock += 300;
    sends("keydown", clock, { key: "a" });
    sends("keyup", clock, { key: "a" });
    sends("keyup", clock, { key: " " });
    expect(pressBegan()).toBe(down);
  });

  it("is a click's own time where no pointer and no key made it", () => {
    sends("pointerdown", clock);
    sends("pointerup", clock);
    sends("click", clock);
    const made = clock + 2_000;
    clock += 6_000;
    sends("click", made);
    expect(pressBegan()).toBe(made);
  });

  it("is the touch's start for the click React Aria makes where a long touch brought none", () => {
    const down = clock;
    sends("pointerdown", down);
    clock += 2_000;
    sends("pointerup", clock);
    clock += 900;
    sends("click", clock);
    expect(pressBegan()).toBe(down);
  });

  it("is now where no press was heard, or the last was cancelled", () => {
    expect(pressBegan()).toBe(clock);
    sends("pointerdown", clock);
    sends("pointercancel", clock);
    clock += 10;
    expect(pressBegan()).toBe(clock);
  });

  it.each([
    ["0", () => 0],
    ["less than 0", () => -5],
    ["still to come", () => clock + 50],
    ["the wall clock's", () => Date.now()],
    ["no number", () => NaN],
  ])("is before anything stood where its event's time is %s", (_, at) => {
    sends("pointerdown", at());
    expect(pressBegan()).toBe(-Infinity);
  });

  it("takes a time ahead by what rounding leaves", () => {
    sends("pointerdown", clock + 0.9);
    expect(pressBegan()).toBe(clock + 0.9);
  });
});
