# A GitLab milestone is counted only while active, and among the first twenty

**2026-12-12, #9510's review.** This amends the 2026-11-11 amendment of ADR 0122
(`purlis.forge_milestones`).

A GitLab milestone carries no issue counts, so purlis asks each one's project issue statistics,
one call per milestone. Read with `state: all`, a project's milestones could cost three pages
plus one call for each of up to 300 milestones. The Work view's item cache reads that list too,
open and closed, so the cost was not only a page's.

- **Only the first 20 active milestones are counted** (`MILESTONE_COUNTS`), in GitLab's order.
  A read makes at most 3 + 20 calls on GitLab (`milestone_calls`), and 3 on GitHub, whose list
  carries the counts.
- **`open_issues` and `closed_issues` may be `null`.** That happens for a closed GitLab
  milestone, for one past the first 20 active ones, and for one whose own count failed. A failed
  count no longer fails the whole read. GitHub always answers both.
- **Group milestones stay out.** `include_ancestors` would list a group's milestones too, but
  purlis sets an issue's milestone by the project milestone's iid. A group milestone's iid is the
  group's, so it could not be set, and it could share a number with one of the project's.
