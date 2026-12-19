### Fixed

- **A commit, a push or a dispatch call waits for a full app.** Under heavy load every place on
  the app's chat channel can be taken for a moment. A command turned away now asks again for up
  to ten seconds instead of failing at once (#8558).
