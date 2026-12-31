### Fixed

- **A held merge offers no Merge or Enqueue while a required check has failed.** The row names the
  check and says that a re-run or a fix brings the button back, which it does by itself once the
  check passes. A required check whose state purlis can't tell takes the button away too (#10798).
- A press of a held merge reads the base branch's rules once instead of twice, so it asks the forge
  for less (#10800). Where the forge is slow, the same press now waits up to 30 seconds for its
  reads, and the row says it is still reading (#10801).
