### Added

- **A chat on its own fresh runner reaches GitHub and GitLab through your sign-in on the
  desktop.** Its `gh`, git and `glab` go through the same forge route a desktop chat's do, with
  the same recorded repos, pin, push gate and held acts, and none of your tokens reaches the
  runner. A chat the runner runs without the sandbox, one whose route cannot be made, and one on
  a runner older than 1.107 keep the token connections they had, as does a chat on a pool's
  shared runner for now. A project whose every repo is on a forge your administrator pinned is
  not started on a runner, with or without the sandbox.
