// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { StrictMode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  act,
  cleanup,
  fireEvent,
  render as renderBare,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { showTheExplorer } from "./test-strips";
import { findResult } from "./actionResult.testkit";
import App from "./App";
import { forgetThisLaunch } from "./regions";

/**
 * **Merge on a branch folder's row asks first** (#11264): the question a task's merge asks,
 * naming the branch, where it goes and how many commits, and the merge is sent with what was
 * shown. The palette's route is `Commanding.test.tsx`'s; every other route runs the same
 * `mergeWorktree` (`actions.test.ts`, `actions.repos.test.ts`).
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;

type Asked = { cmd: string; args: Record<string, unknown> };

/** What the core answers a merge of `one` would land. */
const SEEN = {
  task: null,
  repo: "svc",
  branch: "fix/one",
  into: "main",
  tip: "1111111111111111111111111111111111111111",
  ahead: 3,
  behind: 0,
  uncommitted: [] as string[],
};

/** One workspace with one clone, one branch folder, and `chats` open in it. */
function core({
  seen = {},
  merge,
  chats = [],
  asks,
  two = false,
}: {
  /** Whether there is a second branch folder. */
  two?: boolean;
  seen?: Partial<typeof SEEN>;
  merge?: () => unknown;
  chats?: number[];
  /** What each question answers, the nth time it is asked. */
  asks?: (nth: number) => unknown;
} = {}) {
  let nth = 0;
  const asked: Asked[] = [];
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    asked.push({ cmd, args: a });
    if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
    if (cmd === "opened_chats") return [];
    if (cmd === "plane_sidebar")
      return {
        root: PLANE,
        personas: ["steward"],
        persona: "steward",
        unfiled: [],
        workspaces: [
          {
            name: "alpha",
            path: ALPHA,
            vision: "",
            todos: [],
            chats: chats.map((session) => ({
              session,
              name: String(session),
              cwd: `${ALPHA}/.worktrees/svc/one`,
              harness: "claude",
              in_front: true,
              resumed: null,
              fresh: null,
              profile: "claude",
              persona: "steward",
            })),
          },
        ],
      };
    if (cmd === "workspace_panels")
      return {
        workspace: a.workspace,
        repos: ["svc"],
        paths: { svc: `${ALPHA}/svc` },
        absent: [],
        refused: [],
        todos: [],
        todos_refused: null,
        personas: ["steward"],
        persona: "steward",
      };
    if (cmd === "workspace_repos")
      return { workspace: a.workspace, repos: [], cache_refused: null };
    if (cmd === "worktree_list")
      return [
        ...(two
          ? [
              {
                piece: "two",
                path: `${ALPHA}/.worktrees/svc/two`,
                branch: "fix/two",
                name: "two",
                wired: true,
                stale: false,
              },
            ]
          : []),
        {
          piece: "one",
          path: `${ALPHA}/.worktrees/svc/one`,
          branch: "fix/one",
          name: "one",
          wired: true,
          stale: false,
        },
      ];
    if (cmd === "worktree_of_chat")
      return {
        workspace: "alpha",
        repo: "svc",
        piece: "one",
        branch: "fix/one",
        wired: true,
        stale: false,
      };
    if (cmd === "worktree_merge_question") return asks?.(nth++) ?? { ...SEEN, ...seen };
    if (cmd === "worktree_merge")
      return merge?.() ?? { branch: "fix/one", was: "abc1234", now: "def5678" };
    if (cmd === "branch_status") return { changes: [], folders: [], more: 0, base: "main" };
    if (cmd === "branch_ahead_behind") return { ahead: 3, behind: 0, base: "main" };
    if (cmd === "reopened_focuses") return [];
    if (cmd === "chat_states") return [];
    if (cmd === "chats_that_would_not_start") return [];
    if (cmd === "running_sessions") return [];
    if (cmd === "alerts_everywhere") return [{ plane: PLANE, alerts: [], stopped: null }];
    return null;
  });
  return asked;
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const merged = (asked: Asked[]) => asked.filter((one) => one.cmd === "worktree_merge");

/** The branch's row, and Merge pressed in its menu. */
async function pressMerge(branch = /fix\/one/) {
  await showTheExplorer();
  const tree = await screen.findByRole("treegrid", { name: "Repos and branches" });
  const row = await within(tree).findByRole("row", { name: branch });
  // A pointer's press gives the row the keyboard before its menu opens; `fireEvent` does not.
  act(() => row.focus());
  fireEvent.contextMenu(row);
  await userEvent.click(
    within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Merge into svc…" }),
  );
  return row;
}

const question = () => screen.findByRole("alertdialog", { name: "Merge this branch?" });

describe("Merge on a branch folder's row (#11264)", () => {
  it("asks before it merges, naming the branch, where it goes and how many commits", async () => {
    const asked = core();
    render(<App />);
    await pressMerge();

    const asking = await question();
    expect(asking).toHaveTextContent(
      "This lands 3 commits of fix/one in main in svc. purlis only fast-forwards",
    );
    expect(merged(asked)).toEqual([]);
    // A stray Return says no.
    expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus();
  });

  it.each(["Cancel", "Escape"])("merges nothing on %s, and goes back to the row", async (way) => {
    const asked = core();
    render(<App />);
    const row = await pressMerge();
    const asking = await question();

    if (way === "Cancel")
      await userEvent.click(within(asking).getByRole("button", { name: "Cancel" }));
    else await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(row).toContainElement(document.activeElement as HTMLElement));
    expect(merged(asked)).toEqual([]);
  });

  it("sends what was shown with the yes, and says what landed", async () => {
    const asked = core();
    render(<App />);
    await pressMerge();

    await userEvent.click(within(await question()).getByRole("button", { name: "Merge branch" }));

    expect(await findResult("“fix/one” is merged: abc1234 → def5678")).toBeInTheDocument();
    expect(merged(asked).map((one) => one.args)).toEqual([
      { plane: PLANE, workspace: "alpha", repo: "svc", piece: "one", seen: SEEN },
    ]);
  });

  it("says why in the question where the branch moved since it was shown", async () => {
    const said = "What that branch would land has changed since you were asked.";
    core({
      merge: () => {
        throw said;
      },
    });
    render(<App />);
    await pressMerge();
    const asking = await question();

    await userEvent.click(within(asking).getByRole("button", { name: "Merge branch" }));

    expect(await within(asking).findByRole("alert")).toHaveTextContent(said);
  });

  it("shows what would land now after a refusal, and a second yes is to that", async () => {
    const moved = { ...SEEN, tip: "2".repeat(40), ahead: 4 };
    let tries = 0;
    const asked = core({
      asks: (nth) => (nth === 0 ? SEEN : moved),
      merge: () => {
        if (tries++ === 0) throw "What that branch would land has changed.";
        return undefined;
      },
    });
    render(<App />);
    await pressMerge();
    const asking = await question();

    await userEvent.click(within(asking).getByRole("button", { name: "Merge branch" }));

    expect(await within(asking).findByRole("alert")).toHaveTextContent(
      "It has changed since you opened this.",
    );
    expect(asking).toHaveTextContent("This lands 4 commits of fix/one");
    await waitFor(() =>
      expect(within(asking).getByRole("button", { name: "Cancel" })).toHaveFocus(),
    );
    // Nothing merges by itself.
    expect(merged(asked)).toHaveLength(1);

    await userEvent.click(within(asking).getByRole("button", { name: "Merge branch" }));
    await waitFor(() => expect(merged(asked)).toHaveLength(2));
    expect(merged(asked)[1]?.args.seen).toEqual(moved);
  });

  it("opens only the question of the latest press", async () => {
    let first: (seen: unknown) => void = () => {};
    const asked = core({
      two: true,
      asks: (nth) => (nth === 0 ? new Promise((done) => (first = done)) : { ...SEEN, ahead: 2 }),
    });
    render(<App />);
    await pressMerge();
    await pressMerge(/fix\/two/);
    expect(await question()).toHaveTextContent("This lands 2 commits");

    await act(async () => first(SEEN));

    expect(screen.getByRole("alertdialog")).toHaveTextContent("This lands 2 commits");
    expect(asked.filter((one) => one.cmd === "worktree_merge_question")).toHaveLength(2);
  });

  it("names the chat still open in the branch", async () => {
    core({ chats: [1] });
    render(<App />);
    await pressMerge();

    expect(await question()).toHaveTextContent("is still open in this branch's folder");
  });

  it("does not ask where files there are not committed, and says so", async () => {
    const asked = core({ seen: { uncommitted: ["wip.txt"] } });
    render(<App />);
    await pressMerge();

    expect(await findResult(/Its folder holds changes that are not committed/)).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(merged(asked)).toEqual([]);
  });
});
