### Fixed

- **A chat started on an issue can open its pull request.** Start a chat on this now puts the
  issue's branch in a change of the same name, so Push in Changes opens the request with
  `Closes #n` in its description. Until now nothing in the window opened a request for that
  branch. A change you already made that holds the branch is used as it is.
