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

## An ended chat's names are freed (ruling of 2026-12-07, #9196)

The owning chat's route ends a record only when it reads an advertisement without the branch, and a
chat that pushes no more reads none. So **the app frees ended chats' names itself**. There is no
new press.

- **Ended** is a chat closed for good: the project's record of closed chats keeps it, and it is
  open neither in the record of open chats, in the project's window, nor with a live route. A chat
  that is only quiet, hibernated, or whose program ended with its tab still there is open. A record
  of chats that does not read ends no chat.
- **The forge is read with the app's own access**: the account the person chose for the repo, for
  a repo still confirmed for a clone of the project under the numeric id the record holds. Only a
  successful listing of the repo's refs that lacks the branch ends the record. A refusal, a time
  out, an answer that does not read, another repo at that path, or a full page of names without
  the branch ends nothing, and stops that sweep: a forge that refuses or limits is not asked
  again until the next one, which starts after the branch it stopped at.
- **When**: shortly after a chat closes for good, and after a launch has put the project's chats
  back. Each covers every ended chat of the project, asking about at most 40 branches, the next
  one carrying on where it stopped.
- **Only the app does it.** Nothing a chat sends starts it, and a live chat's records are never
  asked about.

## What the person sees

A live chat's names are held as above. An ended chat's name stays held while the forge lists its
branch, and until the next close or launch after it is gone. A chat that closed more than 30 days
before any of those, and so has no closed record left, keeps its names: the way out is the one
above, make the branch on the forge and answer the ask.

## Tier

No store is added.
