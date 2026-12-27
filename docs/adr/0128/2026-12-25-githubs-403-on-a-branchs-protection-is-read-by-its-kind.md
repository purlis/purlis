# Amendment 2026-12-25: GitHub's 403 on a branch's protection is read by its kind

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), as
[amended on 2026-12-18](2026-12-18-a-push-honours-the-forges-own-branch-protection.md) (a push
honours the forge's own branch protection). Refs #10421.

## What was wrong

That amendment takes any `403` on `branches/{branch}/protection` for a sign-in without admin
access, and lets the branch's own `protected` answer instead. GitHub also answers `403` for a spent
rate limit, an organization's single sign-on, its OAuth app restriction or IP allow list, and a
suspended account. None of those says who the sign-in is on the repo.

## Decision

**Only a `403` whose message says the protection is not this sign-in's to read falls back to the
branch's own `protected`**: "Resource not accessible by …", "Must have admin rights to …", and
"Upgrade to GitHub …", which a private repo on a plan with no branch protection gets. Any other
`403`, one with words purlis does not know, and one whose headers name a rate limit or a single
sign-on whatever its words, is a failed read, so the push is refused (`ForgeRulesUnread`).

The messages purlis accepts are listed, rather than those it refuses, so a kind of `403` GitHub adds
later fails closed until purlis knows it. The plain `404 Not Found` is read as before.
