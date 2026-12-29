### Fixed

- **A dialog's main button keeps the keyboard while it works.** Remove from workspace, Open,
  Send, Push and the other main buttons are unavailable while they run, but no longer disabled.
  When the action is refused, the keyboard stays where it was instead of falling back to the
  window, and Return or ⌘⏎ never presses a button that is still working (#9835).
