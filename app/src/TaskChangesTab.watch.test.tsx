// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { TaskChangesTab } from "./TaskChangesTab";
import type { BranchChanged, TaskChanges, TaskFile, WatchedBranch } from "./bindings";

/**
 * **A task's changes are read again as its files change** (#1511): files in a branch folder are
 * no file of the project's, so the tab listens to the branches it lists.
 */

afterEach(() => {
  cleanup();
  clearMocks();
  vi.useRealTimers();
});

const PLANE = "/plane";
const MINE = { plane: PLANE, workspace: "alpha", repo: "api", piece: "fix-the-queue" };

const file = (path: string): TaskFile => ({
  path,
  mark: "changed",
  from: null,
  uncommitted: true,
  also: [],
});

const read = (files: TaskFile[]): TaskChanges => ({
  id: "01K6TASK",
  task: "fix the queue",
  running: true,
  own: { repo: "api", branch: "fix-the-queue", standing: "kept", acts: false, left: null },
  places: [
    {
      workspace: "alpha",
      repo: "api",
      piece: "fix-the-queue",
      base: "main",
      files,
      refused: [],
      more: 0,
      unread: null,
    },
  ],
  elsewhere: [],
  more: false,
  said: null,
  unknown: null,
});

function core() {
  const watched: WatchedBranch[][] = [];
  let files = [file("a.rs"), file("b.rs")];
  let reads = 0;
  mockIPC(
    (cmd, args) => {
      if (cmd === "branch_watch") {
        watched.push((args as { branches: WatchedBranch[] }).branches);
        return null;
      }
      if (cmd === "task_changes") {
        reads += 1;
        return read(files);
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    watched,
    reads: () => reads,
    write: (path: string) => (files = [...files, file(path)]),
  };
}

const moved = () => act(() => emit("branch-changed", { branches: [MINE] } satisfies BranchChanged));

const tab = () => <TaskChangesTab plane={PLANE} id="01K6TASK" changed={0} onOpenView={() => {}} />;

const settle = () => act(() => new Promise<void>((done) => setTimeout(done, 40)));

describe("a running task's changes", () => {
  it("are read again when a file of its branch changes, and let go as the tab closes", async () => {
    const { watched, reads, write } = core();
    const { unmount } = render(tab());
    await screen.findByText("a.rs");
    await waitFor(() => expect(watched).toEqual([[MINE]]));
    await settle();
    const before = reads();

    write("c.rs");
    await moved();

    expect(await screen.findByText("c.rs")).toBeInTheDocument();
    expect(reads()).toBe(before + 1);
    unmount();
    await waitFor(() => expect(watched.at(-1)).toEqual([]));
  });

  it("are read once more as the branch is first listened to, for what changed meanwhile", async () => {
    const { reads } = core();
    render(tab());
    await screen.findByText("a.rs");

    await waitFor(() => expect(reads()).toBe(2));
    await settle();
    expect(reads()).toBe(2);
  });

  it("keep the row the keyboard is on, drawn where it was, across a read", async () => {
    const { write } = core();
    render(tab());
    await screen.findByText("b.rs");
    await userEvent.tab();
    await userEvent.keyboard("{ArrowDown}");
    const row = document.activeElement;
    expect(row).toHaveTextContent("b.rs");

    write("c.rs");
    await moved();
    await screen.findByText("c.rs");

    expect(document.activeElement).toBe(row);
    expect(screen.queryByText(/Reading what the task changed/)).toBeNull();
  });
});

const MERGE = {
  task: "fix the queue",
  repo: "api",
  branch: "fix-the-queue",
  into: "main",
  tip: "a1b2c3d4e5f6",
  ahead: 1,
  behind: 0,
  uncommitted: [],
};

/** The core, for a task that has ended, whose next reads can be made to fail or to wait. */
function ended() {
  let files = [file("a.rs")];
  let reads = 0;
  let failing = false;
  let slow = false;
  const waiting: (() => void)[] = [];
  const merged: unknown[] = [];
  const answer = (): TaskChanges => ({
    ...read(files),
    running: false,
    own: { repo: "api", branch: "fix-the-queue", standing: "kept", acts: true, left: null },
  });
  mockIPC(
    (cmd, args) => {
      if (cmd === "task_changes") {
        reads += 1;
        if (failing) throw "git is busy";
        if (slow) return new Promise((done) => waiting.push(() => done(answer())));
        return answer();
      }
      if (cmd === "task_branch_merge_question") return MERGE;
      if (cmd === "task_branch_merge") {
        merged.push((args as { seen: unknown }).seen);
        return { branch: "fix-the-queue" };
      }
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    reads: () => reads,
    merged,
    write: (path: string) => (files = [...files, file(path)]),
    fail: (on: boolean) => (failing = on),
    hold: (on: boolean) => (slow = on),
    release: () => act(async () => waiting.splice(0).forEach((done) => done())),
  };
}

/** Past the spacing between two reads. */
const later = () => act(() => vi.advanceTimersByTimeAsync(1_100));

async function opened() {
  render(tab());
  await screen.findByText("a.rs");
  await settle();
  vi.useFakeTimers();
}

describe("a read of a task's changes that fails by itself", () => {
  it("keeps the list from before, says so, and the next move heals it", async () => {
    const core = ended();
    await opened();

    core.fail(true);
    await moved();
    await later();

    expect(screen.getByText("a.rs")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Merge…" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Discard branch…" })).toBeInTheDocument();
    expect(screen.getByText(/This is the list from before/)).toHaveTextContent("git is busy");

    core.fail(false);
    core.write("c.rs");
    await moved();
    await later();

    expect(screen.getByText("c.rs")).toBeInTheDocument();
    expect(screen.queryByText(/This is the list from before/)).toBeNull();
  });

  it("keeps an open Merge question, whose yes still sends the commit it showed", async () => {
    const core = ended();
    render(tab());
    await screen.findByText("a.rs");
    await settle();
    await userEvent.click(screen.getByRole("button", { name: "Merge…" }));
    const question = await screen.findByRole("alertdialog");

    core.fail(true);
    await moved();
    await settle();
    expect(question).toBeInTheDocument();

    await userEvent.click(within(question).getByRole("button", { name: "Merge branch" }));
    await waitFor(() => expect(core.merged).toEqual([MERGE]));
  });
});

describe("a task's changes that take longer to read than files move", () => {
  it("are read one at a time, and once more for what moved meanwhile", async () => {
    const core = ended();
    await opened();
    const before = core.reads();

    core.hold(true);
    await moved();
    await later();
    await moved();
    await later();
    expect(core.reads()).toBe(before + 1);

    await core.release();
    expect(core.reads()).toBe(before + 2);
    await core.release();
    await later();
    expect(core.reads()).toBe(before + 2);
  });
});
