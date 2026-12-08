### Fixed

- **A chat's `git` and `gh` go on when your forge sign-in's token expires.** purlis renews the
  token and sends the request once more. Before, the chat was told there was no sign-in for the
  repo (#8025).
