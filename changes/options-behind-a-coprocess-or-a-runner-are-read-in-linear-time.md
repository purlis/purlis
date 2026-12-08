### Fixed

- **Many options behind a coprocess or a runner no longer stall the guards.** The same command
  #9240 fixed, a wrapper carrying many options with a substitution in each, still took the
  guards seconds to read when a coprocess or a runner that reads every word stood in front of
  it. Now they read it in time proportional to its length there too. One rare spelling of a
  runner's arguments was read differently by two parts of the guard, and they now agree
  (#9255).
