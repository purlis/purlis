### Fixed

- **A chat started on an issue can open its pull request.** Start a chat on this now puts the
  issue's branch in a change of the same name, so Push in Changes opens the request with
  `Closes #n` in its description. Until now nothing in the window opened a request for that
  branch. A change you already made that holds the branch is used as it is, and one of the
  same name that doesn't hold it is left alone: the start says so in the chat's pane instead of
  adding the branch to it. When the branch is deleted, the change the start made goes with it,
  and the removal says so, but only while it is exactly as the start wrote it and nothing
  landed it: a change you made, edited, landed or are landing is always kept.
- **The Work view shows a pushed branch's request at once.** Push now asks the forge about each
  branch it sent right away, so the card shows the request a first push opened without waiting
  for the next half-hourly read, and a branch pushed again keeps its open request's badge.
