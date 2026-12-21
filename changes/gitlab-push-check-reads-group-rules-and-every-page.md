### Security

- **A chat's push to a GitLab branch is checked against every rule that may protect it.** The
  forge route reads a project's protected branch rules to the last page GitLab names, so a
  host that serves fewer rules a page no longer hides a wildcard rule on a later page. Held acts
  read them the same way. In a project inside a group, a branch that none of the project's own
  rules covers is now judged by GitLab's own answer for that branch. A new branch name there is
  refused, because purlis cannot see whether a group rule covers it. This matches the lock,
  which already names the group's rules as unread (#10046).

### Changed

- **A GitLab lock names tags with a `/` in their name.** Purlis has not seen GitLab confirm
  that the `*` protected tag rule covers a tag such as `release/v1`, so the lock names that as
  a gap you can accept. Where `*` covers the tags, the people a narrower tag rule lets create
  tags now count too (#10046).
