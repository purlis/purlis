# Amendment 2026-12-05: a held GraphQL merge pins its head

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.1 (a merge
is a held act). Refs #9070, #8685, #9023, #7543.

## What was wrong

A held REST merge had to name its `sha` (`is_exactly_the_act`), but a held GraphQL
`mergePullRequest` or `enqueuePullRequest`, and a GitLab `mergeRequestAccept`, was held whether
or not it named `expectedHeadOid` (GitLab: `sha`). The person's press pinned the head the Ask
showed them, so nothing merged a head nobody saw. But the head the chat reviewed was never
compared with the head the Ask showed: a push landing between the chat's review and the Ask meant
the person was asked about a head the chat had not reviewed, and nothing told them so. Under
`guards.merge` = `log` or `off`, an unpinned enqueue fell back to the hold and was asked the same
way, and the chat was never told to pin it (#9023).

## Decision

The person's ruling, 2026-12-05: **require the pin.**

- **A held GraphQL merge or enqueue must pin its head** (`ChatPolicy::held_graphql_merge`): one
  `expectedHeadOid` (GitLab: `sha`), a whole commit id, at the top level of the mutation's one
  `input`, read by the rule the merge routes already carry a merge by (`graphql::merges_unpinned`,
  `graphql::merge_pin`). One without it is refused, nobody is asked, and the chat is told how to
  add the pin (`graphql::unpinned_said`), told per act: `gh pr merge --match-head-commit <sha>`
  for a merge, and for an enqueue `gh api graphql` with `enqueuePullRequest`, its `pullRequestId`
  and `expectedHeadOid`, since on a merge-queue repo `gh pr merge` sends
  `enablePullRequestAutoMerge`, which is refused (#8766, #8678). This holds in every
  `guards.merge` mode: under `log` and `off` an unpinned merge already falls back to the hold.
- **The pin goes to the Ask, and stays on it** (`mergehold::Request::pin`, `mergehold::Waits::pin`).
  The app raises the Ask only while the forge says the request is at that head
  (`mergehold::asked`); where it is at another, a push landed after the chat named its pin,
  nobody is asked, and the chat is told both heads and to ask again pinned to the new one.
- **A pinned Ask whose head moves is retired, not raised again at the new head**
  (`Holds::refresh`, `Refreshed::Retired`, `Watched::Retired`). An unpinned Ask moves to the new
  head as before (Q242), but the chat reviewed the pinned head and not the new one, so a press,
  a re-read or the watch that finds a pinned Ask's head moved puts it away. The Chat log says
  `head_moved`, answered by the forge. The chat is told when it is held that a push puts the
  Ask away and that it then asks again pinned to the new head (`mergehold::handed_said`). So
  the head the person is shown, and the commit their Merge press lands, is the one the chat
  named.

## What stays as it was

- Nothing that was refused becomes carried or held: the rule only refuses more.
- Auto-merge, and a GitLab accept that sets a merge strategy, are still refused with their own
  reasons before the pin is read.
- A hook's held merge command (`gh pr merge 12` read from a Bash line) names no pin, and its line
  has no such field: it is asked at the head the forge gives, as before.
- A held REST merge still needs a non-empty `sha` and does not hand it to the Ask; carrying it
  there is the same change, left for its own pull request.
