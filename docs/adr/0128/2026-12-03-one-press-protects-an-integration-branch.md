# Amendment 2026-12-03: one press protects an integration branch

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8.3, as amended
the same day ([a merge into an integration branch is held only for its own CI
changes](2026-12-03-a-merge-into-an-integration-branch-is-held-only-for-its-own-ci-changes.md)).
Refs #8747, #8736.

## What was wrong

Only a branch whose rules stop a direct push **and** its creation vouches for the CI files a merge
of it carries. The person had to make that ruleset by hand in GitHub's settings for each
integration branch, and asked why a manual step is needed at all.

## Decision

**When a CI-file push is held and it merged an integration branch whose rules do not vouch, its
ask offers Protect this branch.** The branch is the app's own reading, made when it held the push
(`Quarantine::integration_branch`): of the branches the forge advertises, other than the pushed
one, the one whose tip the push merged and the default branch lacks, and that no other such
branch's tip has in its history (`git merge-base --independent`). Where there is none, more than
one, or two names at one tip, nothing is offered. GitHub only; GitLab is a follow-up (#8794).

**The offer is the ask's, bound to its id.** The app reads it as it holds the push, and binds it to
the ask that push raises the first time the ask is read; it never changes after. A later push of
the same chat and repo makes its own ask, with its own offer, and never rewrites a row the person
sees. The window's press names the ask **and the branch its row shows**; the app protects the
branch bound to the ask, and refuses, doing nothing, where the two differ.

**Only a branch the route never saw is offered** (`createdbranches::ever_recorded`). A branch with
any line in the record of the branches chats made, of the repo's id or its path, is not: a chat's
push, a `gone` line, a line written before the project or repo id was a key, or one of a repo
made again at the path. A record that cannot be read offers nothing. A branch with no record at
all is the person's: m75-policy's case. The press reads both the record and the branch's rules
again, and refuses where a line has appeared since or the rules vouch now.

**The press makes the ruleset the vouch checks for.** `purlis_core::forge::protect` holds both
sides: `github_rules_vouch` (what `HeldForge::protected_tips` reads of each branch) and
`github_ruleset`, the ruleset the press sends to `POST repos/<o>/<r>/rulesets`: active, on
branches, the exact ref `refs/heads/<branch>` as its one target with nothing excluded (an empty
`exclude` list, sent because GitHub may refuse a ruleset without one), a `pull_request` rule, a
`creation` rule, and `deletion` and `non_fast_forward` rules so the branch cannot be deleted or
force-pushed either, and **no bypass list**. The `pull_request` rule's parameters are each sent, none
left to GitHub's defaults: no approval (`required_approving_review_count` 0), no stale-review
dismissal, no code-owner review, no last-push approval and no thread resolution required. A test
holds that the body sent is one the vouch takes.

**Only the person's press makes one, with their own sign-in.** A ruleset is what lets a chat's
push skip the CI-file hold, so a chat that could write one could grant itself the exemption. The
press (`protect_held_branch`) and Settings' list, Remove and Forget it here
(`protected_branches`, `unprotect_branch`, `forget_protected_branch`) are the window's alone
(`WINDOW_ONLY`); which branch the press protects is the app's reading, never the window's. The forge proxy still refuses every ruleset write a chat sends (`RULESET`), the press's
own requests byte for byte included, and a test holds that.

**The ask then ends, telling the chat to push again** (`Answer::Protected`): nothing is pushed,
and the same push, sent again, is vouched for. The record of what the press made
(`forge-protected-branches.json`, Machine, device-bound) serves only Settings: the gate reads the
forge's rules at every push. Where the ruleset is made but the record cannot keep it, the press
says so: the ruleset's id, its branch and repo, and the GitHub page where the person removes it,
since Settings will not list it.

**The offer fails closed on a long branch list.** Where the forge advertises more branches than
purlis reads (4096), no integration branch is named and nothing is offered: the one merged could
be among those left out.

**Remove never takes a 404 for a ruleset gone.** GitHub answers 404 for a ruleset it no longer
has and also for a sign-in that may not administer the repo, so a refused Remove, a 404 included,
keeps the entry and says why. **Forget it here**, offered on that row, is the person's separate
step: it removes the entry and sends nothing to the forge.
