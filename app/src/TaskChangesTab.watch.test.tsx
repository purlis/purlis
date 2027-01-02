// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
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
