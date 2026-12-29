// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useEffect, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { commands } from "./bindings";
import { DialogEdges } from "./DialogEdges";
import { Dialog } from "./ui/dialog/Dialog";

/** **A dialog that cannot be drawn says so, and never takes the window** (#10944). */

type When = "draw" | "clean-up" | "never";
/** What the part does wrong, read as it happens, so a test can take the cause away. */
const fault: { when: When } = { when: "never" };
const fail = (when: When) => {
  if (fault.when === when) throw new Error(`the ${when} failed`);
};

beforeEach(() => {
  vi.spyOn(commands, "reportWindowError").mockResolvedValue({ status: "ok", data: null });
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});

afterEach(() => {
  fault.when = "never";
  cleanup();
  vi.restoreAllMocks();
});

function Part() {
  fail("draw");
  useEffect(() => () => fail("clean-up"), []);
  return <p>what it holds</p>;
}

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
      "purlis could not draw it. The rest of the window goes on.",
    );
    expect(screen.queryByRole("button", { name: "Create" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));

    expect(screen.queryByRole("dialog")).toBeNull();
    fault.when = "never";
    fireEvent.click(await screen.findByRole("button", { name: "Ask" }));
    expect(screen.getByRole("button", { name: "Create" })).toBeInTheDocument();
  });

  it("comes back on Show it again", () => {
    fault.when = "draw";
    render(<Window />);
    fault.when = "never";
    fireEvent.click(screen.getByRole("button", { name: "Show it again" }));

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
