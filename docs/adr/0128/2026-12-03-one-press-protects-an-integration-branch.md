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

**The press makes the ruleset the vouch checks for.** `purlis_core::forge::protect` holds both
sides: `github_rules_vouch` (what `HeldForge::protected_tips` reads of each branch) and
`github_ruleset`, the ruleset the press sends to `POST repos/<o>/<r>/rulesets`: active, on
branches, the exact ref `refs/heads/<branch>` as its one target, a `pull_request` rule and a
`creation` rule, and **no bypass list**. A test holds that the body sent is one the vouch takes.

**Only the person's press makes one, with their own sign-in.** A ruleset is what lets a chat's
push skip the CI-file hold, so a chat that could write one could grant itself the exemption. The
press (`protect_held_branch`) and Settings' list and Remove (`protected_branches`,
`unprotect_branch`) are the window's alone (`WINDOW_ONLY`); the press names the ask, never a
branch. The forge proxy still refuses every ruleset write a chat sends (`RULESET`), the press's
own requests byte for byte included, and a test holds that.

**The ask then ends, telling the chat to push again** (`Answer::Protected`): nothing is pushed,
and the same push, sent again, is vouched for. The record of what the press made
(`forge-protected-branches.json`, Machine, device-bound) serves only Settings: the gate reads the
forge's rules at every push.
