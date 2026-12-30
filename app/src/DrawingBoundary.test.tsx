// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect } from "react";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { commands, type WindowErrorSeen } from "./bindings";
import { DrawingBoundary, DrawingBroke, WindowBoundary } from "./DrawingBoundary";

/**
 * **What stands where a part of the window broke** (#10944). The panes and the split are held
 * against the whole window in `PaneDrawingError.window.test.tsx`; here, the last boundary, and
 * what a boundary does as what it draws changes.
 */

let handed: WindowErrorSeen[];

beforeEach(() => {
  handed = [];
  vi.spyOn(commands, "reportWindowError").mockImplementation((error) => {
    handed.push(error);
    return Promise.resolve({ status: "ok", data: null });
  });
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

let breaks: string | undefined;

/** A part of the window outside every pane, such as the strip. */
function Strip() {
  useEffect(() => {
    if (breaks !== undefined) throw new RangeError(breaks);
  });
  return <p>the strip</p>;
}

describe("an error outside every pane and split (#10944)", () => {
  it("leaves the window saying so, and Show it again draws the window afresh", async () => {
    breaks = "the strip broke";
    render(
      <WindowBoundary>
        <Strip />
      </WindowBoundary>,
    );

    expect(screen.getByRole("status")).toHaveTextContent("This window hit an error");
    expect(handed).toHaveLength(1);
    expect(handed[0]).toMatchObject({ name: "RangeError", message: "the strip broke" });

    breaks = undefined;
    await userEvent.click(screen.getByRole("button", { name: "Show it again" }));

    await waitFor(() => expect(screen.getByText("the strip")).toBeInTheDocument());
    expect(screen.queryByText("This window hit an error")).toBeNull();
  });
});

describe("a boundary that is given something else to draw", () => {
  const drawn = (of: string) => (
    <DrawingBoundary of={of} instead={(again) => <DrawingBroke what="pane" onAgain={again} />}>
      {of === "chat 2" ? <Broken /> : <p>{of}</p>}
    </DrawingBoundary>
  );
  function Broken(): never {
    throw new Error("chat 2 cannot be drawn");
  }

  it("draws that, with no press", () => {
    const { rerender } = render(drawn("chat 2"));
    expect(screen.getByText("This pane hit an error")).toBeInTheDocument();

    rerender(drawn("chat 3"));

    expect(screen.getByText("chat 3")).toBeInTheDocument();
    expect(screen.queryByText("This pane hit an error")).toBeNull();
  });

  it("catches the error of what it is given next", () => {
    const { rerender } = render(drawn("chat 1"));

    rerender(drawn("chat 2"));

    expect(screen.getByText("This pane hit an error")).toBeInTheDocument();
  });
});

describe("the keyboard", () => {
  let breaking = false;
  const Field = ({ of }: { of: string }) => {
    if (breaking) throw new Error("the field broke");
    return <button>{of}</button>;
  };
  const drawn = (of: string) => (
    <>
      <button>Beside</button>
      <section>
        <DrawingBoundary
          of="view"
          instead={(again, at) => <DrawingBroke what="view" onAgain={again} at={at} />}
        >
          <Field of={of} />
        </DrawingBoundary>
      </section>
    </>
  );

  it("goes to Show it again when it was in what broke, and back into it from there", async () => {
    breaking = false;
    const { rerender } = render(drawn("one"));
    screen.getByRole("button", { name: "one" }).focus();
    breaking = true;
    rerender(drawn("two"));
    expect(screen.getByRole("button", { name: "Show it again" })).toHaveFocus();

    breaking = false;
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("button", { name: "two" })).toHaveFocus());
  });

  it("stays where it is when it was somewhere else", () => {
    breaking = false;
    const { rerender } = render(drawn("one"));
    screen.getByRole("button", { name: "Beside" }).focus();
    breaking = true;
    rerender(drawn("two"));

    expect(screen.getByRole("button", { name: "Beside" })).toHaveFocus();
  });
});

describe("a boundary around several parts (`redraws`)", () => {
  function Leaving() {
    useEffect(
      () => () => {
        throw new Error("it broke as it went");
      },
      [],
    );
    return <p>the one that goes</p>;
  }
  const drawn = (both: boolean, broken = false) => (
    <DrawingBoundary
      of={both ? "both" : "one"}
      redraws
      instead={(again) => <DrawingBroke what="split" onAgain={again} />}
    >
      <p>the one that stays</p>
      {both && <Leaving />}
      {broken && <Always />}
    </DrawingBoundary>
  );
  const drew = vi.fn();
  function Always(): never {
    drew();
    throw new Error("it always breaks");
  }

  it("keeps the part that stays when the one that goes throws as it goes", () => {
    const { rerender } = render(drawn(true));
    rerender(drawn(false));

    expect(screen.getByText("the one that stays")).toBeInTheDocument();
    expect(screen.queryByText("This tab's split hit an error")).toBeNull();
    expect(handed).toHaveLength(1);
  });

  it("keeps it each time one goes, when what is inside is the same again", () => {
    const { rerender } = render(drawn(true));
    for (let time = 1; time <= 3; time += 1) {
      rerender(drawn(false));
      expect(screen.getByText("the one that stays"), `time ${time}`).toBeInTheDocument();
      expect(screen.queryByText("This tab's split hit an error")).toBeNull();
      rerender(drawn(true));
      expect(screen.getByText("the one that goes")).toBeInTheDocument();
    }
    // Nothing that throws as it goes is left for the test's own clean-up.
    rerender(drawn(false));
  });

  it("is tried once for each change of what is inside, and never goes round", async () => {
    const { rerender } = render(drawn(false, true));
    for (const both of [true, false, true]) {
      drew.mockClear();
      rerender(drawn(both, true));
      const settled = drew.mock.calls.length;
      await new Promise((later) => setTimeout(later, 50));
      expect(drew).toHaveBeenCalledTimes(settled);
      expect(settled).toBeLessThan(10);
      expect(screen.getByText("This tab's split hit an error")).toBeInTheDocument();
    }
  });

  it("says so when it breaks again, and does not go round", async () => {
    drew.mockClear();
    render(drawn(false, true));
    const settled = drew.mock.calls.length;
    await new Promise((later) => setTimeout(later, 50));

    expect(screen.getByText("This tab's split hit an error")).toBeInTheDocument();
    expect(drew).toHaveBeenCalledTimes(settled);
  });
});

describe("the window's last boundary", () => {
  it("offers to reload the window, where Show it again would meet the same error", async () => {
    breaks = "the strip broke for good";
    const reload = vi.fn();
    render(
      <WindowBoundary reload={reload}>
        <Strip />
      </WindowBoundary>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Reload window" }));
    breaks = undefined;

    expect(reload).toHaveBeenCalledOnce();
  });
});
