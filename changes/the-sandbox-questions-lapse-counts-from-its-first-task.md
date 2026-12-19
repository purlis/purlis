### Fixed

- **A chat can no longer keep the question about running its tasks without the sandbox up past
  its ten minutes.** Cancelling its waiting task and dispatching another used to start the clock
  again. The ten minutes now count from the question's first task, and a task that waits after
  that starts sandboxed.
