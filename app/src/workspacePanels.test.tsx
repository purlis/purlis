// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { useWorkspacePanels, useWorkspacePanelsStore } from "./workspacePanels";
import type { WorkspaceState } from "./workspaceState";
import type { Panels as PanelsModel } from "./bindings";

afterEach(() => {
  cleanup();
  clearMocks();
});

/** The project these answers are for. A workspace name is only half an answer: two projects
 *  can both have an `alpha`, so every ask carries the project it is about. */
const PLANE = "/home/dev/plane";

const PANELS: PanelsModel = {
  workspace: "alpha",
  repos: ["svc", "tool"],
  paths: {},
  absent: [],
  refused: [],
  todos: [],
  todos_refused: null,
  done_todos: [],
  personas: ["steward"],
  persona: "steward",
  sessions: [],
  contributed: [],
};

function piece(name: string, on: Record<string, unknown> = {}) {
  return {
    piece: name,
    path: `/home/dev/plane/workspaces/alpha/.worktrees/svc/${name}`,
    branch: name,
    name: name,
    wired: true,
    stale: false,
    ...on,
  };
}

/** The core, counting what it was asked. Its events are mocked, so a test can say the plane
 *  changed on disk. */
function core(answer: (cmd: string, args: Record<string, unknown>) => unknown): {
  asked: { cmd: string; args: Record<string, unknown> }[];
} {
  const asked: { cmd: string; args: Record<string, unknown> }[] = [];
  mockIPC(
    (cmd, args) => {
      asked.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      return answer(cmd, (args ?? {}) as Record<string, unknown>);
    },
    { shouldMockEvents: true },
  );
  return { asked };
}

/** The store as a view holds it, and the whole state as a reader of everything draws it. */
function useWorkspaceState(
  plane: string,
  workspace: string | undefined,
  again = 0,
): WorkspaceState {
  const store = useWorkspacePanelsStore(plane, workspace, again);
  return useWorkspacePanels(store, workspace, (state) => state);
}

/** What the core says when a memory or a session record of `workspace` is written. */
const written = (workspace: string | null) =>
  act(() =>
    emit("plane-changed", {
      plane: PLANE,
      changes: [],
      answers: [{ answer: "panels", workspace }, { answer: "views" }],
    }),
  );

const settle = () => act(() => new Promise((done) => setTimeout(done, 20)));

const ORDINARY = (cmd: string, args: Record<string, unknown>) => {
  if (cmd === "workspace_panels") return PANELS;
  if (cmd === "workspace_repos") return { workspace: "alpha", repos: [], cache_refused: null };
  if (cmd === "worktree_list") return args.repo === "svc" ? [piece("one"), piece("two")] : [];
  return null;
};

describe("the focused workspace's panels", () => {
  it("reads the plane again when it changes on disk, and asks git nothing more", async () => {
    // charter-app#264. The plane moving on disk is a todo closed in a terminal, so the plane
    // read runs again — and `git status` per clone, five seconds each at worst, does not, nor
    // does `git worktree list` while the clone names are the same.
    // A fresh answer per read, as the core's is: the clone list is a new array each time.
    const { asked } = core((cmd, args) =>
      cmd === "workspace_panels" ? { ...PANELS, repos: [...PANELS.repos] } : ORDINARY(cmd, args),
    );
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));
    await waitFor(() => expect(result.current.pieces.tool).toEqual([]));

    await written("alpha");
    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "workspace_panels")).toHaveLength(2),
    );
    await settle();

    expect(asked.filter((one) => one.cmd === "workspace_repos")).toHaveLength(1);
    expect(asked.filter((one) => one.cmd === "worktree_list")).toHaveLength(2);
    expect(result.current.pieces.svc).toHaveLength(2);
  });

  it("names a clone's branch folders before their state is read, then fills each state in", async () => {
    // #5321: the list's first answer is names alone, each folder's state still coming, and the
    // states follow in their own answer, which the store asks for once the names are in.
    let read: (states: unknown) => void = () => undefined;
    const states = new Promise((done) => {
      read = done;
    });
    core((cmd, args) => {
      if (cmd === "worktree_list")
        return args.repo === "svc"
          ? [piece("one", { reading: true }), piece("two", { reading: true })]
          : [];
      if (cmd === "worktree_states") return args.repo === "svc" ? states : Promise.resolve([]);
      return ORDINARY(cmd, args);
    });
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() =>
      expect(result.current.pieces.svc?.map((one) => [one.piece, one.reading])).toEqual([
        ["one", true],
        ["two", true],
      ]),
    );

    await act(async () => {
      read([piece("one", { uncommitted: 0 }), piece("two", { uncommitted: 3 })]);
      await states;
    });

    await waitFor(() =>
      expect(
        result.current.pieces.svc?.map((one) => [one.piece, one.reading, one.uncommitted]),
      ).toEqual([
        ["one", undefined, 0],
        ["two", undefined, 3],
      ]),
    );
  });

  it("fills in each folder as it is read, asking again while any is still reading", async () => {
    // H16: an answer may be partial, a folder still being read says `reading`, and the store asks
    // again at once. 133 folders took 47 s in one answer.
    const answers = [
      [
        { piece: "one", uncommitted: 0 },
        { piece: "two", reading: true },
      ],
      [
        { piece: "one", uncommitted: 0 },
        { piece: "two", uncommitted: 3 },
      ],
    ];
    let asks = 0;
    core((cmd, args) => {
      if (cmd === "worktree_list")
        return args.repo === "svc"
          ? [piece("one", { reading: true }), piece("two", { reading: true })]
          : [];
      if (cmd === "worktree_states")
        return args.repo === "svc" ? (answers[asks++] ?? answers[1]) : [];
      return ORDINARY(cmd, args);
    });
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() =>
      expect(
        result.current.pieces.svc?.map((one) => [one.piece, one.reading, one.uncommitted]),
      ).toEqual([
        ["one", undefined, 0],
        ["two", undefined, 3],
      ]),
    );
    expect(asks).toBe(2);
  });

  it("names its refresh's round when it asks again, and starts a new one on each refresh", async () => {
    // #7667: an answer read for an earlier refresh is never given to a later one, so each
    // refresh's first ask names no round, and its asks for the rest name the one it was told.
    let round = 0;
    let asks = 0;
    const { asked } = core((cmd, args) => {
      if (cmd === "worktree_list")
        return args.repo === "svc"
          ? [piece("one", { reading: true }), piece("two", { reading: true })]
          : [];
      if (cmd === "worktree_states") {
        if (args.repo !== "svc") return [];
        if (args.round === null) round += 1;
        const first = asks++ % 2 === 0;
        return [
          { piece: "one", uncommitted: 0, round },
          first ? { piece: "two", reading: true, round } : { piece: "two", uncommitted: 3, round },
        ];
      }
      return ORDINARY(cmd, args);
    });
    const rounds = () =>
      asked
        .filter((one) => one.cmd === "worktree_states" && one.args.repo === "svc")
        .map((one) => one.args.round);
    const { result, rerender } = renderHook(
      ({ again }: { again: number }) => useWorkspaceState(PLANE, "alpha", again),
      { initialProps: { again: 0 } },
    );
    await waitFor(() => expect(result.current.pieces.svc?.[1]?.uncommitted).toBe(3));
    expect(rounds()).toEqual([null, 1]);

    rerender({ again: 1 });
    await waitFor(() => expect(rounds()).toHaveLength(4));
    expect(rounds()).toEqual([null, 1, null, 2]);
  });

  it("says why a folder's state is unknown when reading the states is refused", async () => {
    // Never left "reading" for ever, and never drawn as clean (#1476).
    core((cmd, args) => {
      if (cmd === "worktree_list")
        return args.repo === "svc" ? [piece("one", { reading: true })] : [];
      if (cmd === "worktree_states") throw new Error("git is gone");
      return ORDINARY(cmd, args);
    });
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() => expect(result.current.pieces.svc?.[0]?.unread).toMatch(/git is gone/));
    expect(result.current.pieces.svc?.[0]?.reading).toBeUndefined();
    expect(result.current.pieces.svc?.[0]?.uncommitted).toBeUndefined();
  });

  it("asks git for the pieces once per clone, however often the window renders", async () => {
    // **The measurement #133 asked for, kept as a bound rather than a millisecond.** Every
    // one of these is a `git worktree list` subprocess in the core, so the thing worth
    // pinning is the COUNT: one per clone per focused workspace, and none at all for a
    // re-render. An effect that depended on a fresh array would make it one per clone per
    // render, which nothing on screen would show and every keystroke would pay for.
    const { asked } = core(ORDINARY);

    const { result, rerender } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() => expect(result.current.pieces.svc).toHaveLength(2));
    rerender();
    rerender();
    rerender();
    await waitFor(() => expect(result.current.pieces.tool).toEqual([]));

    const lists = asked.filter((one) => one.cmd === "worktree_list");
    expect(lists.map((one) => one.args.repo)).toEqual(["svc", "tool"]);
    // And the two asks that were here before this record, still once each.
    expect(asked.filter((one) => one.cmd === "workspace_panels")).toHaveLength(1);
    expect(asked.filter((one) => one.cmd === "workspace_repos")).toHaveLength(1);
  });

  it("names its plane on every ask, because a workspace name is only half an answer", async () => {
    const { asked } = core(ORDINARY);

    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() => expect(result.current.pieces.svc).toHaveLength(2));
    for (const one of asked) expect(one.args.plane).toBe(PLANE);
  });

  it("says why a clone's worktrees could not be listed rather than showing none", async () => {
    // "No worktrees" and "git would not answer" are different claims, and the second one is
    // the one an operator has to act on.
    core((cmd, args) => {
      if (cmd === "worktree_list" && args.repo === "svc")
        throw new Error("purlis will not run git through a symlink");
      return ORDINARY(cmd, args);
    });

    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));

    await waitFor(() => expect(result.current.piecesRefused.svc).toMatch(/symlink/));
    expect(result.current.pieces.svc).toBeUndefined();
  });

  it("throws away a listing that arrives for a workspace no longer focused", async () => {
    // The asks are re-made on every focus change and the answers race. A piece of beta drawn
    // under alpha's clone is the app pointing the next chat at the wrong directory.
    let held: ((value: unknown) => void) | undefined;
    core((cmd, args) => {
      if (cmd === "workspace_panels")
        return { ...PANELS, workspace: args.workspace, repos: ["svc"] };
      if (cmd === "workspace_repos")
        return { workspace: args.workspace, repos: [], cache_refused: null };
      if (cmd === "worktree_list" && args.workspace === "alpha")
        return new Promise((resolve) => (held = resolve));
      return [piece("beta-one")];
    });

    const { result, rerender } = renderHook(
      ({ workspace }: { workspace: string }) => useWorkspaceState(PLANE, workspace),
      { initialProps: { workspace: "alpha" } },
    );
    await waitFor(() => expect(result.current.panels?.workspace).toBe("alpha"));

    rerender({ workspace: "beta" });
    await waitFor(() => expect(result.current.panels?.workspace).toBe("beta"));
    // alpha's listing lands now, after the focus has moved.
    held?.([piece("alpha-one")]);

    await waitFor(() => expect(result.current.pieces.svc?.[0]?.piece).toBe("beta-one"));
    expect(result.current.pieces.svc?.map((one) => one.piece)).not.toContain("alpha-one");
  });

  it("reads the workspace again when the window says it changed it (charter-app#174)", async () => {
    // The explorer's rows can remove a worktree now, and the tree they removed it from is
    // drawn out of this record. Without a way to ask again, the row stayed on screen until
    // the operator focused another workspace and came back — which looks exactly like a
    // removal that silently failed.
    let pieces = [piece("one"), piece("two")];
    const { asked } = core((cmd, args) => {
      if (cmd === "worktree_list") return args.repo === "svc" ? pieces : [];
      return ORDINARY(cmd, args);
    });

    const { result, rerender } = renderHook(
      ({ again }: { again: number }) => useWorkspaceState(PLANE, "alpha", again),
      { initialProps: { again: 0 } },
    );
    await waitFor(() => expect(result.current.pieces.svc).toHaveLength(2));

    // `one` is removed, and the window says so with the counter.
    pieces = [piece("two")];
    rerender({ again: 1 });

    await waitFor(() => expect(result.current.pieces.svc?.map((p) => p.piece)).toEqual(["two"]));
    // Everything is asked again, not only the listing: removing a piece also changes what
    // `git status` says about the clone it was cut from, which the bottom bar draws.
    expect(asked.filter((one) => one.cmd === "workspace_repos")).toHaveLength(2);
  });

  it("does not ask again for a counter that has not moved", async () => {
    // A counter in a dependency array is only as good as its stillness: one that changed per
    // render would be a `git worktree list` per clone per keystroke.
    const { asked } = core(ORDINARY);

    const { result, rerender } = renderHook(() => useWorkspaceState(PLANE, "alpha", 3));

    await waitFor(() => expect(result.current.pieces.svc).toHaveLength(2));
    rerender();
    rerender();

    expect(asked.filter((one) => one.cmd === "worktree_list")).toHaveLength(2);
    expect(asked.filter((one) => one.cmd === "workspace_panels")).toHaveLength(1);
  });

  it("asks nothing at all when no workspace is focused", async () => {
    const { asked } = core(ORDINARY);

    const { result } = renderHook(() => useWorkspaceState(PLANE, undefined));

    await waitFor(() => expect(result.current.panels).toBeUndefined());
    expect(asked).toEqual([]);
  });

  it("reads nothing again for a change in another workspace", async () => {
    const { asked } = core(ORDINARY);
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));
    await waitFor(() => expect(result.current.pieces.tool).toEqual([]));
    const before = asked.length;

    await written("beta");
    await settle();

    expect(asked.slice(before)).toEqual([]);
  });

  it("keeps what an answer says again, so a reader of it is not drawn again", async () => {
    // #1160: the core answers the whole `Panels` for every memory written; when what a reader
    // draws said the same as before, the reader must see the same object.
    let memoryRows = 1;
    const { asked } = core((cmd, args) =>
      cmd === "workspace_panels"
        ? {
            ...PANELS,
            repos: [...PANELS.repos],
            contributed: [{ key: "charter/memory", title: `Memory ${memoryRows}` }],
          }
        : ORDINARY(cmd, args),
    );
    const { result } = renderHook(() => useWorkspaceState(PLANE, "alpha"));
    await waitFor(() => expect(result.current.pieces.tool).toEqual([]));
    const first = result.current;

    // The same answer again: nothing moved, so nothing is new.
    await written("alpha");
    await waitFor(() =>
      expect(asked.filter((one) => one.cmd === "workspace_panels")).toHaveLength(2),
    );
    await settle();
    expect(result.current).toBe(first);

    // A memory more: the panels move, and only the part that said something new.
    memoryRows = 2;
    await written("alpha");
    await waitFor(() => expect(result.current.panels?.contributed[0]?.title).toBe("Memory 2"));
    expect(result.current.panels).not.toBe(first.panels);
    expect(result.current.panels?.repos).toBe(first.panels?.repos);
    expect(result.current.panels?.todos).toBe(first.panels?.todos);
    expect(result.current.pieces).toBe(first.pieces);
    expect(result.current.repos).toBe(first.repos);
  });

  it("draws nothing of the last workspace under the next one, while the next is read", async () => {
    let hold: ((value: unknown) => void) | undefined;
    core((cmd, args) => {
      if (cmd === "workspace_panels" && args.workspace === "beta")
        return new Promise((resolve) => (hold = resolve));
      return ORDINARY(cmd, args);
    });
    const { result, rerender } = renderHook(
      ({ workspace }: { workspace: string }) => useWorkspaceState(PLANE, workspace),
      { initialProps: { workspace: "alpha" } },
    );
    await waitFor(() => expect(result.current.panels?.workspace).toBe("alpha"));

    rerender({ workspace: "beta" });

    expect(result.current.panels).toBeUndefined();
    expect(result.current.pieces).toEqual({});
    expect(result.current.reading).toBe(true);
    hold?.({ ...PANELS, workspace: "beta", repos: [] });
    await waitFor(() => expect(result.current.panels?.workspace).toBe("beta"));
  });
});
