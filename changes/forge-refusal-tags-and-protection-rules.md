### Fixed

- When purlis refuses a chat's change to one of GitLab's package or container protection rules, it
  now says it is a rule over the repository, not a release or tag or an unknown request. A refused
  tag push or GraphQL release change also says that no setting can allow it.
