### Fixed

- **A build's log says how long it really waited for a build slot.** A build that gave up waiting
  and built on 2 cores always said it had waited 20 minutes, the limit, however long it had been.
  That line, and each one saying that a build waits, now gives the real time and says whether the
  limit was hit (#10684).
