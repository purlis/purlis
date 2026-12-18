# Amendment 2026-12-18: a chat's push honours the forge's own branch protection

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D8 (what the
route lets a chat write) and D3h.8 (the names a push may never touch). Refs #9296.

## What was wrong

The route refused a push to the default branch, purlis's built-in names and prefixes, and the
project's committed `[risk] protected_branches`. It did not know the rules the person set on the
forge itself: GitHub rulesets and classic branch protection, GitLab protected branches. Those
were read only for the held-CI vouching and the Repo locks view, which shows a gap and refuses
nothing (#9465, #9672). A chat acts with the person's sign-in, and a person who
may bypass those rules (an admin) lets a chat's push past them too. A branch a forge pattern
covers then gets what the forge keeps for protected refs (protected variables and runners,
environments limited to protected branches).

## Decision

**Before a push makes or moves a branch, and before a write to a pull request's head, the route
asks the forge whether its own rules protect the branch** (`forge_protects_branch` on the forge
seam), with the run's own credential. One that a rule covers is refused (`ForgeProtected`), the
same as a branch purlis protects. Opening a pull request from such a branch moves nothing and is
not asked about.

- **GitHub, per branch.** `rules/branches/{branch}` gives the active rules of every ruleset that
  covers the name, made yet or not; GitHub applies the patterns (`~ALL`, fnmatch, exclusions),
  and purlis matches none itself. A rule that restricts who makes, updates or merges the branch
  counts (`creation`, `update`, `pull_request`, `required_status_checks`,
  `required_deployments`, `merge_queue`, `workflows`, `code_scanning`). Rules that only shape a write (deletion, force pushes,
  linear history, signatures, message patterns) do not: GitHub holds the chat to them as anyone,
  and a `~ALL` ruleset of them would otherwise keep every branch from every chat. Then classic
  protection, `branches/{branch}/protection`: any protection counts; `404 Branch not protected`
  and, for a name not made yet, `404 Branch not found` are none. GitHub answers a sign-in without
  admin access a plain `404 Not Found` or a `403` there, protected or not; then the branch's own
  `protected` (`branches/{branch}`, read access) answers instead. GitHub may set it for a ruleset
  of any kind too, so this refuses more than the admin read, never less.
- **GitLab, per project.** `protected_branches` lists the project's rules, inherited group rules
  included. Any rule whose name covers the branch counts, whoever it lets push: GitLab gives every
  protected branch the protected variables and runners. A name is matched as GitLab documents its
  wildcards, `*` for any run of characters, slashes included, and nothing else special: the
  matcher the held-CI read already uses. GitLab answers `401` or `403` there to a sign-in below
  Maintainer; that is not a failure (below).
- **Tags** need no read: a chat never pushes a tag (they are held for the person's press). A
  branch is never renamed through the route (the rename route is refused as administration).

**It fails closed.** A read that fails, an answer that is not the shape asked for, and a page of
rules that may have more behind it refuse the write (`ForgeRulesUnread`, which names the forge),
and the chat is told to try again or ask the person to push: on GitHub, that the rules may need a
repo admin's sign-in; on GitLab, a Maintainer's. Showing the gap as open in the lock view and
letting the push through was the other choice; it was not taken, because the push would already
have happened by the time anyone read the view.

**Except a GitLab sign-in that may not read the rules.** GitLab answers `401` or `403` on
`protected_branches` to a sign-in below Maintainer. Refusing on it would keep every Developer's
chat from pushing anything. So for a branch that exists, its own `protected` on
`repository/branches/{branch}` (which a Developer reads) answers, as GitLab computes it from
every rule; for a name not made yet, purlis's own list (the default branch, the built-in names,
the project's) decides, and the route marks the repo as one whose forge rules are unread. This
is safe: a sign-in that cannot read the rules is no Maintainer, so it cannot bypass them, and
GitLab enforces them on its server. The Repo locks view (Settings › Project) shows each repo's
lock as the person's sign-in reads it, not what a running chat's route met, so the mark is shown
in the doctor's `forge route` row. A `5xx`, a timeout, a rate limit and an answer of the
wrong shape still refuse.

**A refused head write says why.** update-branch, a rebase and a workflow dispatch on a head the
forge's rules keep are refused with `ForgeProtected` or `ForgeRulesUnread`, not as a head the
chat does not own.

**Kept briefly.** Each answer is kept for one minute per repo and branch in the run's memory, so
a branch pushed again within seconds does not ask twice, and a rule the person adds is seen within a
minute. A read that failed is not kept. Nothing is stored (Tier: none).

## What it cannot see

GitHub reads classic protection only by a branch that exists, and lists its patterns only to
admins, so a classic pattern does not stop a chat making a new name it covers (a ruleset does).
The branch is protected from its first update on. Who may bypass a rule is not read: a covered
branch is the person's whether or not they could push it themselves.
