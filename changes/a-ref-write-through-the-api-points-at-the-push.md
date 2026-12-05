### Changed

- **A chat that moves a branch through the forge's API is told how to push it instead.** A
  `gh api` create, move or delete of a ref (`POST git/refs`, `PATCH` or `DELETE git/refs/heads/…`,
  or GraphQL's `createRef`, `updateRef`, `deleteRef` and `updateRefs`) is still refused, and the
  chat is now pointed at `purlis worktree push`, or `git push` through its forge route, rather than
  told only that purlis doesn't carry the request. A tag made that way is still held for your
  press (#9035).
