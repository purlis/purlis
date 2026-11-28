### Fixed

- **A remote start's step lines name the Start only for its own work** (#7927). A pool's
  runner that could not be reached named the Start on every retry of its link, after a Cancel
  too, so a sum per Start counted time after it was over: only the link's first try names it
  now, and only while the Start runs. A chat whose window linked to its host again before its
  pane first drew still names its Start on `view_first_frame`.
