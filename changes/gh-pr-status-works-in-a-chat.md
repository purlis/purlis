### Fixed

- **`gh pr status` works in a chat again.** The forge proxy refused what it asks, because it
  reads whether the pull request's base branch requires its checks to be up to date, a field of
  the branch's protection rule, and its checks' counts by state. The proxy now passes that one
  field, for the chat's own repo, and the counts. The rest of a protection rule stays out of a
  chat's reach (#9041).
