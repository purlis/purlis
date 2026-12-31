### Fixed

- **Two windows no longer undo each other's preferences.** A text size, appearance,
  notification or other preference changed in one window used to come back to its old value as
  soon as another window changed any of its own. Each window now writes only what it changed, and
  every other window takes the change in at once.
