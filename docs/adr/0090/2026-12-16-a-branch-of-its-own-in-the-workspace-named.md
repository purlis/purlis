# Amended 2026-12-16: a branch of its own in the workspace named (#1472)

**The problem.** A dispatch could say another workspace or a worktree of its own, never both, and
a handoff read no `dispatch-isolation` at all. A persona that is meant to work on a branch of its
own wrote into the workspace's clone whenever its work was handed to it.

**What changes.**

- `--in workspace:<name>:worktree`, or `...:worktree:<repo>`, asks a task for a new branch of
  that workspace's clone. `--in workspace:<name>` alone means what it meant.
- A handoff, which still takes no `--in`, reads its persona's `dispatch-isolation: worktree` in
  the workspace it moves into. Where that workspace holds no one repo, the default gives way to
  the workspace's folder and the asking chat is told, as a task's default does.

**What stays.** A branch cut in another workspace is a crossing, held to the same limits and,
for a chat nobody is at, to the same standing grant as `workspace:<name>` (D-1453-16). purlis
merges nothing, and discarding the folder deletes no branch that holds work (ADR 0072 §4). A
handoff still owes no report.
