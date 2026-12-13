### Changed

- **A quiet task whose background command is still running says so.** A task that has printed
  nothing for 20 minutes while waiting on a background command of its own was always noted as
  "the command may have ended without waking it". Where a process the task started still holds
  that command's output open, the notice now says the command is still running, naming its
  program where it is a common one (such as `cargo`), so the chat that asked need not wake it.
  purlis keeps looking: once the command lets go of its output without waking the task, the
  notice says it may have ended, as before, and a command still running two hours after the
  task was last heard from is noted again as possibly stuck. Where purlis cannot tell, the
  notice reads as before.
- **Each turn lists only the open tasks that changed.** A chat with open tasks was shown every
  one of them at every turn. Now its first turn after starting (or compacting) shows them all,
  and later turns show only the tasks whose state changed since the last, with how many others
  are as they were; `dispatch_list` still shows them all. A turn whose answer never reached the
  chat is told again at the next.
