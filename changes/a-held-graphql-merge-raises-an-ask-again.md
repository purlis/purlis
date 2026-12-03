### Fixed

- **A chat's held GraphQL merge or enqueue raises an Ask again.** The route never read the pull
  request's number from GitHub, so `gh pr merge` and `enqueuePullRequest` from a chat were refused
  with "Nobody was asked" and the person had nothing to press. Where the merge is held only because
  this machine has not accepted the project's policy, the chat is now told so (#8647).
