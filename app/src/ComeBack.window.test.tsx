// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode, useEffect, useRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import App from "./App";
import type { OpenChat } from "./bindings";
import { aTabForEachChat } from "./laidOut.testkit";
import { forgetKeyboard } from "./paneKeyboard";
import { forgetThisLaunch } from "./regions";
import { stripNamed } from "./test-strips";

/**
 * **Closing the tab in front goes back to the tab you came from** (#11176), against the whole
 * window: the chat left is in front again, and what is typed next goes to it.
 */

vi.mock("./SessionPane", async () => {
  const { paneDrawn } = await import("./paneKeyboard");
  return {
    SessionPane: ({ plane, session }: { plane: string; session: number }) => {
      const pane = useRef<HTMLDivElement>(null);
      useEffect(() => paneDrawn(plane, session, () => pane.current?.focus()), [plane, session]);
      return (
        <div data-testid="pane" data-session={session} tabIndex={-1} ref={pane}>
          session {session}
        </div>
      );
    },
  };
});

const PLANE = "/home/dev/plane";

function chat(session: number): OpenChat {
  return {
    session,
    name: `ide.${session}`,
    cwd: `${PLANE}/workspaces/ide`,
    harness: null,
    in_front: session === 1,
    resumed: null,
    fresh: null,
    profile: null,
    persona: null,
    unreported: null,
    card: null,
    guessed: null,
    pinned: false,
    label: null,
    from: null,
  };
}

const open = [chat(1), chat(2), chat(3)];

beforeEach(() => {
  localStorage.clear();
  forgetThisLaunch();
  forgetKeyboard();
  mockIPC((cmd) => {
    if (cmd === "plugin:event|listen") return 1;
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return open;
    if (cmd === "plane_sidebar")
      return { root: PLANE, personas: [], persona: null, unfiled: open, workspaces: [] };
    if (cmd === "reopened_layout") return aTabForEachChat(open, () => null);
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    return null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

const theTab = (name: string) =>
  within(stripNamed("Tabs")).getByRole("tab", { name: new RegExp(name) });
const onScreen = () => screen.getByTestId("pane").getAttribute("data-session");

/** The window with chat 1 in front, and then chat 3, the far end of the strip. */
async function fromOneToThree() {
  render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
  await waitFor(() => expect(onScreen()).toBe("1"));
  await userEvent.click(theTab("ide\\.3"));
  await waitFor(() => expect(onScreen()).toBe("3"));
}

describe("closing the tab in front (#11176)", () => {
  it("brings back the chat left, with the keyboard in it, not the neighbour", async () => {
    await fromOneToThree();

    await userEvent.click(screen.getByRole("button", { name: "Close ide.3" }));

    await waitFor(() => expect(onScreen()).toBe("1"));
    await waitFor(() => expect(screen.getByTestId("pane")).toHaveFocus());
  });

  it("by Delete on its tab, brings that chat back with the strip's keyboard on its tab", async () => {
    await fromOneToThree();

    theTab("ide\\.3").focus();
    await userEvent.keyboard("{Delete}");

    await waitFor(() => expect(onScreen()).toBe("1"));
    await waitFor(() => expect(theTab("ide\\.1")).toHaveFocus());
    expect(theTab("ide\\.1")).toHaveAttribute("aria-selected", "true");
  });
});
