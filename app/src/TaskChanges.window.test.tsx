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
import { emit } from "@tauri-apps/api/event";
import App from "./App";
import type {
  BranchMerge,
  FinishedTask,
  OpenChat,
  SharedFolder,
  TaskChanges,
  TaskFile,
} from "./bindings";
import { forgetThisLaunch } from "./regions";
import { stripNamed } from "./test-strips";
import { findResult } from "./actionResult.testkit";
import { aTabForEachChat } from "./laidOut.testkit";
import { PANE_NOTICES } from "./paneNoticesPref";
import { findTree, keysOn, rowNamed, rowsOf } from "./ui/tree/tree.testkit";

/**
 * **What a task changed, against the whole window** (#1511): Changes on a finished task's row
 * opens a tab with that task's files and no sibling's; a task on its own branch is offered
 * Merge and Discard there, each asked first; a merge the core refuses changes nothing and the
 * question says why; and two tasks of one chat in one folder are named on the asking chat's
 * pane.
 *
 * The core is a pretend one: it answers the task's changes, the merge question and the merge
 * as the real one would, and records what it was asked.
 */

vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => (
    <div data-testid="pane">session {session}</div>
  ),
}));

const render = (ui: React.ReactElement) => renderBare(<StrictMode>{ui}</StrictMode>);

const PLANE = "/home/dev/plane";
const ALPHA = `${PLANE}/workspaces/alpha`;

const STEWARD: OpenChat = {
  session: 4,
  name: "4",
  cwd: ALPHA,
  harness: "claude",
  in_front: true,
  resumed: null,
  fresh: null,
  profile: "claude",
  persona: "steward",
  unreported: null,
  card: null,
  guessed: null,
  pinned: false,
  label: null,
  from: null,
};

function finished(id: string, name: string, more: Partial<FinishedTask> = {}): FinishedTask {
  return {
    id,
    asker: 4,
    name,
    chat: null,
    chat_id: null,
    persona: "devops",
    how: "failed",
    outcome: "failed",
    folds: false,
    report: `${name}: see the branch.`,
    changed: null,
    ended: "2026-10-08T12:04:30+00:00",
    place: "alpha",
    branch: null,
    reopens: true,
    not_reopened: null,
    did_not_start: false,
    attempts: 0,
    waits: null,
    ...more,
  };
}

const BRANCH = "fix-the-queue-0000aaaa";
/** What the window says once a merge has answered: its tidy, after, decides the folder. */
const MERGED = `“${BRANCH}” is merged. purlis removes its folder if nothing is left in it.`;

/** A task that worked on its own branch, and one that worked beside it in the clone. */
const ON_ITS_BRANCH = finished("01K6OWN", "fix the queue", {
  branch: BRANCH,
  changed: "the queue's retry",
});
const BESIDE = finished("01K6SHARED", "tidy the docs");
/** A task whose folder was discarded and whose branch, merged, is still in the repo (#1472). */
const LEFT_BRANCH = "left-behind-0000bbbb";
const LEFT = finished("01K6LEFT", "left behind", { branch: LEFT_BRANCH });

function file(path: string, more: Partial<TaskFile> = {}): TaskFile {
  return { path, mark: "changed", from: null, uncommitted: false, also: [], ...more };
}

/** What the core says each task changed. The sibling's own file is never in the other's. */
const CHANGES: Record<string, TaskChanges> = {
  [ON_ITS_BRANCH.id]: {
    id: ON_ITS_BRANCH.id,
    task: ON_ITS_BRANCH.name,
    running: false,
    own: { repo: "api", branch: BRANCH, standing: "kept", acts: true, left: null },
    places: [
      {
        workspace: "alpha",
        repo: "api",
        piece: BRANCH,
        base: "main",
        files: [file("src/queue.rs"), file("src/retry.rs", { mark: "added" })],
        refused: [],
        more: 0,
        unread: null,
      },
    ],
    elsewhere: [],
    more: false,
    said: "the queue's retry",
    unknown: null,
  },
  [BESIDE.id]: {
    id: BESIDE.id,
    task: BESIDE.name,
    running: false,
    own: null,
    places: [
      {
        workspace: "alpha",
        repo: "api",
        piece: null,
        base: null,
        files: [file("docs/guide.md", { uncommitted: true, also: ["fix the queue"] })],
        refused: [],
        more: 0,
        unread: null,
      },
    ],
    elsewhere: [],
    more: false,
    said: null,
    unknown: null,
  },
};

/** What the core says of LEFT: no folder to compare, and its branch still in the repo. */
const LEFT_CHANGES: TaskChanges = {
  id: LEFT.id,
  task: LEFT.name,
  running: false,
  own: {
    repo: "api",
    branch: LEFT_BRANCH,
    standing: "discarded",
    acts: false,
    left: {
      tip: "b".repeat(40),
      base: "main",
      landed: "merged",
      ahead: 0,
      checked_out: false,
      deletable: true,
    },
  },
  places: [],
  elsewhere: [],
  more: false,
  said: null,
  unknown:
    "Its branch's folder was discarded, so there is no folder to compare. A branch that held a commit is still in the repo.",
};

const MERGE: BranchMerge = {
  task: ON_ITS_BRANCH.name,
  repo: "api",
  branch: BRANCH,
  into: "main",
  tip: "a".repeat(40),
  ahead: 2,
  behind: 0,
  uncommitted: [],
};

/** Git's refusal, as the core says it: the branch does not apply cleanly. */
const DOES_NOT_APPLY = `'${BRANCH}' does not fast-forward into main: main has moved on. Merge main into '${BRANCH}' where its conflicts belong, then merge again. Nothing was merged.`;

type Asked = { cmd: string; args: Record<string, unknown> };

function core({
  merge = MERGE,
  merged,
  sharing = [],
  left = LEFT_CHANGES,
  deleted,
  questions,
}: {
  merge?: BranchMerge;
  /** What each question answers, asked again. */
  questions?: () => BranchMerge;
  /** What the core says of LEFT. */
  left?: TaskChanges;
  /** The delete's refusal, or nothing for a delete that goes. */
  deleted?: string;
  /** The merge's refusal, or nothing for a merge that lands. */
  merged?: string;
  sharing?: SharedFolder[];
} = {}) {
  const asked: Asked[] = [];
  const chats = [STEWARD];
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      asked.push({ cmd, args: a });
      if (cmd === "plane_at_launch") return { plane: PLANE, from: PLANE, why: null };
      if (cmd === "opened_chats") return chats;
      // The layout stored gives the chat its tab on alpha (#4758), where its pane says things.
      if (cmd === "reopened_layout") return aTabForEachChat(chats, () => "alpha");
      if (cmd === "plane_sidebar")
        return {
          root: PLANE,
          personas: ["devops", "steward"],
          persona: "steward",
          unfiled: [],
          workspaces: [{ name: "alpha", path: ALPHA, vision: "", todos: [], chats: [...chats] }],
        };
      if (cmd === "chat_states") return [];
      if (cmd === "chats_that_would_not_start") return [];
      if (cmd === "running_sessions") return [];
      if (cmd === "stopping_chats") return [];
      if (cmd === "finished_tasks") return [ON_ITS_BRANCH, BESIDE, LEFT];
      if (cmd === "task_changes") return a.id === LEFT.id ? left : CHANGES[a.id as string];
      if (cmd === "task_branch_delete") {
        if (deleted !== undefined) throw new Error(deleted);
        return null;
      }
      if (cmd === "dispatch_worktree_loss")
        return {
          task: ON_ITS_BRANCH.name,
          repo: "api",
          branch: BRANCH,
          on: BRANCH,
          changes: ["src/queue.rs"],
          ignored: [],
          nested: [],
          seal: "seal",
          unmerged: 0,
        };
      if (cmd === "task_branch_merge_question") return questions?.() ?? merge;
      if (cmd === "task_branch_merge") {
        if (merged !== undefined) throw new Error(merged);
        return { branch: BRANCH };
      }
      if (cmd === "tasks_sharing_a_folder") return sharing;
      return null;
    },
    { shouldMockEvents: true },
  );
  return {
    asked: (cmd: string) => asked.filter((one) => one.cmd === cmd).map(({ args }) => args),
  };
}

/**
 * **The Chats tree, with steward 4's finished tasks drawn as its rows** (#3198): a done one is
 * under its "Finished (n)" row, which is opened as the person opens it, by →.
 */
async function theirs(): Promise<HTMLElement> {
  const tree = await findTree("Chats of this project");
  const fold = await waitFor(() => {
    const found = rowsOf(tree).find((row) => row.classList.contains("finished-count"));
    const alone = rowsOf(tree).some((row) => row.classList.contains("finished-task"));
    if (found === undefined && !alone) throw new Error("no finished row is drawn yet");
    return found;
  });
  if (fold !== undefined && fold.getAttribute("aria-expanded") === "false") {
    await keysOn(fold, "{ArrowRight}");
    await waitFor(() => expect(fold).toHaveAttribute("aria-expanded", "true"));
  }
  return tree;
}

/** Opens the Changes tab of `task` from its finished row, as the person does. */
async function openChangesOf(label: string) {
  const group = await theirs();
  await userEvent.click(within(group).getByRole("button", { name: label }));
  return screen.findByTestId("task-changes");
}

beforeEach(() => {
  globalThis.localStorage.clear();
  forgetThisLaunch();
});
afterEach(() => {
  cleanup();
  clearMocks();
  PANE_NOTICES.forget();
});

describe("what a task changed", () => {
  it("opens a task's changes from its row, with its own files and no sibling's", async () => {
    const said = core();
    render(<App />);

    const tab = await openChangesOf("Review changes of fix the queue");

    // Asked by the dispatch's id alone (StrictMode reads it twice): no path, no branch.
    const reads = said.asked("task_changes");
    expect(reads.length).toBeGreaterThan(0);
    for (const read of reads) expect(read).toEqual({ plane: PLANE, id: ON_ITS_BRANCH.id });
    const files = within(tab)
      .getAllByRole("row", { name: /\.(rs|md)$/ })
      .map((one) => one.getAttribute("aria-label"));
    expect(files).toEqual(["src/queue.rs", "src/retry.rs"]);
    expect(within(tab).queryByText("docs/guide.md")).toBeNull();
    expect(tab).toHaveTextContent(`It worked on its own branch, ${BRANCH} in api.`);
    // The task's own words, beside what purlis found.
    expect(tab).toHaveTextContent("What it says changed");
    // A tab of its own, named for the task.
    const strip = stripNamed("Tabs");
    expect(within(strip).getByText("Changes · fix the queue")).toBeInTheDocument();
  });

  it("reads the task's changes again when the core says its row changed", async () => {
    const said = core();
    render(<App />);
    await openChangesOf("Review changes of fix the queue");
    await waitFor(() => expect(said.asked("task_changes").length).toBeGreaterThan(0));
    const before = said.asked("task_changes").length;

    // A merge's tidy has ended, after the merge answered (#8021).
    await act(() =>
      emit("plane-changed", {
        plane: PLANE,
        changes: [{ kind: "chats", workspace: null, persona: null, path: "" }],
        answers: [{ answer: "sidebar" }],
      }),
    );

    await waitFor(() => expect(said.asked("task_changes").length).toBe(before + 1));
  });

  it("lists a shared-folder task's files and marks one a sibling named too", async () => {
    core();
    render(<App />);

    const tab = await openChangesOf("Changes of tidy the docs");

    expect(within(tab).getByRole("row", { name: "docs/guide.md" })).toBeInTheDocument();
    expect(tab).toHaveTextContent("also written by fix the queue");
    // What it cannot see is said, not left for the person to assume.
    expect(tab).toHaveTextContent(
      "Not listed: edits made by a shell command, changes it already committed",
    );
    expect(tab).toHaveTextContent("not committed");
    // Nothing to merge or discard: it had no branch of its own.
    expect(within(tab).queryByRole("button", { name: "Merge…" })).toBeNull();
    expect(within(tab).queryByRole("button", { name: "Discard branch…" })).toBeNull();
  });

  it("says a file of the task's may be missing where the shared folder is past git's cap", async () => {
    const was = CHANGES[BESIDE.id];
    CHANGES[BESIDE.id] = { ...was, places: [{ ...was.places[0], more: 12 }] };
    try {
      core();
      render(<App />);

      const tab = await openChangesOf("Changes of tidy the docs");

      expect(tab).toHaveTextContent(
        "git found 12 more changes in this folder than it lists, so a file this task wrote may be among them and not shown.",
      );
      expect(tab).not.toHaveTextContent("… and 12 more");
    } finally {
      CHANGES[BESIDE.id] = was;
    }
  });

  it("opens the same tab from the report's line about what changed", async () => {
    core();
    render(<App />);
    const group = await theirs();
    const row = rowNamed(group, "fix the queue");
    await userEvent.click(row);

    await userEvent.click(within(group).getByRole("button", { name: "Changed:" }));

    expect(await screen.findByTestId("task-changes")).toHaveTextContent("src/queue.rs");
  });

  it("asks before it merges, and a merge that does not apply cleanly says why in the question", async () => {
    const said = core({ merged: DOES_NOT_APPLY });
    render(<App />);
    const tab = await openChangesOf("Review changes of fix the queue");

    await userEvent.click(within(tab).getByRole("button", { name: "Merge…" }));
    const question = await screen.findByRole("alertdialog", { name: "Merge this task's branch?" });
    expect(question).toHaveTextContent(
      `This lands 2 commits of ${BRANCH}, which purlis cut for fix the queue, in main in api.`,
    );
    // Nothing is merged by asking.
    expect(said.asked("task_branch_merge")).toEqual([]);

    await userEvent.click(within(question).getByRole("button", { name: "Merge branch" }));

    await waitFor(() =>
      expect(within(question).getByRole("alert")).toHaveTextContent(DOES_NOT_APPLY),
    );
    // The answer handed back exactly what the person was shown.
    expect(said.asked("task_branch_merge")).toEqual([
      expect.objectContaining({ id: ON_ITS_BRANCH.id, seen: MERGE }),
    ]);
  });

  it("says why a merge would be refused and asks nothing, where the branch no longer fast-forwards", async () => {
    const said = core({ merge: { ...MERGE, behind: 3 } });
    render(<App />);
    const tab = await openChangesOf("Review changes of fix the queue");

    await userEvent.click(within(tab).getByRole("button", { name: "Merge…" }));

    expect(
      await within(tab).findByText(
        `main has 3 commits the task's branch does not have, so the branch no longer fast-forwards. Merge main into ${BRANCH} where its conflicts belong, then merge again.`,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(said.asked("task_branch_merge")).toEqual([]);
  });

  it("reads a task's question again after a refusal, and shows what would land now", async () => {
    let answers = 0;
    const said = core({
      merged: "What that branch would land has changed.",
      questions: () => (answers++ === 0 ? MERGE : { ...MERGE, tip: "f".repeat(40), ahead: 5 }),
    });
    render(<App />);
    const tab = await openChangesOf("Review changes of fix the queue");
    await userEvent.click(within(tab).getByRole("button", { name: "Merge…" }));
    const question = await screen.findByRole("alertdialog", { name: "Merge this task's branch?" });

    await userEvent.click(within(question).getByRole("button", { name: "Merge branch" }));

    expect(await within(question).findByRole("alert")).toHaveTextContent(
      "It has changed since you opened this.",
    );
    expect(question).toHaveTextContent("This lands 5 commits");
    await waitFor(() =>
      expect(within(question).getByRole("button", { name: "Cancel" })).toHaveFocus(),
    );
    expect(said.asked("task_branch_merge")).toHaveLength(1);
  });

  it("says what is left of a branch whose folder is gone, and deletes it only as shown (#1472)", async () => {
    const said = core();
    render(<App />);
    const tab = await openChangesOf("Review changes of left behind");

    expect(within(tab).getByTestId("task-changes-left")).toHaveTextContent(
      `The branch ${LEFT_BRANCH} is still in api, and main holds every commit of it. Deleting it loses nothing.`,
    );
    // Its folder is gone: nothing to merge or discard.
    expect(within(tab).queryByRole("button", { name: "Merge…" })).toBeNull();
    expect(within(tab).queryByRole("button", { name: "Discard branch…" })).toBeNull();

    await userEvent.click(within(tab).getByRole("button", { name: "Delete branch…" }));
    const question = await screen.findByRole("alertdialog", { name: "Delete this task's branch?" });
    await userEvent.click(within(question).getByRole("button", { name: "Delete branch" }));

    // By the dispatch's id and the commit it was shown at, and nothing else.
    await waitFor(() =>
      expect(said.asked("task_branch_delete")).toEqual([
        { plane: PLANE, id: LEFT.id, tip: "b".repeat(40) },
      ]),
    );
  });

  it("offers no delete of a branch that holds work, and says it stays", async () => {
    core({
      left: {
        ...LEFT_CHANGES,
        own: {
          repo: "api",
          branch: LEFT_BRANCH,
          standing: "discarded",
          acts: false,
          left: {
            tip: "c".repeat(40),
            base: "main",
            landed: "not-merged",
            ahead: 2,
            checked_out: false,
            deletable: false,
          },
        },
      },
    });
    render(<App />);
    const tab = await openChangesOf("Review changes of left behind");

    expect(within(tab).getByTestId("task-changes-left")).toHaveTextContent(
      `The branch ${LEFT_BRANCH} is still in api, holding 2 commits main does not have. git does not find it merged into the branch api is on, so it stays: merge it, or delete it with git, yourself.`,
    );
    expect(within(tab).queryByRole("button", { name: "Delete branch…" })).toBeNull();
  });

  /** Right-clicks the finished row of `name` and waits for its menu. */
  async function menuOfRow(name: string) {
    const group = await theirs();
    const row = group.querySelector(`[data-task-id="${name}"]`);
    if (row === null) throw new Error(`no finished row for ${name}`);
    fireEvent.contextMenu(row);
    return screen.findByRole("menu");
  }

  it("offers Merge… and Discard branch… on the finished row's menu, through the same asks (#1534)", async () => {
    const said = core();
    render(<App />);

    const menu = await menuOfRow(ON_ITS_BRANCH.id);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Merge…" }));

    // The Changes tab's own question, from what the core reads now.
    const question = await screen.findByRole("alertdialog", { name: "Merge this task's branch?" });
    expect(question).toHaveTextContent(
      `This lands 2 commits of ${BRANCH}, which purlis cut for fix the queue, in main in api.`,
    );
    expect(said.asked("task_branch_merge")).toEqual([]);
    await userEvent.click(within(question).getByRole("button", { name: "Merge branch" }));
    await waitFor(() =>
      expect(said.asked("task_branch_merge")).toEqual([
        expect.objectContaining({ id: ON_ITS_BRANCH.id, seen: MERGE }),
      ]),
    );
    expect(await findResult(MERGED)).toBeInTheDocument();
  });

  it("the merge answers without the folder's fate, and the tidy's end reads the tasks again", async () => {
    const said = core();
    render(<App />);
    const menu = await menuOfRow(ON_ITS_BRANCH.id);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Merge…" }));
    const question = await screen.findByRole("alertdialog", { name: "Merge this task's branch?" });

    await userEvent.click(within(question).getByRole("button", { name: "Merge branch" }));

    // Said at the press: merged, and what purlis does with the folder after, not what it did.
    expect(await findResult(MERGED)).toBeInTheDocument();
    expect(screen.queryByText(/its folder is removed|Its folder is kept/)).toBeNull();
    // The tasks the merge's own answer read again are read; then the tidy ends, and the core
    // says the rows changed (`Held::rows_changed`): the list is asked for once more.
    await waitFor(() => expect(said.asked("finished_tasks").length).toBeGreaterThan(0));
    const before = said.asked("finished_tasks").length;
    await act(() =>
      emit("plane-changed", {
        plane: PLANE,
        changes: [{ kind: "chats", workspace: null, persona: null, path: "" }],
        answers: [{ answer: "sidebar" }],
      }),
    );
    await waitFor(() => expect(said.asked("finished_tasks").length).toBe(before + 1));
  });

  it("asks before a finished row's Discard branch… discards anything", async () => {
    const said = core();
    render(<App />);

    const menu = await menuOfRow(ON_ITS_BRANCH.id);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Discard branch…" }));

    await waitFor(() =>
      expect(said.asked("dispatch_worktree_loss")).toEqual([
        { plane: PLANE, id: ON_ITS_BRANCH.id },
      ]),
    );
    const question = await screen.findByRole("alertdialog", {
      name: "Discard this branch's folder?",
    });
    expect(question).toHaveTextContent("src/queue.rs");
    expect(said.asked("dispatch_worktree_discard")).toEqual([]);
  });

  it("says why a finished row's merge would be refused, and asks nothing", async () => {
    const said = core({ merge: { ...MERGE, behind: 3 } });
    render(<App />);

    const menu = await menuOfRow(ON_ITS_BRANCH.id);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Merge…" }));

    expect(await findResult(/so the branch no longer fast-forwards/)).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(said.asked("task_branch_merge")).toEqual([]);
  });

  it("has no Merge or Discard on a task that had no branch of its own", async () => {
    core();
    render(<App />);
    const group = await theirs();
    const row = group.querySelector(`[data-task-id="${BESIDE.id}"]`);
    if (row === null) throw new Error("no finished row for tidy the docs");

    fireEvent.contextMenu(row);

    await new Promise((settle) => setTimeout(settle, 20));
    expect(screen.queryByRole("menuitem", { name: "Merge…" })).toBeNull();
  });

  it("names both tasks on the asking chat's pane when two work in one folder", async () => {
    core({
      sharing: [
        {
          folder: "workspaces/alpha",
          tasks: ["talk", "review"],
          says: "'talk' and 'review' both work in workspaces/alpha with no branch of their own. There are no file locks between tasks: a file two of them change cannot be told apart afterwards. To keep them apart, ask for one on a branch of its own.",
        },
      ],
    });
    // A note on the pane, folded into the bell while the band is minimised (#4754): read on the
    // band, expanded. Minimised, the band folds it in the commit that draws it (#3437).
    PANE_NOTICES.keep("expanded");
    render(<App />);

    const notice = await screen.findByRole("status", { name: "Tasks sharing workspaces/alpha" });

    expect(notice).toHaveTextContent("'talk' and 'review' both work in workspaces/alpha");
  });
});
