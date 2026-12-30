### Added

- **A stopped runner's build outputs are cleared for it.** A Docker pool's older runner, kept
  stopped for its chats' conversations, and a runner that suspended itself no longer keep their
  `target/` folders on the engine's disk: a short-lived container with no network clears them, by
  the rule a running runner follows. Conversations, sign-ins, branches and uncommitted files stay.
  Starting the runner stops the clearing first (#10754).
