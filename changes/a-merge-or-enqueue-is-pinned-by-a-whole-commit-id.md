### Security

- **Under `guards.merge` = `log` or `off`, the forge route carries a merge or an enqueue only
  pinned to its head by a whole commit id.** A pin is now 40 or 64 hex digits, not any prefix of
  seven or more. A REST merge's `sha` must be a JSON string, and on GitHub the body must be JSON.
  The pin is read from the exact bytes the forge is sent. GraphQL's `enqueuePullRequest` now needs
  `expectedHeadOid`, as `mergePullRequest` does; without it the queue would merge whatever the
  head is when the pull request reaches the front. Anything else falls back to the hold (#8716).
