### Fixed

- **A task left waiting on a background command of its own no longer sits unnoticed.** Claude
  Code wakes a chat when its background command ends, and purlis can't see that end. When the
  wake doesn't come, the task stayed "waiting on its own work" for up to an hour, and its asking
  chat couldn't tell. Now, after 10 minutes with no activity from the task and no new output from
  its command, its status reads "stalled: no activity for N min". The chat that dispatched it
  gets a note saying so, and a tell wakes the task (#8623).
