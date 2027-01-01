// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/**
 * **One place says when the press landing now began** (#11194): from the time its own event
 * carries. What the settle guards do with it is in `heldUpPress.settle.test.tsx`.
 */

/** The page's clock, and how far ahead of it the events are dated: behind, where less than 0. */
let clock = 0;
let ahead = 0;
/** Each test has a page of its own, which has heard nothing yet. */
let pressBegan: () => number;
beforeEach(async () => {
  clock = 100_000;
  ahead = 0;
  vi.spyOn(performance, "now").mockImplementation(() => clock);
  vi.resetModules();
  ({ pressBegan } = await import("./pressBegan"));
});
afterEach(() => vi.restoreAllMocks());

type Said = { key?: string; metaKey?: boolean; pointerId?: number };

/** An event whose `timeStamp` is `stamp`, which the page comes to now. */
function says(type: string, stamp: number, { pointerId, ...said }: Said = {}) {
  const event = type.startsWith("key")
    ? new KeyboardEvent(type, { ...said, bubbles: true })
    : new MouseEvent(type, { bubbles: true });
  Object.defineProperty(event, "timeStamp", { value: stamp });
  if (pointerId !== undefined) Object.defineProperty(event, "pointerId", { value: pointerId });
  document.body.dispatchEvent(event);
}
/** An event the hand made at `at` on the page's clock, which the page comes to now. */
const sends = (type: string, at: number, said?: Said) => says(type, at + ahead, said);
/** A whole press of the pointer, made at `at` and let go at once. */
const presses = (at: number) => {
  for (const type of ["pointerdown", "pointerup", "click"]) sends(type, at);
};
/** The pointer moves for `ms`, on a page that is not held up. */
const moves = (ms: number) => {
  for (let gone = 0; gone <= ms; gone += 100) {
    sends("pointermove", clock);
    clock += 100;
  }
};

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

  it("is a key's own start after one pressed with Command, whose release macOS never sends", () => {
    sends("keydown", clock, { key: "Enter", metaKey: true });
    clock += 5_000;
    sends("keydown", clock, { key: " " });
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

  it("is the first finger's own start where a second came down while it was held", () => {
    const first = clock;
    sends("pointerdown", first, { pointerId: 1 });
    clock += 2_000;
    sends("pointerdown", clock, { pointerId: 2 });
    clock += 100;
    sends("pointerup", clock, { pointerId: 1 });
    sends("click", clock);
    expect(pressBegan()).toBe(first);
  });

  it("is a click's own time where no pointer and no key made it", () => {
    presses(clock);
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

  it("is its press's start for a click whose release said no time, and not for the next", () => {
    const down = clock;
    sends("pointerdown", down);
    clock += 2_000;
    says("pointerup", 0);
    sends("click", clock);
    expect(pressBegan()).toBe(down);
    clock += 50;
    sends("click", clock);
    expect(pressBegan()).toBe(clock);
  });

  it("is now where no press was heard, or the last was cancelled", () => {
    expect(pressBegan()).toBe(clock);
    sends("pointerdown", clock);
    sends("pointercancel", clock);
    clock += 10;
    expect(pressBegan()).toBe(clock);
  });

  it.each([0, -5, NaN])("is before anything stood where its event alone says %s", (stamp) => {
    moves(1_000);
    says("pointerdown", stamp);
    expect(pressBegan()).toBe(-Infinity);
  });

  it("is when the page came to it where no event says a time, from the second press on", () => {
    says("pointerdown", 0);
    expect(pressBegan()).toBe(-Infinity);
    says("pointerup", 0);
    clock += 2_000;
    says("pointerdown", 0);
    expect(pressBegan()).toBe(clock);
  });
});

/**
 * **The events' clock drifts from the page's** in WebKit on a page open for long (WebKit bug
 * 217099), so an answer is never made impossible by it: a press on one that stood counts, the
 * first time or the second at the latest, and one the page came to late stays as old as it is.
 */
describe("where the events' clock is not the page's", () => {
  const HELD_UP = 2_000;
  /** What a guard would say of a press read as made `ago` before now. */
  const ago = () => clock - pressBegan();

  const holds = () => {
    const made = clock;
    clock += HELD_UP;
    presses(made);
    expect(ago()).toBeGreaterThan(HELD_UP - 300);
  };
  const countsByTheSecond = () => {
    clock += 60_000;
    presses(clock);
    if (ago() > 300) {
      clock += 1_500;
      presses(clock);
    }
    expect(ago()).toBeLessThan(300);
    expect(ago()).toBeGreaterThanOrEqual(0);
  };

  describe.each([5, 5_000, -5, -5_000, 1e12])("but %d ms ahead", (apart) => {
    it("counts a press by the second at the latest, with nothing heard before", () => {
      ahead = apart;
      countsByTheSecond();
    });

    it("counts the first press after the pointer moved to it", () => {
      ahead = apart;
      moves(1_200);
      presses(clock);
      expect(ago()).toBeCloseTo(0, 3);
    });

    it("keeps a held-up press as old as it is", () => {
      ahead = apart;
      moves(1_200);
      holds();
    });

    it("does so after a jump, as the machine sleeps", () => {
      moves(1_200);
      holds();
      ahead = apart;
      countsByTheSecond();
      moves(1_200);
      holds();
    });

    it("does so once the clocks agree again", () => {
      ahead = apart;
      moves(1_200);
      ahead = 0;
      countsByTheSecond();
      moves(1_200);
      holds();
    });
  });

  it.each([5_000, -5_000])("follows a drift that grows to %d ms in an hour", (most) => {
    for (let minute = 1; minute <= 60; minute += 1) {
      clock += 58_000;
      ahead = (most * minute) / 60;
      moves(1_200);
      presses(clock);
      expect(ago()).toBeLessThan(100);
      if (minute % 10 === 0) holds();
    }
  });

  it("counts a screen reader's press by the second at the latest, whatever the hand's clock", () => {
    ahead = 600_000;
    moves(1_200);
    // The page dates this one itself, on its own clock.
    clock += 2_000;
    says("click", clock);
    expect(ago()).toBe(0);

    clock += 60_000;
    says("click", clock - 5_000);
    clock += 2_000;
    says("click", clock - 5_000);
    expect(ago()).toBe(0);
  });

  it("does not take one long hold for a drift, however many presses it held", () => {
    moves(1_200);
    const first = clock;
    clock += 6_000;
    for (const after of [0, 1_200, 2_400, 3_600]) {
      presses(first + after);
      expect(pressBegan()).toBe(first + after);
    }
  });

  it("never says a press began after the page came to it", () => {
    ahead = -5_000;
    moves(1_200);
    ahead = -4_000;
    presses(clock);
    expect(pressBegan()).toBe(clock);
  });
});
