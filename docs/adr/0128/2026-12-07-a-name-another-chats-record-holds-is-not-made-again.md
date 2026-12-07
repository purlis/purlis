# Amendment 2026-12-07: a branch name another chat's record holds is not made again

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 (what the
route lets a chat write). It serves ADR 0125, amended 2026-11-27, §5: ownership of a branch moves
only by hand-over or the person's press. Refs #7848 (item 3).

## What was wrong

A push that makes a branch was checked only against the forge's advertisement. Once a forge had
deleted a branch (after a merge, say), any chat of the repo could push the name again, and the
confirmed push became the standing line of `forge-created-branches.jsonl`: the owning chat's
record, and any Allow (fast-forward-only) marker, ended with no press of the person's. The
amendment of 2026-12-05 stopped a chat from causing that delete itself, not from taking the name
after someone else did.

## Decision

**The route does not send a push that makes a branch whose record is another chat's**
(`AnothersBranchName`). "Another chat's" is a standing line whose owner is neither this chat of
this project nor, by the lineage of the 2026-11-24 amendment, its ended direct child. A record
file that is there and does not read is another's. It is refused with no ask: the *Let this chat
push it* ask reads the branch's tip from the forge, and there is none.

The chat pushes under another name. Where it needs this one, the person makes the branch on the
forge, and the chat's push to it raises the ask.

## What the person sees

A record stands until the owning chat's own route reads an advertisement without the branch. So
the name of a merged and deleted branch can stay held after the chat that owned it has closed,
and a later chat, a resumed one included, is told to use another name.

## Tier

No store is added.
