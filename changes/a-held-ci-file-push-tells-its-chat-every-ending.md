### Fixed

- **A chat is told how its held CI-file push ended, every time.** Pushed, failed, withdrawn because
  the branch is behind main (with the command that fixes it), put away with Don't, or left
  unanswered for 4 hours: the chat hears it on its next turn, and again when it next pushes. An
  approved push that fails says why. If it might work on a second try (a timeout, a server error, a
  rate limit, a missing CI-file sign-in), the Ask stays in Asks for you to press again. If the
  forge never confirmed that the branch moved, the chat is told to check the branch.
