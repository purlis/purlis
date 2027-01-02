// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { openUrl } from "@tauri-apps/plugin-opener";
import App from "./App";
import type { OpenChat, WorkItemDetail, WorkItemFields, WorkModel } from "./bindings";
import { aTabForEachChat } from "./laidOut.testkit";
import { forgetShown } from "./test-shown";
import { stripNamed } from "./test-strips";
import { cellsOf, findGrid } from "./ui/table/table.testkit";
import {
  CAPPED_WORK,
  LIVE_WORK,
  MAY_NOTHING,
  MILESTONE_WORK,
  PICKER_DETAIL,
  SOME_WORK,
} from "./workRows.fixtures";
import { forgetWorkDrafts } from "./workDrafts";
import { forgetWorkShown } from "./WorkView";

/**
 * **The Work view** (W6, #737) against the whole window: offered from the palette for the
 * workspace in front, it lists the Work model's rows, toggles between the open and the closed
 * ones, says "200 of N" past the model's cap, opens a row's page, brings a linked chat to the
 * front, and, while it is drawn, tells the forge poller `work`. Start a chat on this (W15, #739)
 * opens the picker for an open issue and starts the chat on it through `start_chat_on_item`, and
 * each linked chat's card shows its live state. A row opens its item's detail pane (W12, #738):
 * the item read from its forge, edited and saved there only on Save, a refusal said with the edit
 * kept, and no control drawn that the person has no rights for.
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
  forgetWorkDrafts();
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

/** The picker's choices: one harness, and the steward persona by default. */
const START_OPTIONS = {
  profiles: [
    {
      name: "claude",
      kind: "claude",
      shown: "claude",
      source: "built-in",
      is_default: true,
      approval: null,
    },
  ],
  refused: [],
  personas: ["steward"],
  persona: "steward",
  persona_profiles: {},
  ignore_fix: null,
  declares_none: true,
};

/** What the core answers a save: the item saved, or the words of its refusal. */
type Saves = (change: unknown) => WorkItemFields | { refused: string } | Promise<WorkItemFields>;

/** What the core answers the reads of the Work view: a test changes it under the window. */
type Reads = {
  model?: WorkModel | { refused: string };
  item?: WorkItemDetail | { refused: string };
};

function core(
  model: WorkModel = SOME_WORK,
  saves?: Saves,
  refuseStarts = false,
  reads: Reads = {},
) {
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
      if (cmd === "work_model") {
        const answer = reads.model ?? model;
        if ("refused" in answer) throw answer.refused;
        return answer;
      }
      if (cmd === "work_item") {
        const answer = reads.item ?? PICKER_DETAIL;
        if ("refused" in answer) throw answer.refused;
        return answer;
      }
      if (cmd === "save_work_item") {
        const answer = saves?.(given.change);
        if (answer === undefined) throw "no save was expected";
        if ("refused" in answer) throw answer.refused;
        return answer;
      }
      if (cmd === "start_details") return [];
      if (cmd === "start_options" || cmd === "start_options_first") return START_OPTIONS;
      // The workspace's folder is a clone too, here: where a picker that read the folder in
      // front would offer its branch box.
      if (cmd === "workspace_panels")
        return {
          workspace: "alpha",
          repos: ["api"],
          paths: { api: ALPHA },
          absent: [],
          refused: [],
          todos: [],
          todos_refused: null,
          personas: ["steward"],
          persona: "steward",
          sessions: [],
          contributed: [],
        };
      if (refuseStarts && cmd === "start_chat_on_item")
        throw { words: "The pool is at its limit.", limit: null };
      if (cmd === "start_chat_on_item" || cmd === "start_chat")
        return { session: 9, label: null, notices: [], agents_md: [] };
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
        "Port the picker (port-the-picker)Start a chat on this",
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

  it("groups the items by state into the board, and by milestone with each one's progress", async () => {
    core(MILESTONE_WORK);
    render(<App />);
    await opened();

    await userEvent.click(screen.getByRole("radio", { name: "Board" }));
    const open = await screen.findByRole("group", { name: "Open" });
    expect(titles(within(open).getByRole("grid"))).toEqual([
      "Ship the board",
      "Say the due day",
      "Sort by number",
    ]);
    const closed = screen.getByRole("group", { name: "Closed" });
    expect(titles(within(closed).getByRole("grid"))).toEqual([
      "Draw the progress",
      "Count every item",
      "Drop the old list",
    ]);

    await userEvent.click(screen.getByRole("radio", { name: "Milestones" }));
    const due = await screen.findByRole("group", { name: "1.0, due 2026-12-31" });
    expect(within(due).getByRole("meter", { name: "Progress of 1.0" })).toHaveAttribute(
      "aria-valuetext",
      "2 of 3 closed",
    );
    expect(within(due).getByText("3 items")).toBeInTheDocument();
    expect(within(due).getByText("In acme/api and team/app")).toBeInTheDocument();
    const groups = within(screen.getByTestId("work-by-milestone"));
    expect(groups.getAllByRole("heading").map((heading) => heading.textContent)).toEqual([
      "1.0, due 2026-12-31",
      "1.1",
      "No milestone",
    ]);
    expect(
      groups.queryAllByRole("region"),
      "one landmark per milestone is noise: the groups are no landmarks",
    ).toEqual([]);
  });

  it("keeps the grouping chosen across a switch to another tab and back", async () => {
    core(MILESTONE_WORK);
    render(<App />);
    await opened();
    await userEvent.click(screen.getByRole("radio", { name: "Milestones" }));
    await screen.findByRole("group", { name: "1.1" });

    await userEvent.click(within(strip()).getByRole("tab", { name: /Port the picker/ }));
    await waitFor(() => expect(selected()).toContain("Port the picker"));
    await userEvent.click(within(strip()).getByRole("tab", { name: /Work · alpha/ }));

    await screen.findByRole("group", { name: "1.1" });
    expect(screen.getByRole("radio", { name: "Milestones" })).toBeChecked();
  });

  it("says 200 of N for each state past the model's cap", async () => {
    core(CAPPED_WORK);
    render(<App />);
    await opened();

    expect(screen.getByTestId("work-capped")).toHaveTextContent("200 of 431");
    await userEvent.click(screen.getByRole("radio", { name: /Closed/ }));
    await waitFor(() => expect(screen.getByTestId("work-capped")).toHaveTextContent("200 of 250"));
  });

  it("opens a row's detail pane, its page on its forge from there, and brings a linked chat to the front", async () => {
    core();
    render(<App />);
    const table = await opened();

    await userEvent.dblClick(within(table).getByText("Fix the sign-in page"));
    const pane = await screen.findByRole("region", { name: "Item team/app#3" });
    await userEvent.click(within(pane).getByRole("button", { name: "Open on GitLab" }));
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

  it("starts a chat on an open issue through the picker, on the item, never in a folder it names", async () => {
    const { asked } = core();
    render(<App />);
    await opened();

    await userEvent.click(
      screen.getByRole("button", { name: "Start a chat on this: acme/api#14" }),
    );
    const startChat = await screen.findByRole("button", { name: "Start chat" });
    // Always on the issue's branch: the picker offers no box to clear it.
    expect(screen.queryByRole("checkbox", { name: /new branch/ })).toBeNull();
    await userEvent.click(startChat);

    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "start_chat_on_item")).toHaveLength(1),
    );
    const start = asked.find((one) => one.cmd === "start_chat_on_item")?.args;
    expect(start).toMatchObject({
      plane: PLANE,
      on: { workspace: "alpha", item: "github:github.com/acme/api#14" },
      profile: "claude",
      persona: "steward",
    });
    // The core finds the clone and cuts the branch: the window names no folder.
    expect(start).not.toHaveProperty("cwd");
    expect(asked.filter((one) => one.cmd === "start_chat")).toEqual([]);
  });

  it("records the time from its tab being drawn to the chat started on an item, once an opening", async () => {
    const { asked } = core();
    render(<App />);
    await opened();
    expect(workStarts(asked)).toEqual([]);

    await startOnItem14();
    await waitFor(() => expect(workStarts(asked)).toHaveLength(1));
    // How long and when, and nothing else: no item, no workspace, no chat.
    expect(workStarts(asked)).toEqual([
      { kind: "work_start", ms: expect.any(Number), at: expect.any(Number) },
    ]);
  });

  it("records nothing for a start on an item the core refused", async () => {
    const { asked } = core(SOME_WORK, undefined, true);
    render(<App />);
    await opened();

    await startOnItem14();
    await waitFor(() => expect(asked.some((one) => one.cmd === "start_chat_on_item")).toBe(true));
    await screen.findByText(/The pool is at its limit/);
    expect(workStarts(asked)).toEqual([]);
  });

  it("records nothing for a chat started outside it, though it was opened before", async () => {
    const { asked } = core();
    render(<App />);
    await opened();

    await userEvent.click(screen.getAllByRole("button", { name: "New chat" })[0]);
    await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));
    await waitFor(() => expect(asked.some((one) => one.cmd === "start_chat")).toBe(true));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Start chat" })).toBeNull());
    expect(workStarts(asked)).toEqual([]);
  });

  it("offers the start on open issues only: never on a closed item", async () => {
    core();
    render(<App />);
    const table = await opened();
    expect(screen.getByRole("button", { name: "Start a chat on this: acme/api#12" })).toBeVisible();

    await userEvent.click(screen.getByRole("radio", { name: /Closed/ }));
    await waitFor(() => expect(titles(table)).toEqual(["Drop the old setting"]));
    expect(screen.queryByRole("button", { name: /Start a chat on/ })).toBeNull();
  });

  it("shows each linked chat's live state on its row", async () => {
    core(LIVE_WORK);
    render(<App />);
    await opened();

    const states = (testid: string) =>
      Array.from(
        screen.getByTestId(testid).querySelectorAll("[data-chat-state]"),
        (badge) => badge.textContent,
      );
    expect(states("work-acme/api#21")).toEqual(["Running"]);
    expect(states("work-acme/api#22")).toEqual(["Needs you"]);
    expect(states("work-acme/api#23")).toEqual(["PR #41 open"]);
    expect(states("work-acme/api#24")).toEqual(["PR #42 open", "CI failing"]);
    expect(states("work-team/app#5")).toEqual(["MR !7 open"]);
  });

  it("says a GitLab chat's live state in GitLab's words (W17a, #740)", async () => {
    core(LIVE_WORK);
    render(<App />);
    await opened();

    const states = (testid: string) =>
      Array.from(
        screen.getByTestId(testid).querySelectorAll("[data-chat-state]"),
        (badge) => badge.textContent,
      );
    expect(states("work-team/app#6")).toEqual(["Running"]);
    expect(states("work-team/app#8")).toEqual(["Needs you"]);
    expect(states("work-team/app#5")).toEqual(["MR !7 open"]);
    expect(states("work-team/app#9")).toEqual(["MR !11 open", "Pipeline failed"]);
    expect(screen.getByTestId("work-team/app#9")).not.toHaveTextContent(/PR #|CI failing/);
  });
});

/** The Work view's outcome bar's samples the window sent to the slow log (W8). */
const workStarts = (asked: readonly { cmd: string; args: unknown }[]) =>
  asked
    .filter((one) => one.cmd === "record_slow")
    .map((one) => (one.args as { moment: { kind: string } }).moment)
    .filter((moment) => moment.kind === "work_start");

/** Starts a chat on issue 14 from its row, through the picker. */
async function startOnItem14(): Promise<void> {
  await userEvent.click(screen.getByRole("button", { name: "Start a chat on this: acme/api#14" }));
  await userEvent.click(await screen.findByRole("button", { name: "Start chat" }));
}

/** Opens issue 12's detail pane, and waits for its description, read from the forge. */
async function paneOf12(table: HTMLElement): Promise<HTMLElement> {
  await userEvent.dblClick(within(table).getByText("Port the picker"));
  const pane = await screen.findByRole("region", { name: "Item acme/api#12" });
  await within(pane).findByText("The picker still draws its own list.");
  return pane;
}

describe("the Work view's detail pane (W12, #738)", () => {
  it("reads the item from its forge and draws its description as Markdown", async () => {
    const { asked } = core();
    render(<App />);
    const pane = await paneOf12(await opened());

    expect(asked.filter((one) => one.cmd === "work_item").map((one) => one.args)).toContainEqual({
      plane: PLANE,
      workspace: "alpha",
      key: "github:github.com/acme/api#12",
    });
    expect(within(pane).getByText("Search").tagName).toBe("STRONG");
    expect(within(pane).getByTestId("work-detail-labels")).toHaveTextContent("uipicker");
    expect(within(pane).getByTestId("work-detail-milestone")).toHaveTextContent("1.0");
  });

  it("sends nothing until Save, then only what changed, and draws what the forge answered", async () => {
    const sent: unknown[] = [];
    const { asked } = core(SOME_WORK, (change) => {
      sent.push(change);
      return { ...PICKER_DETAIL.item, labels: ["ui", "bug"], milestone: "1.1", body: "Done." };
    });
    render(<App />);
    const pane = await paneOf12(await opened());

    await userEvent.click(within(pane).getByRole("button", { name: "Edit" }));
    const labels = within(pane).getByRole("textbox", { name: "Labels" });
    await userEvent.clear(labels);
    await userEvent.type(labels, "ui, bug", { skipClick: true });
    const body = within(pane).getByRole("textbox", { name: "Description" });
    await userEvent.clear(body);
    await userEvent.type(body, "Done.", { skipClick: true });
    await userEvent.click(within(pane).getByRole("button", { name: /Milestone/ }));
    await userEvent.click(await screen.findByRole("option", { name: "1.1" }));
    expect(asked.some((one) => one.cmd === "save_work_item")).toBe(false);

    await userEvent.click(within(pane).getByRole("button", { name: "Save to GitHub" }));
    await waitFor(() => expect(within(pane).getByText("Done.")).toBeInTheDocument());
    expect(sent).toEqual([{ body: "Done.", labels: ["ui", "bug"], milestone: { number: 4 } }]);
    expect(asked.find((one) => one.cmd === "save_work_item")?.args).toMatchObject({
      plane: PLANE,
      workspace: "alpha",
      key: "github:github.com/acme/api#12",
    });
    expect(within(pane).getByTestId("work-detail-labels")).toHaveTextContent("uibug");
    expect(within(pane).getByTestId("work-detail-milestone")).toHaveTextContent("1.1");
  });

  it("says a refused save in the core's words and keeps the edit to try again", async () => {
    core(SOME_WORK, () => ({ refused: "The change was not saved: GitHub said 403 Forbidden" }));
    render(<App />);
    const pane = await paneOf12(await opened());

    await userEvent.click(within(pane).getByRole("button", { name: "Edit" }));
    const labels = within(pane).getByRole("textbox", { name: "Labels" });
    labels.focus();
    await userEvent.keyboard("{End}, bug");
    await userEvent.click(within(pane).getByRole("button", { name: "Save to GitHub" }));

    expect(
      await within(pane).findByText(
        "Not saved. The change was not saved: GitHub said 403 Forbidden",
      ),
    ).toBeInTheDocument();
    expect(within(pane).getByRole("textbox", { name: "Labels" })).toHaveValue("ui, picker, bug");
    expect(within(pane).getByRole("button", { name: "Save to GitHub" })).toBeEnabled();
  });

  it("draws no label control, and no Edit, for a person without triage rights", async () => {
    core({
      ...SOME_WORK,
      rows: SOME_WORK.rows.map((row) => ({ ...row, may: MAY_NOTHING })),
    });
    render(<App />);
    const pane = await paneOf12(await opened());

    expect(within(pane).queryByRole("button", { name: "Edit" })).toBeNull();
    expect(within(pane).queryByRole("textbox", { name: "Labels" })).toBeNull();
    expect(within(pane).queryByRole("button", { name: /Milestone/ })).toBeNull();
    // The labels are still read: only the control is gone.
    expect(within(pane).getByTestId("work-detail-labels")).toHaveTextContent("uipicker");
  });
});

describe("an edit of a work item not saved yet", () => {
  /** Opens `acme/api#12`, edits its description to `words`, and answers the pane. */
  async function edited(words: string) {
    const pane = await paneOf12(await opened());
    await userEvent.click(within(pane).getByRole("button", { name: "Edit" }));
    const body = within(pane).getByRole("textbox", { name: "Description" });
    await userEvent.clear(body);
    await userEvent.type(body, words, { skipClick: true });
    return pane;
  }

  const description = () => screen.getByRole("textbox", { name: "Description" });

  /** Leaves the Work view's tab for the chat's, and comes back. */
  async function awayAndBack() {
    await userEvent.click(within(strip()).getByRole("tab", { name: /Port the picker/ }));
    await waitFor(() => expect(selected()).toContain("Port the picker"));
    expect(screen.queryByTestId("work-detail")).toBeNull();
    await userEvent.click(within(strip()).getByRole("tab", { name: /Work · alpha/ }));
  }

  const focusAgain = () => act(() => void window.dispatchEvent(new Event("focus")));

  const without12: WorkModel = {
    ...SOME_WORK,
    rows: SOME_WORK.rows.filter((row) => !row.key.endsWith("acme/api#12")),
  };

  it("is still there after a switch to another tab and back", async () => {
    core();
    render(<App />);
    await edited("Half written");

    await awayAndBack();

    await waitFor(() => expect(description()).toHaveValue("Half written"));
  });

  it("is still there when a read of the list fails, and after the list is read again", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    await edited("Half written");

    reads.model = { refused: "git did not answer" };
    focusAgain();

    expect(await screen.findByTestId("work-trouble")).toHaveTextContent("git did not answer");
    expect(description()).toHaveValue("Half written");

    reads.model = SOME_WORK;
    focusAgain();
    await waitFor(() => expect(screen.queryByTestId("work-trouble")).toBeNull());
    expect(description()).toHaveValue("Half written");
  });

  it("can still be read when the item is no longer listed, and reopened once closed", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    const pane = await edited("Half written");

    reads.model = without12;
    focusAgain();
    await waitFor(() => expect(screen.queryByTestId("work-acme/api#12")).toBeNull());
    expect(description()).toHaveValue("Half written");

    await userEvent.click(within(pane).getByRole("button", { name: "Close acme/api#12" }));
    await userEvent.click(screen.getByRole("button", { name: "Show the edit" }));
    await waitFor(() => expect(description()).toHaveValue("Half written"));
  });

  it("is shown with Save off when the item can't be read on the way back", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    await edited("Half written");

    reads.item = { refused: "GitHub did not answer" };
    await awayAndBack();

    expect(await screen.findByText(/so Save is off.*GitHub did not answer/)).toBeInTheDocument();
    expect(description()).toHaveValue("Half written");
    expect(screen.getByRole("button", { name: "Save to GitHub" })).toBeDisabled();
  });

  it("is kept for each of two items", async () => {
    core();
    render(<App />);
    await edited("For twelve");
    await userEvent.dblClick(screen.getByTestId("work-acme/api#14"));
    const other = await screen.findByRole("region", { name: "Item acme/api#14" });
    await userEvent.click(await within(other).findByRole("button", { name: "Edit" }));
    await userEvent.clear(description());
    await userEvent.type(description(), "For fourteen", { skipClick: true });

    await userEvent.dblClick(within(screen.getByRole("grid")).getByText("Port the picker"));
    await waitFor(() => expect(description()).toHaveValue("For twelve"));
    await userEvent.dblClick(screen.getByTestId("work-acme/api#14"));
    await waitFor(() => expect(description()).toHaveValue("For fourteen"));
  });

  it("says the item changed meanwhile, and saves only what the person changed", async () => {
    const reads: Reads = {};
    const sent: unknown[] = [];
    core(
      SOME_WORK,
      (change) => {
        sent.push(change);
        return PICKER_DETAIL.item;
      },
      false,
      reads,
    );
    render(<App />);
    await edited("Mine");

    reads.item = {
      ...PICKER_DETAIL,
      item: { ...PICKER_DETAIL.item, body: "Theirs", labels: ["ui", "later"] },
    };
    await awayAndBack();

    await waitFor(() => expect(description()).toHaveValue("Mine"));
    expect(screen.getByRole("textbox", { name: "Labels" })).toHaveValue("ui, later");
    expect(
      await screen.findByText(
        "Changed on GitHub since you started editing: description. Saving replaces it with yours.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Save to GitHub" }));
    await waitFor(() => expect(sent).toEqual([{ body: "Mine", labels: null, milestone: null }]));
  });

  /** A forge whose save answers only when the test says so. */
  function heldSave() {
    const sent: unknown[] = [];
    let answer: (saved: WorkItemFields) => void = () => undefined;
    const saves: Saves = (change) => {
      sent.push(change);
      return new Promise<WorkItemFields>((resolve) => {
        answer = resolve;
      });
    };
    return { sent, saves, answer: (saved: WorkItemFields) => act(async () => answer(saved)) };
  }

  const save = () => userEvent.click(screen.getByRole("button", { name: "Save to GitHub" }));

  const theirs: WorkItemDetail = {
    ...PICKER_DETAIL,
    item: { ...PICKER_DETAIL.item, body: "Theirs", labels: ["ui", "later"] },
  };

  /** `SOME_WORK` with `may` for every row. */
  const allowed = (may: WorkModel["rows"][number]["may"]): WorkModel => ({
    ...SOME_WORK,
    rows: SOME_WORK.rows.map((row) => ({ ...row, may })),
  });

  it("sends none of their fields back after Dismiss", async () => {
    const reads: Reads = {};
    const forge = heldSave();
    core(SOME_WORK, forge.saves, false, reads);
    render(<App />);
    await edited("Mine");
    reads.item = theirs;
    await awayAndBack();

    await userEvent.click(await screen.findByRole("button", { name: /Dismiss/ }));
    expect(screen.getByRole("textbox", { name: "Labels" })).toHaveValue("ui, later");
    await save();

    await waitFor(() =>
      expect(forge.sent).toEqual([{ body: "Mine", labels: null, milestone: null }]),
    );
  });

  it("shows what was saved when the answer comes after the pane was drawn again", async () => {
    const forge = heldSave();
    core(SOME_WORK, forge.saves);
    render(<App />);
    await edited("Half written");
    await save();

    await awayAndBack();
    await screen.findByRole("button", { name: "Saving…" });
    await forge.answer({ ...PICKER_DETAIL.item, body: "Half written" });

    await waitFor(() =>
      expect(screen.getByTestId("work-detail-body")).toHaveTextContent("Half written"),
    );
    await userEvent.click(screen.getByRole("button", { name: "Edit" }));
    expect(description()).toHaveValue("Half written");
  });

  it("offers neither Drop my edit nor Dismiss while a save is under way", async () => {
    const reads: Reads = {};
    const forge = heldSave();
    core(SOME_WORK, forge.saves, false, reads);
    render(<App />);
    await edited("Mine");
    reads.item = theirs;
    await awayAndBack();
    await screen.findByRole("button", { name: "Drop my edit" });

    await save();

    await screen.findByRole("button", { name: "Saving…" });
    expect(screen.queryByRole("button", { name: "Drop my edit" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Dismiss/ })).toBeNull();
  });

  it("keeps a refused save's words and reason for the way back", async () => {
    core(SOME_WORK, () => ({ refused: "GitHub said 403 Forbidden" }));
    render(<App />);
    await edited("Half written");
    await save();
    await screen.findByText("Not saved. GitHub said 403 Forbidden");

    await awayAndBack();

    expect(await screen.findByText("Not saved. GitHub said 403 Forbidden")).toBeInTheDocument();
    expect(description()).toHaveValue("Half written");
  });

  it("keeps a description it may no longer send, and says so", async () => {
    const reads: Reads = {};
    const forge = heldSave();
    core(SOME_WORK, forge.saves, false, reads);
    render(<App />);
    await edited("Half written");
    screen.getByRole("textbox", { name: "Labels" }).focus();
    await userEvent.keyboard("{End}, bug");
    expect(screen.getByRole("textbox", { name: "Labels" })).toHaveValue("ui, picker, bug");

    reads.model = allowed({ body: false, labels: true, milestone: true });
    focusAgain();
    const said = /Save can't send your change to the description/;
    await screen.findByText(said);
    await save();
    await forge.answer({ ...PICKER_DETAIL.item, labels: ["ui", "picker", "bug"] });

    expect(forge.sent).toEqual([{ body: null, labels: ["ui", "picker", "bug"], milestone: null }]);
    await waitFor(() => expect(description()).toHaveValue("Half written"));
    expect(screen.getByText(said)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save to GitHub" })).toBeDisabled();
  });

  it("keeps a picked milestone while the milestones can't be read, and says so", async () => {
    const reads: Reads = {};
    const forge = heldSave();
    core(SOME_WORK, forge.saves, false, reads);
    render(<App />);
    await edited("Half written");
    await userEvent.click(screen.getByRole("button", { name: /Milestone/ }));
    await userEvent.click(await screen.findByRole("option", { name: "1.1" }));

    reads.item = { ...PICKER_DETAIL, milestones: [], milestones_trouble: "Not listed" };
    await awayAndBack();
    const said = /Save can't send your change to the milestone/;
    await screen.findByText(said);
    await save();
    await forge.answer({ ...PICKER_DETAIL.item, body: "Half written" });

    expect(forge.sent).toEqual([{ body: "Half written", labels: null, milestone: null }]);
    expect(await screen.findByText(said)).toBeInTheDocument();

    reads.item = { ...PICKER_DETAIL, item: { ...PICKER_DETAIL.item, body: "Half written" } };
    await awayAndBack();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: /Milestone/ })).toHaveTextContent("1.1"),
    );
  });

  it("leaves the caret where it is when a read of the list fails and recovers", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    await edited("Half written");
    const box = description();
    expect(box).toHaveFocus();

    reads.model = { refused: "git did not answer" };
    focusAgain();
    await screen.findByTestId("work-trouble");
    expect(box).toHaveFocus();

    reads.model = SOME_WORK;
    focusAgain();
    await waitFor(() => expect(screen.queryByTestId("work-trouble")).toBeNull());
    expect(box).toHaveFocus();
  });

  it("puts the focus in the pane on Show the edit", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    const pane = await edited("Half written");
    reads.model = without12;
    focusAgain();
    await waitFor(() => expect(screen.queryByTestId("work-acme/api#12")).toBeNull());
    await userEvent.click(within(pane).getByRole("button", { name: "Close acme/api#12" }));

    await userEvent.click(screen.getByRole("button", { name: "Show the edit" }));

    await waitFor(() =>
      expect(screen.getByTestId("work-detail")).toContainElement(
        document.activeElement as HTMLElement,
      ),
    );
  });

  it("takes the focus for Show the edit only, never later", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    const pane = await edited("Half written");
    reads.model = without12;
    focusAgain();
    await waitFor(() => expect(screen.queryByTestId("work-acme/api#12")).toBeNull());
    await userEvent.click(within(pane).getByRole("button", { name: "Close acme/api#12" }));
    await userEvent.click(screen.getByRole("button", { name: "Show the edit" }));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));

    const elsewhere = screen.getByRole("radio", { name: /Closed/ });
    elsewhere.focus();
    reads.model = SOME_WORK;
    focusAgain();
    await screen.findByTestId("work-detail");

    expect(elsewhere).toHaveFocus();
  });

  it("draws what a partial save sent while the item can't be read", async () => {
    const reads: Reads = {};
    const forge = heldSave();
    core(SOME_WORK, forge.saves, false, reads);
    render(<App />);
    await edited("Half written");
    screen.getByRole("textbox", { name: "Labels" }).focus();
    await userEvent.keyboard("{End}, bug");
    reads.model = allowed({ body: false, labels: true, milestone: true });
    focusAgain();
    await screen.findByText(/Save can't send your change to the description/);
    await save();
    const saved = { ...PICKER_DETAIL.item, labels: ["ui", "picker", "bug"] };
    await forge.answer(saved);
    // A read after the save, then one that fails.
    reads.item = { ...PICKER_DETAIL, item: saved };
    await awayAndBack();
    await screen.findByRole("textbox", { name: "Labels" });
    await waitFor(() => expect(screen.queryByText(/^Reading acme/)).toBeNull());
    reads.item = { refused: "GitHub did not answer" };
    await awayAndBack();
    await screen.findByText(/so Save is off/);

    expect(screen.getByRole("textbox", { name: "Labels" })).toHaveValue("ui, picker, bug");
  });

  it("says only that a field can't be sent when it also changed on the forge", async () => {
    const reads: Reads = {};
    core(SOME_WORK, undefined, false, reads);
    render(<App />);
    await edited("Mine");

    reads.item = { ...PICKER_DETAIL, item: { ...PICKER_DETAIL.item, body: "Theirs" } };
    reads.model = allowed({ body: false, labels: true, milestone: true });
    await awayAndBack();

    await screen.findByText(/Save can't send your change to the description/);
    expect(screen.queryByText(/Saving replaces/)).toBeNull();
  });

  it("shows a newer read of the item after a save", async () => {
    const reads: Reads = {};
    core(SOME_WORK, () => ({ ...PICKER_DETAIL.item, body: "Half written" }), false, reads);
    render(<App />);
    await edited("Half written");
    await save();
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull());

    reads.item = { ...PICKER_DETAIL, item: { ...PICKER_DETAIL.item, body: "Newer" } };
    await awayAndBack();
    const table = await findGrid(screen, "Work in alpha");
    await userEvent.dblClick(within(table).getByText("Port the picker"));

    expect(await screen.findByTestId("work-detail-body")).toHaveTextContent("Newer");
  });

  it.each(["Cancel", "Save to GitHub"])("is gone after %s", async (press) => {
    core(SOME_WORK, () => ({ ...PICKER_DETAIL.item, body: "Half written" }));
    render(<App />);
    const pane = await edited("Half written");

    await userEvent.click(within(pane).getByRole("button", { name: press }));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Description" })).toBeNull());
    await awayAndBack();

    await findGrid(screen, "Work in alpha");
    expect(screen.queryByTestId("work-detail")).toBeNull();
  });
});
