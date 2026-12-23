# Amended 2026-12-23: a task on a branch that is there already

Issue #10313.

**The problem.** A dispatch cut a new branch or none. A task to finish a pull request had no way to
stand on that pull request's branch, on a runner or here.

**What changes.** A worktree's word takes a branch after `@`: `--in worktree@<branch>`,
`worktree:<repo>@<branch>`, and the same after `workspace:<name>:`. purlis fetches that branch from
`origin` and checks it out in a worktree of the task's own. The remote's default branch is recorded
as its base, so `purlis worktree update` brings the default in.

- **A word of the place, not a field of its own.** An app too old to know it refuses the word. A
  new field it would have ignored, and the task would have worked on a new branch, unsaid.
- **Refused, with nothing cut:** the remote's default branch, a branch the remote does not have, a
  branch checked out in another folder, and a local branch holding commits its remote does not. A
  local branch that is only behind is moved forward.

- **The folder is the task's, the branch is not.** The dispatch's record says the branch was there
  before (`place.worktree.there_before`). The folder is tidied and discarded as any task's is; the
  branch is never deleted with it, and purlis does not offer to merge it here: it lands by its pull
  request.
- **A pool's runner takes one task on a branch at a time.** Its folder for an earlier task may hold
  work nothing has fetched, so it is not moved or removed for a later one: that start is refused,
  saying which folder is in the way (#10328).

**What stays.** Naming a branch gives no permission to push it. The first push to a branch the chat
did not make is still the person's to allow (ADR 0128, amendment of 2026-11-23), nothing is pushed
with force, and purlis merges nothing.
