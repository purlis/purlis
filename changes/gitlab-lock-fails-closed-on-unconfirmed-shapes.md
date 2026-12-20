### Changed

- **A GitLab lock no longer reads locked on a shape purlis has not seen GitLab answer.** A
  project in a group names its group's protected branch rules as unread, which you can accept.
  A wildcard rule covers a branch only within one part of its name (`release/*` covers
  `release/next`, not `release/v1/next`), while who it lets push still counts on a branch
  another rule covers. A list of rules ends where GitLab says it does, and
  one that does not say cannot be read (#9436).
