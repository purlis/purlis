# Amendment 2026-12-06: a GraphQL id is carried only as the type its argument takes

Amends [ADR 0128](../0128-your-sign-in-brokered-one-approach-for-every-forge.md), D3e (the
GraphQL tables), and the amendment of 2026-11-28, "the route carries a chat's issue relations".
Issue #9100.

## What was wrong

The route tied every object id in a chat's mutation to the chat's own repos by asking the forge
which repo the node is in, but not what the node is. An issue or a milestone of the chat's own
repo given as a `pullRequestId` was carried, and the forge's answer to it was the chat's to read.
REST's issue relations (sub-issues and blocking links) asked the same question and took any node
of the chat's repo as one of its issues.

## The decision

- **A GraphQL id is carried only as the type its argument takes.** The lookup that places a node
  in a repo reads its `__typename` in the same answer, so each id is still read once. The id is
  tied to the chat's repo only when the node is in that repo **and** is a type the argument's key
  takes in that mutation (`graphql::takes`). Otherwise the mutation is refused as
  `GraphqlOtherRepo`, as an id of another repo is.
- **A key not in the table takes no node, so its id is refused.** The table is not a list of
  what to check: a key missing from it is one whose ids the route does not carry. `repositoryId`,
  `projectPath` and `fullPath` are not in it: they are tied by the repo's own ids and path,
  never by asking.
- **What each argument takes, on GitHub:**

  | Key | Mutations | Takes |
  | --- | --- | --- |
  | `pullRequestId` | every pull request mutation, `mergePullRequest`, `enqueuePullRequest`, auto-merge on and off | `PullRequest` |
  | `id` | `dequeuePullRequest` | `PullRequest` |
  | `issueId` | `closeIssue`, `reopenIssue` | `Issue` |
  | `duplicateIssueId` | `closeIssue` | `Issue` |
  | `parentIssueId` | `createIssue` | `Issue` |
  | `id` | `updateIssue` | `Issue` |
  | `id` | `updateIssueComment` | `IssueComment` |
  | `milestoneId` | `updatePullRequest`, `createIssue`, `updateIssue` | `Milestone` |
  | `pullRequestReviewId` | review comments and threads | `PullRequestReview` |
  | `pullRequestReviewThreadId`, `threadId` | thread replies, resolving and unresolving | `PullRequestReviewThread` |

  On GitLab, `milestoneId` takes a `Milestone`, `id` takes a `Note` in `updateNote` and a
  `Discussion` in `discussionToggleResolve`, and `discussionId` takes a `Discussion`. The app's lookup asks GitHub alone, so on GitLab these hold only where a
  resolver can answer.
- **The polymorphic ones** take either of two types: `subjectId` (`addComment`), `assignableId`
  and `labelableId` take an `Issue` or a `PullRequest`; GitLab's `noteableId` takes an `Issue` or
  a `MergeRequest`.
- **A head repository named by id is not in the table.** `createPullRequest`'s
  `headRepositoryId` is not one the route resolves, the chat's own repo included (#7526, #7544),
  so such a pull request is refused as before.
- **A REST relation joins issues.** A sub-issue or a blocking issue named by its numeric id is
  carried only when the forge places it in the chat's repo as an `Issue`; a pull request there is
  refused.
- The type is read wherever the id is given: in the document, as a variable, in a list, and in an
  object the input holds. The repo a refused mutation is about (`mutation_repo`, which names the
  repo a held act would land in) reads the ids by the same table.

## What is not changed

Which mutations are carried (`mutation_allowed`, `merge_mutation`) is not changed, nor how a
merge is held. An id the forge places in no repo, or a forge that could not be asked, is refused
as before.
