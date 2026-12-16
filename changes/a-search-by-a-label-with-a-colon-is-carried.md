### Fixed

- **A chat can search by a label or a milestone that has a colon** (#7689), such as
  `gh pr list --label "type: bug"`, on its own repo. A quoted value that holds `repo:`, `org:` or
  another qualifier that says which repos is still refused, and the refusal now says so.
