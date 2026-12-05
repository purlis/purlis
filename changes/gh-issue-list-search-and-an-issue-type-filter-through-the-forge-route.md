### Fixed

- **`gh issue list --search` and an issue list filtered by type work in a chat on the forge
  route.** gh 2.106 puts the words of `--search` in a group, `( is:open ) repo:owner/name`, and
  the route refused every search with a parenthesis in it as another repo's. A group is read now
  when each parenthesis is a term of its own and the `repo:` that names the chat's repo stands
  outside it. A group around the `repo:`, one left open, or one with `OR`, `NOT`, `org:` or
  another repo in it is still refused. `GET` of the chat's own issue list with `?type=` is
  answered. Code search stays off (#8081, #8399).
