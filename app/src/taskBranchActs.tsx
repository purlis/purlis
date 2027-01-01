// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { useRef, useState, type ReactNode } from "react";
import { ChatAsk } from "./ChatAsk";
import { Loss } from "./DispatchesTab";
import { commands, type BranchMerge, type PlaneId, type WorktreeLoss } from "./bindings";
import { discardSays } from "./dispatches";
import type { Cut } from "./actions";
import { mergeBlocked, mergeSays, stillOpenSays } from "./taskChanges";

/** What a press of Merge or Discard came to, said where it was pressed. */
export type BranchTold = { tone: "news" | "trouble"; says: string };

/**
 * **A task's Merge… and Discard…, asked first, wherever they are pressed** (#1511, #1534): the
 * task's Changes tab, the finished row's menu in the chats list and the Dispatches tab's row.
 * One set of asks, so each place asks the same question and the core is called the same way:
 *
 * - **Merge…** asks the core what a merge would do now (`task_branch_merge_question`). A merge
 *   it would refuse is said, and not asked about: the press would change nothing. Otherwise the
 *   question says what would happen, and the answer hands that back (`task_branch_merge`); the
 *   core does nothing where the branch holds anything else by then.
 * - **Discard…** asks the core what the folder holds (`dispatch_worktree_loss`), and the question
 *   names every path that would go; the answer hands that list back
 *   (`dispatch_worktree_discard`), and the core removes nothing where the folder holds other
 *   paths by then.
 *
 * - **Merge** on a branch folder's row (#11264) asks the same question
 *   (`worktree_merge_question`, `worktree_merge`), and warns where a chat is still open there.
 *
 * All are commands of the window alone: no chat reaches one. `told` hears what a press came
 * to (a merge done, or a refusal in the core's words); `changed` hears that the branch moved,
 * and `cloneMoved` that a branch folder's merge moved its clone.
 */
export function useTaskBranchActs({
  plane,
  told,
  changed,
  cloneMoved,
}: {
  plane: PlaneId;
  told: (said: BranchTold) => void;
  changed?: () => void;
  cloneMoved?: () => void;
}): {
  askToMerge: (id: string) => Promise<void>;
  /** Asks about merging the branch folder `cut`, with `open` the chats open in it. Answers why
   *  it cannot be asked, where it cannot, for the row that was pressed to say. */
  askToMergeFolder: (cut: Cut, open: readonly string[]) => Promise<string | undefined>;
  askToDiscard: (id: string) => Promise<void>;
  /** The question being asked, where one is: drawn by whoever holds the asks. */
  asking: ReactNode;
} {
  /** The merge being asked about, with the core's refusal of the last answer. */
  const [merging, setMerging] = useState<{
    of: { task: string } | { cut: Cut; warns?: string };
    merge: BranchMerge;
    trouble?: string;
    /** How many times it has been read again since it opened. */
    again?: number;
  }>();
  /** **The latest press on Merge** (#11264): an answer to an earlier one opens nothing. */
  const press = useRef(0);
  /** The discard being asked about, with the core's refusal of the last answer. */
  const [discarding, setDiscarding] = useState<{
    id: string;
    loss: WorktreeLoss;
    trouble?: string;
  }>();
  const [busy, setBusy] = useState(false);

  const readMerge = (of: NonNullable<typeof merging>["of"]) =>
    ("task" in of
      ? commands.taskBranchMergeQuestion(plane, of.task)
      : commands.worktreeMergeQuestion(plane, of.cut.workspace, of.cut.repo, of.cut.piece)
    ).catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
  const askToMerge = async (id: string) => {
    const mine = ++press.current;
    const answer = await readMerge({ task: id });
    if (mine !== press.current) return;
    if (answer.status === "error") return told({ tone: "trouble", says: answer.error });
    const blocked = mergeBlocked(answer.data);
    if (blocked !== undefined) return told({ tone: "trouble", says: blocked });
    setMerging({ of: { task: id }, merge: answer.data });
  };
  const askToMergeFolder = async (cut: Cut, open: readonly string[]) => {
    const mine = ++press.current;
    const answer = await readMerge({ cut });
    if (mine !== press.current) return undefined;
    if (answer.status === "error") return answer.error;
    const blocked = mergeBlocked(answer.data);
    if (blocked !== undefined) return blocked;
    setMerging({ of: { cut, warns: stillOpenSays(open) }, merge: answer.data });
    return undefined;
  };
  /** The yes, sent with what was shown: the refusal, or nothing once it has merged. */
  const answerMerge = async ({ of, merge: seen }: NonNullable<typeof merging>) => {
    const failed = (err: unknown) => ({ status: "error" as const, error: String(err) });
    if ("task" in of) {
      const answer = await commands.taskBranchMerge(plane, of.task, seen).catch(failed);
      if (answer.status === "error") return answer.error;
      // The folder is the tidy's, which runs after the merge has answered (#8021): its end
      // tells the window the rows changed, and the task's row then says what became of it.
      told({
        tone: "news",
        says: `“${answer.data.branch}” is merged. purlis removes its folder if nothing is left in it.`,
      });
      changed?.();
      return undefined;
    }
    const { workspace, repo, piece } = of.cut;
    const answer = await commands.worktreeMerge(plane, workspace, repo, piece, seen).catch(failed);
    if (answer.status === "error") return answer.error;
    const { branch, was, now } = answer.data;
    told({ tone: "news", says: `“${branch}” is merged: ${was} → ${now}` });
    cloneMoved?.();
    return undefined;
  };
  const merge = async () => {
    if (merging === undefined) return;
    setBusy(true);
    const refused = await answerMerge(merging);
    const next = refused === undefined ? undefined : await afterRefusal(merging, refused);
    setBusy(false);
    setMerging(next);
  };
  /**
   * **A refused yes reads the question again**: where what would land is no longer what was
   * shown, the question shows it, so a second yes is to what is seen. It never merges by itself.
   */
  const afterRefusal = async (asked: NonNullable<typeof merging>, refused: string) => {
    const read = await readMerge(asked.of);
    const same = { ...asked, trouble: refused };
    if (read.status === "error" || JSON.stringify(read.data) === JSON.stringify(asked.merge))
      return same;
    const blocked = mergeBlocked(read.data);
    if (blocked !== undefined) {
      told({ tone: "trouble", says: blocked });
      return undefined;
    }
    return {
      of: asked.of,
      merge: read.data,
      trouble: "It has changed since you opened this.",
      again: (asked.again ?? 0) + 1,
    };
  };
  const askToDiscard = async (id: string) => {
    const answer = await commands
      .dispatchWorktreeLoss(plane, id)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    if (answer.status === "error") return told({ tone: "trouble", says: answer.error });
    setDiscarding({ id, loss: answer.data });
  };
  const discard = async () => {
    if (discarding === undefined) return;
    setBusy(true);
    const answer = await commands
      .dispatchWorktreeDiscard(plane, discarding.id, discarding.loss)
      .catch((err: unknown) => ({ status: "error" as const, error: String(err) }));
    setBusy(false);
    if (answer.status === "error") return setDiscarding({ ...discarding, trouble: answer.error });
    setDiscarding(undefined);
    changed?.();
  };

  const asking = (
    <>
      {merging !== undefined && (
        <ChatAsk
          screen="change_review"
          title={"task" in merging.of ? "Merge this task's branch?" : "Merge this branch?"}
          says={mergeSays(merging.merge)}
          warns={"task" in merging.of ? undefined : merging.of.warns}
          answer="Merge branch"
          trouble={merging.trouble}
          reread={merging.again}
          busy={busy}
          onAnswer={() => void merge()}
          onCancel={() => setMerging(undefined)}
        />
      )}
      {discarding !== undefined && (
        <ChatAsk
          screen="change_review"
          title="Discard this branch's folder?"
          says={discardSays(discarding.loss)}
          answer="Discard folder"
          trouble={discarding.trouble}
          busy={busy}
          onAnswer={() => void discard()}
          onCancel={() => setDiscarding(undefined)}
        >
          <Loss loss={discarding.loss} />
        </ChatAsk>
      )}
    </>
  );
  return { askToMerge, askToMergeFolder, askToDiscard, asking };
}
