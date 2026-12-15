// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import type { BuildShown, BuildSlotsShown } from "./bindings";
import {
  BuildsItem,
  buildsCounted,
  lastedSaid,
  ordinal,
  standingSaid,
  whoseSaid,
} from "./BuildSlots";

const held: BuildShown = {
  plane: "/p/demo",
  chat: 4,
  name: "steward",
  workspace: "smart-ide",
  label: "cargo test",
  standing: "held",
  place: null,
  for_secs: 95,
};

const waiting: BuildShown = {
  plane: null,
  chat: null,
  name: null,
  workspace: null,
  label: "a build",
  standing: "waiting",
  place: 2,
  for_secs: 3700,
};

describe("the Builds item (#9561)", () => {
  it("counts the slots held, and those waiting only where any wait", () => {
    expect(buildsCounted({ slots: 3, builds: [held, waiting] })).toBe("1 of 3 · 1 waiting");
    expect(buildsCounted({ slots: 3, builds: [held] })).toBe("1 of 3");
    expect(buildsCounted({ slots: 3, builds: [] })).toBeUndefined();
    expect(buildsCounted(null)).toBeUndefined();
  });

  it("says where each build stands and for how long", () => {
    expect(standingSaid(held)).toBe("Building for 1m");
    expect(standingSaid(waiting)).toBe("2nd in line, waiting for 1h 1m");
    expect(standingSaid({ ...held, standing: "narrow", for_secs: 30 })).toBe(
      "Building 2 cores wide after its wait, for 30s",
    );
    expect(lastedSaid(7200)).toBe("2h");
    expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 103].map(ordinal)).toEqual([
      "1st",
      "2nd",
      "3rd",
      "4th",
      "11th",
      "12th",
      "13th",
      "21st",
      "22nd",
      "103rd",
    ]);
  });

  it("names a chat of another project by nothing of its own", () => {
    expect(whoseSaid(held)).toBe("steward");
    expect(whoseSaid({ ...held, name: null })).toBe("Chat 4");
    expect(whoseSaid(waiting)).toBe("A chat in another project");
  });

  it("is drawn only while a build holds or waits for a slot", () => {
    const empty: BuildSlotsShown = { slots: 3, builds: [] };
    const { rerender } = render(<BuildsItem slots={empty} plane="/p/demo" />);
    expect(screen.queryByTestId("status-builds")).toBeNull();
    rerender(<BuildsItem slots={{ slots: 3, builds: [held, waiting] }} plane="/p/demo" />);
    expect(screen.getByTestId("status-builds")).toHaveAccessibleName(
      "Build slots: 1 of 3 · 1 waiting",
    );
  });
});
