# Amendment 2026-12-26: merging further down is a pressed loosening

Amends [ADR 0125](../0125-blocks-are-off-by-default-and-opt-in-per-family.md) and its amendment of
2026-11-27 ([what the policy rules between
chats](2026-11-27-what-the-policy-rules-between-chats.md)), by the person's rulings of 2026-12-25
for the merge-lineage effort (#10500). The merge rule itself is ADR 0128's [amendment of the same
day](../0128/2026-12-26-a-chat-above-merges-its-lineages-vouched-heads.md).

**Not in force yet.** The key is parsed (#10502), a chat can't write it (#10506), and its Settings
row is built and hidden (#10505). Nothing acts on it until #10671. Of the tightenings,
#10651, #10657 and #10662 are in; #10660 and #10668 are not.

## Decision

**The widening is the person's press.** A top-level `[merge_lineage] reach = "any"` lets a chat
merge a request more than one step below it, and give a branch. One row in Settings › Project ›
Policy writes it, and it counts once it is committed and the person has pressed **Accept**, as any
loosening does. No template, no first-run step and no chat writes it.

**The tightenings need no press.** The vouch on every carried merge, the lineage condition on a
repository that keeps head branches, no `jump`, and the log line and Update for each carried merge
reach every project with the update. This departs from §3, under which a template turns a block on:
these only hold or refuse more.

**Reach.** The key is the project's, read on every route call. After Accept every chat of the
project has it from its next call, and a restart changes nothing. Neither a chat's start nor its
dispatch chain floors it. `guards.merge` keeps its own reach (2026-11-26), so a chat it holds stays
held. Taking the key out holds from the commit, and putting it back waits for Accept again.

## How it maps to the amendment of 2026-11-27

- **Floor item 5** (every act across chats is audited with both chat ids, in every mode) is met by
  the log line, which the route writes for every merge it carries, `off` included. A merge or a give
  whose line can't be written does not happen.
- **Floor item 6** (what one chat says of a commit covers only that commit) is the basis of the
  vouch. It counts at one commit, and any later push needs another.
- **"No agent's word is consent"** stands. The press is the consent. A vouch is a condition the app
  checks, and never settles an ask.
- **§3, permit-required.** Merging further down is such an ability. Until M75 names its actions, the
  key is its explicit permit. The change that names them moves an accepted key with them.
- **§5, the facts.** A head whose owner is below the merging chat is `context.owner = "task"`:
  "above" is that same line, read from the other end. purlis bounds it to one project, workspace and
  persona, and a fixed number of steps, where §5 says any depth.
- **§5, how ownership moves.** Giving a branch is a third way, beside a finished task's report and
  the person's press. A task waiting on its request has not finished, so it keeps its branch, its
  forge record and its folder claim until the wait ends.
- **§8, another lineage's request.** Its default outcome moves: on a repository that keeps head
  branches, such a merge was carried, and is now held. #7759's test moves with it.
- **§10, "a family turned down never makes purlis stricter".** Merges are now an exception: under
  `off` too, a carried merge needs a vouch and writes a log line.

## Tier

One key in the committed settings file (Plane) and one pair in `policy_accepted` (Machine,
device-bound), both in `docs/plane-format.md`.
