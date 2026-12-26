# Issue tracker: GitHub

Issues and specs for this repo live as GitHub issues. Use the `gh` CLI for all operations.

## Conventions

- **Create an issue**: `gh issue create --title "..." --body-file <file>`, or `--body-file -` with a quoted heredoc (`<<'BODY'`). purlis's guard refuses a body built with `$(…)`.
- **Read an issue**: `gh issue view <number> --comments`, filtering comments by `jq` and also fetching labels.
- **List issues**: `gh issue list --state open --json number,title,body,labels,comments --jq '[.[] | {number, title, body, labels: [.labels[].name], comments: [.comments[].body]}]'` with appropriate `--label` and `--state` filters.
- **Comment on an issue**: `gh issue comment <number> --body-file <file>`
- **Apply / remove labels**: `gh issue edit <number> --add-label "..."` / `--remove-label "..."`
- **Close**: `gh issue close <number> --comment "..."`

Infer the repo from `git remote -v`; `gh` does this automatically when run inside a clone.

## Every open issue has a milestone

The maintainer ruled on 2026-12-26 that no open issue goes without one, whatever its labels. Set the milestone when a skill files an issue (`gh issue create --milestone "<title>"`, `gh issue edit <number> --milestone "<title>"`). An issue filed with `needs-triage` gets one too, and keeps the label: the milestone says where the work would go, not that it is accepted, and triage may move it. An issue a person files without one, or a workflow writes (`bot-maintained`, a flaky-test ticket), gets one from the next backlog sync.

- **A fitting milestone exists:** use it. In order: the parent's or spec's milestone, then the milestone that holds the most open issues with the same `area:*` label. When two fit equally, ask the maintainer. With no one to ask, take the first and say so in a comment.
- **None fits:** set the closest existing milestone anyway, so the issue is never left without one. Then suggest the change: ask the maintainer when one is there, otherwise say it in a comment on the issue.
  - **Two or more issues share a theme, or there is a new spec:** suggest a new milestone named for their outcome, listing its issues. Only the maintainer creates one.
  - **A single issue:** the closest existing milestone is the answer. Don't create a milestone for one issue.
- **Closed issues too:** a milestone's progress counts its closed issues, so work closed without a milestone is never counted. An issue closed as completed keeps or gets the milestone it would have had while open, by the rules above. These two get no milestone added:
  - **Still labelled `needs-triage`**, because it was never triaged.
  - **Closed as not planned or as a duplicate**, because no work was done for it.

  A milestone that any closed issue already has stays as it is. It records a decision made at the time, and backfilling only adds milestones.

## Pull requests as a triage surface

**PRs as a request surface: no.** _(Set to `yes` if this repo treats external PRs as feature requests; `/triage` reads this flag.)_

When set to `yes`, PRs run through the same labels and states as issues, using the `gh pr` equivalents:

- **Read a PR**: `gh pr view <number> --comments` and `gh pr diff <number>` for the diff.
- **List external PRs for triage**: `gh pr list --state open --json number,title,body,labels,author,authorAssociation,comments` then keep only `authorAssociation` of `CONTRIBUTOR`, `FIRST_TIME_CONTRIBUTOR`, or `NONE` (drop `OWNER`/`MEMBER`/`COLLABORATOR`).
- **Comment / label / close**: `gh pr comment`, `gh pr edit --add-label`/`--remove-label`, `gh pr close`.

GitHub shares one number space across issues and PRs, so a bare `#42` may be either: resolve with `gh pr view 42` and fall back to `gh issue view 42`.

## When a skill says "publish to the issue tracker"

Create a GitHub issue.

## When a skill says "fetch the relevant ticket"

Run `gh issue view <number> --comments`.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue with **child** issues as tickets.

- **Map**: a single issue labelled `wayfinder:map`, holding the Notes / Decisions-so-far / Fog body. `gh issue create --label wayfinder:map`.
- **Child ticket**: an issue linked to the map as a GitHub sub-issue (`gh api` on the sub-issues endpoint). Where sub-issues aren't enabled, add the child to a task list in the map body and put `Part of #<map>` at the top of the child body. Labels: `wayfinder:<type>` (`research`/`prototype`/`grilling`/`task`). Once claimed, the ticket is assigned to the driving dev.
- **Blocking**: GitHub's **native issue dependencies**, the canonical, UI-visible representation. Add an edge with `gh api --method POST repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by -F issue_id=<blocker-db-id>`, where `<blocker-db-id>` is the blocker's numeric **database id** (`gh api repos/<owner>/<repo>/issues/<n> --jq .id`, _not_ the `#number` or `node_id`). GitHub reports `issue_dependencies_summary.blocked_by` (open blockers only, the live gate). Where dependencies aren't available, fall back to a `Blocked by: #<n>, #<n>` line at the top of the child body. A ticket is unblocked when every blocker is closed.
- **Frontier query**: list the map's open children (`gh issue list --state open`, scoped to the map's sub-issues / task list), drop any with an open blocker (`issue_dependencies_summary.blocked_by > 0`, or an open issue in the `Blocked by` line) or an assignee; first in map order wins.
- **Claim**: `gh issue edit <n> --add-assignee @me`, the session's first write.
- **Resolve**: `gh issue comment <n> --body "<answer>"`, then `gh issue close <n>`, then append a context pointer (gist + link) to the map's Decisions-so-far.

## Known quirks here

- **`gh pr edit` fails** on this repo with "Projects (classic) is being deprecated". Edit a PR body with REST instead: `gh api -X PATCH repos/purlis/purlis/pulls/<n> -F body=@<file>`.
