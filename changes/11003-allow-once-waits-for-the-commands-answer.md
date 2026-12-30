### Fixed

- **Allow once is used only by a command that is still waiting.** A command that stopped waiting
  for a vault secret at the very moment its run was starting could still use up your Allow once.
  purlis now asks the command whether it is still there first, and keeps the Allow for the retry if
  it isn't. If you take an Allow back while its run is being prepared, the command prints only the
  refusal, without first saying that it is starting (#11003).
