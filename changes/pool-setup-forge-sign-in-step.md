### Fixed

- **Pool setup's step 5 signs you in to your forge, and no longer offers a GitHub App that is
  refused.** The step, now Forge sign-in, says whether you are signed in to the forge your repos are
  on, as Settings › Accounts reads it, signs you in there in place, and is done once you are, so Try
  it can start a chat on the pool that has gh and git push. A setup saved with the step skipped
  stays skipped. Agent identity and GitLab access no longer offer a setup either: they show what
  was set up before, and remove it (#8244).
