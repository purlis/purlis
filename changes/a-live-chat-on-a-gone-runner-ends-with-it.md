### Fixed

- **A chat still running on a runner that finished draining ends with that runner.** When a branch
  fetch found the runner gone, a chat still running there could end as if its program had simply
  stopped, and a task on it said it ended without a report and offered Reopen. It now ends as
  Runner gone, once, like the chats already lost there.
