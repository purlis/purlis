### Fixed

- **A pool chat lost on an older session host is marked Runner gone when its runner goes.** An
  older host does not say which runner a chat ran on, so such a chat used to keep offering Resume
  until its whole pool was removed, and a task on it waited for a report that could not come. The
  window now uses the runner it recorded when the chat started.
