### Fixed

- **A start whose code reached the runner whole is no longer said to have stalled.** When every
  byte had gone but the link was slow to confirm the end of the send, the window said the send
  stalled while the runner took the code. It now waits for the runner's answer (#8501).
