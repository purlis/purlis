### Fixed

- **A task can report while no purlis window is open.** Its report reaches the chat that asked, or
  waits for it, and the task's session record is written. Before, both were refused and the task was
  shown as having ended without a report (#2226).
