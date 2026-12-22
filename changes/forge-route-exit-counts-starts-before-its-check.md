### Fixed

- **A chat that starts just as another chat's program ends keeps its forge route.** An ended
  chat's exit could be counted against a start that began while the exit was still being
  checked, and stop that chat's route if it was later given the same session number.
