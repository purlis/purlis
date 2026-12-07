### Fixed

- **`gh pr merge` on a branch with a merge queue now tells the chat what to send instead.** There
  gh turns on auto-merge, which purlis refuses because it would merge any head pushed later. The
  chat used to be told only to "ask to enqueue it". Now it is told to send `enqueuePullRequest`
  through `gh api graphql`, pinned to the head with `expectedHeadOid`. purlis asks you to enqueue
  it in Asks, or sends it where `guards.merge` lets merges through (#8678).
