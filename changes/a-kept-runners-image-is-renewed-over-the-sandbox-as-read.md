### Fixed

- **A suspended kept runner is never brought to its pool's image over a change made since its
  Sandbox was read.** The cluster operator wrote a suspended kept runner's pod template (its
  images and limits) from the Sandbox as it last read it, so a write from an older read could
  replace what was written in between. The pod template is now written only over the Sandbox as
  it was read, and a write from an older read waits for the next pass, which reads the Sandbox as
  it is.
