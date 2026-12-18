# Amendment 2026-12-17: a push only behind the default branch's CI files asks nobody

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3 (which
pushes touch CI files). Refs #8377, #8400, #8401.

## What was wrong

A push's CI files are compared with the default branch's tip as the forge has it now. That rule
stays: a tip that carries an older workflow would run it. But a branch whose own commits touch no
CI file differs from that tip as soon as the default branch changes one. Such a push was held as
the branch's change, and for a branch already on the forge the person was asked to approve the
default branch's older workflow, or the chat was told it lacked a second sign-in. Neither was the
way on, which is merging the default branch.

## Decision

Where **every** CI file that would hold the push is at the tip as it is at
`git merge-base <tip> <default tip>`, only the default branch moved (`PushCheck::BehindDefault`).
The push is **refused, with no ask**, and the chat is told to run
`purlis worktree update --merge --base origin/<default>` and push again. The merge base is an
ancestor of the forge's own tip, so what it holds was on the default branch, whatever the chat
sent.

A protected branch the push merged still vouches for its CI files first (amendment of
2026-12-03): a branch cut from a protected integration branch that is itself behind goes on.

## Still held

- A CI file the branch itself changed, added or removed, with every other CI file of that push.
- A push whose merge base git cannot read.

No push goes on that did not before: one that was held for a press is refused until the merge.
