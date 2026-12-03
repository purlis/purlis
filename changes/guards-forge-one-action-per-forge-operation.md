### Changed

- **A chat's forge writes are decided by your project's policy, one operation at a time.** Each
  write through a chat's forge route is now an operation of `guards.forge` (`issue.create`,
  `pull.update`, `comment.create`…), the same for GitHub and GitLab, and a rule in your project's
  `policy.cedar` can forbid one. A refused write names the rule that refused it. A pull request's
  update-branch or rebase is decided as `guards.git`'s `update` of its head. A write that is no
  operation is refused as before, and the shipped default lets through what it always did, except
  GitLab's `mergeRequestSetAssignees`, which is refused until assignee changes become an ask.
