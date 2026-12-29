// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode, useEffect, useLayoutEffect, useState, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { commands, type WindowErrorSeen } from "./bindings";
import { DialogEdges, LastPage, PartEdge } from "./PartEdge";
import { Dialog } from "./ui/dialog/Dialog";
import { watchWindowErrors } from "./windowErrors";

/**
 * **An error is held at the edge of the part it was in** (#10944): the part says what happened
 * and offers a way on, everything beside it stays, and the error is handed to the core once.
 */

let handed: WindowErrorSeen[];
let stop: () => void;

beforeEach(() => {
  handed = [];
  vi.spyOn(commands, "reportWindowError").mockImplementation((error) => {
    handed.push(error);
    return Promise.resolve({ status: "ok", data: null });
  });
  // React says each error it caught on the console too: expected here, and only noise.
  vi.spyOn(console, "error").mockImplementation(() => {});
  stop = watchWindowErrors(window);
});

afterEach(() => {
  fault.when = "never";
  cleanup();
  stop();
  vi.restoreAllMocks();
});

/** What a part does wrong, and when. Read as it happens, so a test can take the cause away. */
type When = "draw" | "effect" | "layout effect" | "clean-up" | "never";
const fault: { when: When } = { when: "never" };
const fail = (when: When) => {
  if (fault.when === when) throw new Error(`the ${when} failed`);
};

function Part({ of = "a" }: { of?: string }) {
  fail("draw");
  useEffect(() => {
    fail("effect");
    return () => fail("clean-up");
  }, [of]);
  useLayoutEffect(() => fail("layout effect"), [of]);
  return <button>{`Part ${of}`}</button>;
}

const drawn = (what: ReactNode) => render(<StrictMode>{what}</StrictMode>);
const again = () => screen.getByRole("button", { name: "Try again" });

describe("a part that throws", () => {
  it.each(["draw", "effect", "layout effect"] as const)(
    "in its %s is held at its edge, and what is beside it stays",
    (when) => {
      fault.when = when;
      drawn(
        <>
          <PartEdge what="this pane" cause="pane">
            <Part />
          </PartEdge>
          <button>Beside</button>
        </>,
      );

      expect(screen.getByRole("button", { name: "Beside" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Part a" })).toBeNull();
      expect(
        screen.getByText(`purlis could not draw this pane: the ${when} failed.`),
      ).toBeInTheDocument();
    },
  );

  it("in its clean-up, as what it shows changes, is held at its edge", () => {
    fault.when = "never";
    const { rerender } = render(
      <PartEdge what="this pane" cause="pane">
        <Part of="a" />
      </PartEdge>,
    );
    fault.when = "clean-up";
    rerender(
      <PartEdge what="this pane" cause="pane">
        <Part of="b" />
      </PartEdge>,
    );

    expect(screen.getByText(/the clean-up failed/)).toBeInTheDocument();
  });

  it("comes back on Try again once the cause is gone", () => {
    fault.when = "draw";
    drawn(
      <PartEdge what="this pane" cause="pane">
        <Part />
      </PartEdge>,
    );
    fault.when = "never";
    fireEvent.click(again());

    expect(screen.getByRole("button", { name: "Part a" })).toBeInTheDocument();
    expect(screen.queryByText(/could not draw/)).toBeNull();
  });

  it("that still fails on Try again says so again, tried once for the press, not in a loop", async () => {
    fault.when = "effect";
    const drew = vi.fn();
    function Counted() {
      drew();
      useEffect(() => fail("effect"), []);
      return null;
    }
    render(
      <PartEdge what="this pane" cause="pane">
        <Counted />
      </PartEdge>,
    );
    // React itself draws a part once more when its first effect fails, before it gives it up.
    const atFirst = drew.mock.calls.length;
    await new Promise((later) => setTimeout(later, 50));
    expect(drew).toHaveBeenCalledTimes(atFirst);
    fireEvent.click(again());
    await new Promise((later) => setTimeout(later, 50));

    expect(again()).toBeInTheDocument();
    expect(drew).toHaveBeenCalledTimes(atFirst + 1);
  });

  it("is drawn again, unpressed, when it is given something else to show", () => {
    fault.when = "draw";
    const at = (on: string) => (
      <PartEdge what="this pane" cause="pane" resetOn={on}>
        <Part of={on} />
      </PartEdge>
    );
    const { rerender } = render(at("a"));
    fault.when = "never";
    rerender(at("a"));
    expect(screen.queryByRole("button", { name: "Part a" })).toBeNull();
    rerender(at("b"));

    expect(screen.getByRole("button", { name: "Part b" })).toBeInTheDocument();
  });

  it("as it is given something else to show falls at its own edge, not the one around it", () => {
    fault.when = "never";
    const at = (on: string) => (
      <PartEdge what="the window" cause="outer">
        <PartEdge what="this pane" cause="pane" resetOn={on}>
          <Part of={on} />
        </PartEdge>
      </PartEdge>
    );
    const { rerender } = render(at("a"));
    fault.when = "draw";
    rerender(at("b"));

    expect(screen.getByText(/could not draw this pane/)).toBeInTheDocument();
    expect(screen.queryByText(/could not draw the window/)).toBeNull();
  });

  it("offers the way out its place gives it", () => {
    fault.when = "draw";
    const close = vi.fn();
    drawn(
      <PartEdge what="this pane" cause="pane" way={{ label: "Close pane", onPress: close }}>
        <Part />
      </PartEdge>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Close pane" }));

    expect(close).toHaveBeenCalledOnce();
  });
});

describe("what the core is handed", () => {
  it("is the error, once, however often it is drawn again", () => {
    fault.when = "draw";
    drawn(
      <PartEdge what="this pane" cause="pane">
        <Part />
      </PartEdge>,
    );
    fireEvent.click(again());
    fireEvent.click(again());

    expect(handed).toHaveLength(1);
  });

  it("is only what an uncaught error sends: its name, its message and where it was thrown", () => {
    const thrown = new TypeError("cannot read workspace of undefined");
    thrown.stack =
      "draw@tauri://localhost/assets/index-3f2a9c.js:1:4242\n" +
      "render@tauri://localhost/assets/index-3f2a9c.js:9:1";
    function Fails(): ReactNode {
      throw thrown;
    }
    drawn(
      <PartEdge what="this pane" cause="pane">
        <Fails />
      </PartEdge>,
    );

    expect(handed).toEqual([
      {
        name: "TypeError",
        message: "cannot read workspace of undefined",
        source: "tauri://localhost/assets/index-3f2a9c.js",
        line: 1,
        column: 4242,
        rejection: false,
      },
    ]);
  });
});

describe("the keyboard", () => {
  it("goes to what the part says when it was in the part, and back into it on Try again", async () => {
    fault.when = "never";
    const at = (of: string) => (
      <PartEdge what="this pane" cause="pane">
        <Part of={of} />
      </PartEdge>
    );
    const { rerender } = render(at("a"));
    screen.getByRole("button", { name: "Part a" }).focus();
    fault.when = "draw";
    rerender(at("b"));
    expect(screen.getByRole("group", { name: /could not draw this pane/ })).toHaveFocus();

    fault.when = "never";
    again().focus();
    fireEvent.click(again());
    await waitFor(() => expect(screen.getByRole("button", { name: "Part b" })).toHaveFocus());
  });

  it("stays where it is when it was somewhere else", () => {
    fault.when = "never";
    const at = (of: string) => (
      <>
        <button>Beside</button>
        <PartEdge what="this pane" cause="pane">
          <Part of={of} />
        </PartEdge>
      </>
    );
    const { rerender } = render(at("a"));
    screen.getByRole("button", { name: "Beside" }).focus();
    fault.when = "draw";
    rerender(at("b"));

    expect(screen.getByRole("button", { name: "Beside" })).toHaveFocus();
  });
});

describe("a part that draws itself again once (`redraws`)", () => {
  /** Two parts that share an edge, the second of which can be taken away. */
  const at = (both: boolean) => (
    <PartEdge what="this tab" cause="tab" redraws resetOn={both ? "a b" : "a"}>
      <button>Part a</button>
      {both && <Part of="b" />}
    </PartEdge>
  );

  it("keeps the part that stays when the one that goes fails as it goes", () => {
    fault.when = "never";
    const { rerender } = render(at(true));
    fault.when = "clean-up";
    rerender(at(false));

    expect(screen.getByRole("button", { name: "Part a" })).toBeInTheDocument();
    expect(screen.queryByText(/could not draw/)).toBeNull();
    expect(handed).toHaveLength(1);
  });

  it("says so when it fails again at once", () => {
    fault.when = "layout effect";
    render(at(true));

    expect(screen.getByText(/could not draw this tab/)).toBeInTheDocument();
  });
});

describe("a dialog", () => {
  const Ask = ({ onCancel, own = false }: { onCancel: () => void; own?: boolean }) => {
    if (own) fail("draw");
    return (
      <Dialog title="New branch" onClose={onCancel} main={{ children: "Create", onPress: vi.fn() }}>
        <Part />
      </Dialog>
    );
  };
  function Window({ own }: { own?: boolean }) {
    const [asked, setAsked] = useState(true);
    return (
      <>
        <button onClick={() => setAsked(true)}>Ask</button>
        <DialogEdges>{asked && <Ask own={own} onCancel={() => setAsked(false)} />}</DialogEdges>
      </>
    );
  }

  it.each([
    ["what it holds", false],
    ["itself", true],
  ])("that cannot draw %s says so, without its main action, and closes", async (_, own) => {
    fault.when = "draw";
    render(<Window own={own} />);

    expect(screen.getByRole("dialog")).toHaveTextContent(
      "purlis could not draw this dialog: the draw failed.",
    );
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    fault.when = "never";
    fireEvent.click(await screen.findByRole("button", { name: "Ask" }));
    expect(screen.getByRole("button", { name: "Create" })).toBeInTheDocument();
  });

  it("comes back on Try again", () => {
    fault.when = "draw";
    render(<Window />);
    fault.when = "never";
    fireEvent.click(again());

    expect(screen.getByRole("button", { name: "Create" })).toBeInTheDocument();
  });

  it("that fails as it closes leaves the window as it was", async () => {
    fault.when = "never";
    render(<Window />);
    fault.when = "clean-up";
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    expect(await screen.findByRole("button", { name: "Ask" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("with no way out of its own is put away when it still fails", () => {
    fault.when = "draw";
    render(
      <DialogEdges>
        <Part />
      </DialogEdges>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("the last page", () => {
  it("stands where nothing else could hold the error, with a way to reload the window", () => {
    fault.when = "draw";
    const reload = vi.fn();
    drawn(
      <LastPage reload={reload}>
        <Part />
      </LastPage>,
    );
    expect(screen.getByRole("heading")).toHaveTextContent("purlis could not draw this window");
    expect(screen.getByText(/the draw failed/)).toBeInTheDocument();
    act(() => fireEvent.click(screen.getByRole("button", { name: "Reload window" })));

    expect(reload).toHaveBeenCalledOnce();
    expect(handed).toHaveLength(1);
  });
});
