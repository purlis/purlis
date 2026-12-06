### Changed

- **A chat that moves a branch through the forge's API is told what to do instead, case by case.**
  A `gh api` create, move or delete of a ref (`POST git/refs`, `PATCH` or `DELETE git/refs/heads/…`,
  or GraphQL's `createRef`, `updateRef`, `deleteRef` and `updateRefs`) is still refused. A branch
  create or move is pointed at `purlis worktree push`, or `git push` through its forge route; a
  delete is told to ask the person; a tag or release is the person's to make. GitHub's GraphQL
  `createCommitOnBranch`, GitLab's GraphQL `commitCreate` and GitLab's REST `repository/branches`
  writes are still refused and now carry the same pointer. GraphQL ref writes now count as
  `forge.no-action` under "Would have blocked" (they were counted as unknown mutations). A tag made
  by REST `POST git/refs` is still held for your press; that holds for REST only, GraphQL's
  `createRef` of a tag is refused (#9035, #9043).
