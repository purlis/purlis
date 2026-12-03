### Changed

- **A chat's `gh pr edit` is held to what the REST edit takes.** On the chat's own repo, the
  forge route carries GraphQL's `updatePullRequest` with a title, body, base, state (open or
  closed), `maintainerCanModify` and a milestone of the same repo, as `PATCH pulls/N` takes them.
  Anything else in it is refused, and the refusal names the REST way. `--add-label` and
  `--add-assignee` are now refused by name, not as an unknown mutation: labels by id (add them by
  name through `issues/N/labels`), assignees because no route of a chat's sets them (#8677).
