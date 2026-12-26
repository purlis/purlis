// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, waitFor } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { aWindow, rootOf, settled } from "./projectSwitch.testkit";
import { askWayOut } from "./saving";

vi.mock("./SessionPane", () => ({ SessionPane: () => <div data-testid="pane" /> }));

afterEach(() => {
  cleanup();
  clearMocks();
});

const SHAPE = { projects: 1, chats: 1, workspaces: 1 };

describe("a blocked save's terminal (#10581)", () => {
  it.each([
    ["the resolve folder it names", `${rootOf(0)}/.purlis/resolve`],
    ["the project's root when it names none", undefined],
  ])(
    "opens in %s",
    async (_, folder) => {
      const cwds: unknown[] = [];
      const { asked } = await aWindow(SHAPE, {
        open_session: (given) => {
          cwds.push(given.cwd);
          return 71;
        },
      });
      await settled(asked);

      act(() => askWayOut(rootOf(0), "terminal", folder));

      await waitFor(() => expect(cwds).toEqual([folder ?? rootOf(0)]));
    },
    60_000,
  );
});
