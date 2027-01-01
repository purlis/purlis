// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";

/**
 * **Projects waiting to be approved are asked about one at a time** (ADR 0035), and one whose
 * question cannot be drawn never hides the next (#11011), against the whole window.
 */

const fault = vi.hoisted(() => ({ asking: true }));
vi.mock("./ApprovePlane", async (original) => {
  const real = await original<typeof import("./ApprovePlane")>();
  function ApprovePlane(props: Parameters<typeof real.ApprovePlane>[0]) {
    if (fault.asking) throw new Error("the question broke");
    return <real.ApprovePlane {...props} />;
  }
  return { ...real, ApprovePlane };
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const ONE = "/home/dev/one";
const TWO = "/home/dev/two";
const NOTHING = { plugins: [], env: [], starts: [], profiles: [], grants: [], fonts: [] };

/** A core whose restore holds two projects, neither approved on this machine. */
function core() {
  mockIPC((cmd, args) => {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plane_at_launch") return { plane: null, from: null, why: null };
    if (cmd === "planes_to_restore")
      return { windows: [{ planes: [ONE, TWO], active: null }], dropped: [] };
    if (cmd === "open_plane") {
      const { path } = args as { path: string };
      return { plane: null, ask: { path, contributes: NOTHING, changes: [], first: true } };
    }
    if (cmd === "opened_chats" || cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
    return null;
  });
}

const BROKE = { name: "This dialog hit an error" };

describe("two projects waiting to be approved", () => {
  it("are each said when neither question can be drawn, one Close after the other", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    fault.asking = true;
    core();
    render(<App />);

    const first = await screen.findByRole("dialog", BROKE);
    await userEvent.click(within(first).getByRole("button", { name: "Close" }));

    const second = await screen.findByRole("dialog", BROKE);
    expect(second).not.toBe(first);
    // The second is the last: a third would be a project asked about twice.
    await userEvent.click(within(second).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("leave the second to be asked when only the first could not be drawn", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    fault.asking = true;
    core();
    render(<App />);
    const first = await screen.findByRole("dialog", BROKE);
    fault.asking = false;
    await userEvent.click(within(first).getByRole("button", { name: "Close" }));

    await waitFor(() => expect(screen.getByRole("dialog")).toHaveTextContent(TWO));
  });
});
