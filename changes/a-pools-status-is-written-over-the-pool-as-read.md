### Fixed

- **A cluster Pool's status is never written over a change made since it was read.** The cluster
  operator wrote a Pool's status (its signing keys and its word for what it does) from the Pool as
  it last read it, so a write from an older read could replace what was written in between. A
  status is now written only over the Pool as it was read, and a write from an older read waits
  for the Pool as it is.
