### Changed

- **A chat's GraphQL merge or enqueue is asked only pinned to its head.** `gh pr merge`, an
  `enqueuePullRequest` and a GitLab `mergeRequestAccept` that purlis holds for your press must
  now name the head commit they merge (`expectedHeadOid`, or GitLab's `sha`; `gh pr merge
  --match-head-commit <sha>` pins a merge; an enqueue is sent with `gh api graphql`), as a held
  REST merge names its `sha`. One that names none is refused, and the chat is told how to add it.
  The Ask is raised only while the pull request is at that head, and a push after it puts the Ask
  away rather than asking about the new head, so your Merge press lands the commit the chat
  reviewed, never a push that came after it (#9070).
