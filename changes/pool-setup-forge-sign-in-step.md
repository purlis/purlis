### Fixed

- **Pool setup's step 5 signs you in to your forge, and no longer offers a GitHub App that is
  refused.** The step, now Forge sign-in, says whether you are signed in to the forge your repos are
  on, as Settings › Accounts reads it, signs you in there in place (with a token where the host has
  no application for a browser sign-in), and is done once you are. A setup saved with the step
  skipped stays skipped. A chat on a pool still uses its runner's token connection for gh and git
  push until pools can use your sign-in (#8244).

### Changed

- **Agent identity and GitLab access no longer offer a setup.** Your own sign-in replaces them,
  so these tabs only show what was set up before, and remove it. Inspecting no longer contacts GitHub
  (#8244).
