// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, render as renderBare, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { openUrl } from "@tauri-apps/plugin-opener";
import App from "./App";
import type { OpenChat, WorkModel } from "./bindings";
import { aTabForEachChat } from "./laidOut.testkit";
import { forgetShown } from "./test-shown";
import { stripNamed } from "./test-strips";
import { cellsOf, findGrid } from "./ui/table/table.testkit";
import { CAPPED_WORK, SOME_WORK } from "./workRows.fixtures";
import { forgetWorkShown } from "./WorkView";

/**
 * **The Work view** (W6, #737) against the whole window: offered from the palette for the
 * workspace in front, it lists the Work model's rows, toggles between the open and the closed
 * ones, says "200 of N" past the model's cap, opens a row's page, brings a linked chat to the
 * front, and, while it is drawn, tells the forge poller `work`.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane" tabIndex={-1}>
      session {session}
    </div>
  ),
}));

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(async () => undefined) }));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

beforeEach(() => globalThis.localStorage.clear());
afterEach(() => {
  cleanup();
  clearMocks();
  forgetShown();
  forgetWorkShown();
  vi.mocked(openUrl).mockClear();
});

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;

/** The chat linked to `acme/api#12`, open in this window as session 4. */
const PICKER_CHAT: OpenChat = {
  session: 4,
  name: "Port the picker",
  cwd: ALPHA,
  harness: "claude",
  in_front: true,
  resumed: null,
  fresh: null,
  profile: "claude",
  persona: null,
  unreported: null,
  card: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
};

const SIDEBAR = {
  root: PLANE,
  workspaces: [{ name: "alpha", path: ALPHA, vision: "Ship it", todos: [], chats: [PICKER_CHAT] }],
  personas: ["steward"],
  persona: "steward",
  unfiled: [],
};

function core(model: WorkModel = SOME_WORK) {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC(
    (cmd, args) => {
      const given = (args ?? {}) as Record<string, unknown>;
      asked.push({ cmd, args: given });
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "plane_sidebar") return SIDEBAR;
      if (cmd === "opened_chats") return [PICKER_CHAT];
      if (cmd === "reopened_views") return [];
      if (cmd === "reopened_layout") return aTabForEachChat([PICKER_CHAT], () => "alpha");
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "extension_views") return [];
      if (cmd === "extension_commands") return [];
      if (cmd === "extension_panels") return [];
      if (cmd === "extensions_on") return [];
      if (cmd === "project_theme_drawn") return null;
      if (cmd === "workspace_repos") return { workspace: "alpha", repos: [], cache_refused: null };
      if (cmd === "work_model") return model;
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    asked,
    /** Every focus the window told the forge poller, in order. */
    focuses: () =>
      asked.filter((one) => one.cmd === "merge_watch_focus").map((one) => one.args.focus),
  };
}

const strip = () => stripNamed("Tabs");
const selected = () => within(strip()).getByRole("tab", { selected: true }).textContent ?? "";

/** Opens the Work view from the palette, and answers its table. */
async function opened(): Promise<HTMLElement> {
  await screen.findByTestId("pane");
  await userEvent.keyboard("{F2}");
  const palette = await screen.findByRole("dialog", { name: "Command palette" });
  await userEvent.type(within(palette).getByRole("combobox"), "open work");
  await userEvent.click(await within(palette).findByRole("option", { name: /Open work/ }));
  return findGrid(screen, "Work in alpha");
}

/** The titles the table lists, top to bottom. */
function titles(table: HTMLElement): string[] {
  return within(table)
    .getAllByRole("row")
    .slice(1)
    .map((row) => cellsOf(row)[0].textContent ?? "");
}

describe("the Work view", () => {
  it("opens from the palette and lists the open rows with their columns", async () => {
    const { asked } = core();
    render(<App />);

    const table = await opened();

    expect(selected()).toContain("Work · alpha");
    expect(asked.filter((one) => one.cmd === "work_model").map((one) => one.args)).toContainEqual({
      plane: PLANE,
      workspace: "alpha",
    });
    expect(
      within(table)
        .getAllByRole("columnheader")
        .map((head) => head.textContent),
    ).toEqual(["Title", "Item", "State", "Labels", "Milestone", "Assignees", "Chats", "Updated"]);
    expect(titles(table)).toEqual([
      "Port the picker",
      "Fix the sign-in page",
      "Tabs keep their order",
    ]);
    expect(cellsOf(screen.getByTestId("work-acme/api#12")).map((cell) => cell.textContent)).toEqual(
      [
        "Port the picker",
        "acme/api#12public",
        "open",
        "ui, picker",
        "1.0, due 2026-12-20",
        "dev-one",
        "Port the picker (port-the-picker)",
        "2026-12-03",
      ],
    );
    // Who can read a repo the fill has not read is unknown, never private.
    expect(cellsOf(screen.getByTestId("work-acme/api#14"))[1].textContent).toBe(
      "acme/api#14visibility unknown",
    );
  });

  it("toggles to the closed rows and back", async () => {
    core();
    render(<App />);
    const table = await opened();

    await userEvent.click(screen.getByRole("radio", { name: /Closed/ }));
    await waitFor(() => expect(titles(table)).toEqual(["Drop the old setting"]));

    await userEvent.click(screen.getByRole("radio", { name: /Open/ }));
    await waitFor(() => expect(titles(table)).toHaveLength(3));
  });

  it("keeps the closed items chosen across a switch to another tab and back", async () => {
    core();
    render(<App />);
    const table = await opened();
    await userEvent.click(screen.getByRole("radio", { name: /Closed/ }));
    await waitFor(() => expect(titles(table)).toEqual(["Drop the old setting"]));

    await userEvent.click(within(strip()).getByRole("tab", { name: /Port the picker/ }));
    await waitFor(() => expect(selected()).toContain("Port the picker"));
    await userEvent.click(within(strip()).getByRole("tab", { name: /Work · alpha/ }));

    const again = await findGrid(screen, "Work in alpha");
    expect(screen.getByRole("radio", { name: /Closed/ })).toBeChecked();
    expect(titles(again)).toEqual(["Drop the old setting"]);
  });

  it("says 200 of N for each state past the model's cap", async () => {
    core(CAPPED_WORK);
    render(<App />);
    await opened();

    expect(screen.getByTestId("work-capped")).toHaveTextContent("200 of 431");
    await userEvent.click(screen.getByRole("radio", { name: /Closed/ }));
    await waitFor(() => expect(screen.getByTestId("work-capped")).toHaveTextContent("200 of 250"));
  });

  it("opens a row's page on its forge, and brings a linked chat to the front", async () => {
    core();
    render(<App />);
    const table = await opened();

    await userEvent.dblClick(within(table).getByText("Fix the sign-in page"));
    await waitFor(() =>
      expect(openUrl).toHaveBeenCalledWith("https://gitlab.example.com/team/app/-/issues/3"),
    );

    await userEvent.click(
      screen.getByRole("button", { name: "Show the chat Port the picker (port-the-picker)" }),
    );
    await waitFor(() => expect(selected()).toContain("Port the picker"));
  });

  it("tells the forge poller work while it is drawn, and the workspace once it is not", async () => {
    const { focuses } = core();
    render(<App />);
    await screen.findByTestId("pane");
    await waitFor(() => expect(focuses()).toContain("workspace"));
    expect(focuses()).not.toContain("work");

    await opened();
    await waitFor(() => expect(focuses().at(-1)).toBe("work"));

    // The chat's tab in front again: the Work tab is behind it, and not drawn.
    await userEvent.click(within(strip()).getByRole("tab", { name: /Port the picker/ }));
    await waitFor(() => expect(focuses().at(-1)).toBe("workspace"));
  });
});
