### Fixed

- **A finish row's Allow next time follows a policy change.** When this machine's policy changed
  the scopes an Allow may keep, a chat waiting at a blocked turn kept offering the old ones until
  its own next turn ended. Its row now offers the new ones once any chat's turn next ends. A press
  was always checked against the policy, so an old offer was refused, never kept (#8066).
