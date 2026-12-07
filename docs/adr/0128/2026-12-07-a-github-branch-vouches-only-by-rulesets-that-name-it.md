# Amendment 2026-12-07: a GitHub branch vouches only by rulesets that name it

Amends the amendment of 2026-12-03, "a merge into an integration branch is held only for its own CI
changes" (which GitHub branches vouch). Refs #8735.

## What was wrong

`rules/branches/<branch>` applies each ruleset's conditions, so it never gives a rule of a ruleset
that does not cover the branch. It does not say how the ruleset covers it. A `~ALL` or `release/*`
ruleset therefore counted the same as one naming the branch, which is broader than that
amendment's "a ruleset targeting it".

## Decision

A `pull_request`, `update` or `creation` rule counts only where its ruleset, read on the person's
credential at `repos/<owner>/<repo>/rulesets/<ruleset_id>` (which also gives an organization's or
an enterprise's), has `refs/heads/<branch>`, spelled out, in `conditions.ref_name.include` and not
in `exclude`. Both rules the branch needs, the one against a direct push and the one against its
creation, must come from such rulesets.

purlis matches no pattern of its own: which rulesets cover the branch stays GitHub's answer.
`~ALL`, `~DEFAULT_BRANCH` and `fnmatch` patterns are not the branch's name, so they count for
nothing. The default branch needs no exception, because its tip never vouches (only tips outside
its history do).

A rule with no `ruleset_id`, a ruleset the forge does not show, and one shown without both lists,
all count for nothing.

Classic branch protection is read as before: its REST answer does not say which pattern matched.

## What the person sets

A ruleset on an integration branch must **target the branch by its name** ("Include by pattern"
with the exact name). One that reaches it by a wider pattern no longer lets a merge of `main` into
it go on without the person.
