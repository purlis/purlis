# Amendment 2026-12-26: a branch on a runner follows its own approved push

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 (held acts).
Refs #10487, #8273, #8356.

## What was wrong

An approved CI-file push is published through the forge's API as one commit with the held tip's
files, never the tip itself. The app then brings the chat's branch to that commit (#8273), in the
project's clone **on the person's machine**. A chat on a pool's runner has its branch in the
runner's clone, so nothing moved, and every later push from it was refused as one that replaces
the branch's history.

## Decision

**The folder follows its own held push, where the folder is.** `purlis worktree push` notes, in the
project's state, each commit whose push waits on the person, the push the person's machine
made for the runner included. On the folder's next `push` or `update`, where the forge's tip has a noted commit's tree and only parents
in that commit's history (the rule the app's own follow has), the branch is put on it, with what was
committed since written again on top.

- **Equal files alone are not enough.** A chat could write another branch's files and land on its
  commit, and a folder standing there passes for that branch's holder (#8356). Only a commit whose
  push from this folder waited on the person is followed, never one that nobody was asked about.
- **A held tip is never rebased away.** While the push waits, a chat's `update` merges its base in, as
  for a branch already pushed (#8369).
- **Nothing is merged.** The files are the same, so each commit made on the held tip keeps its own, a merge stays a
  merge, and nothing can conflict. Each is signed again where the app holds a key.

## What it does not do

A push by plain `git push` through the chat's route is not noted, as purlis does not run it; nor is
one held before this version. A branch someone added to on the forge before the folder followed is
not followed: those commits are not the chat's (#8356).

## Not chosen

- **A command to the runner at the person's press.** It needs a new session protocol command, so a
  runner of an older version could not take it, and it fails while the runner is out of reach.
- **Letting such a push go over the forge's copy.** The branch is often the chat's by the person's
  Allow alone, which only ever adds to its history (#7841).
