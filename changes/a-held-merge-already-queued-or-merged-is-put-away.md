### Fixed

- **A held merge no longer waits in Asks after its pull request was queued or merged another
  way.** The watch now asks the forge whether the request is already in its merge queue or
  train, or already merged, at the head and into the base the ask names. If it is, the ask is
  put away and the chat's Chat log says why. A request moved to another base is asked again
  there, as one with a new head is (#9056). The watch never merges or queues anything itself.
  Works on GitHub and GitLab (#9038).
