### Fixed

- **With the window closed, a task's held item reaches Needs you however its dispatcher's turn
  ends.** A task waiting on the chat that dispatched it is now released when that chat's turn
  ends on an API error or a clear, not only on a normal end. A chat waiting on background work
  of its own now reaches Needs you at its time limit while no window is open, and a refused
  commit reported as the window closes shows once.
