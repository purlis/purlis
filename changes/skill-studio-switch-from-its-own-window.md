### Fixed

- **A window showing another project can't turn a harness's skill on or off.** The Skill studio's
  switch is refused unless its window shows the project, as turning a project's own skill on or
  off is (#10286).
- **A Revoke that finds the grant gone records nothing.** Revoking a chat's use of a pool in
  Settings › Dispatch just as the chat closes no longer leaves a revoke in the event log that did
  not happen (#10286).
