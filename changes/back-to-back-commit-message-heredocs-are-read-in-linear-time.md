### Fixed

- **A long command of commit-message heredocs, one after another, is read instead of refused**
  (#8941). The guards read each close of the header's substitutions, so such a command is read
  in time proportional to its length rather than its square, and is no longer refused for
  running out of the hook's time.
