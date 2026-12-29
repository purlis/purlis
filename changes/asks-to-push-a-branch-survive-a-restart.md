### Fixed

- **An ask to let a chat push a branch survives a restart.** *Let this chat push it* went when you
  closed the project or quit purlis, and the chat went on waiting for a press nobody could make. The
  ask is now there when the project opens again, and so is your **Keep blocked**. If the chat that
  raised the ask is gone, the chat that gave it the work is told, or you get an update, and a chat
  that pushes the branch again is told its earlier ask was lost (#10507).
