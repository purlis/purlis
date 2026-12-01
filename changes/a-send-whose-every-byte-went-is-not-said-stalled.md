### Fixed

- **A start whose code had all gone to the runner is no longer said to have stalled** while the
  link was slow to carry the end of the send. The window now waits for the end to go and for
  the runner's answer, within the send's time (#8501).
