### Fixed

- **A chat that ended with its pool's runner no longer offers Resume.** Its ended band, its
  pane's menu and the palette offered Resume and Restart, though its conversation had gone with
  the runner, so pressing them resumed nothing or was refused. They are gone for such a chat, and
  for one whose pool was forgotten, and a restart asked all the same is refused. A chat put back
  ended with its runner at a launch now says so in its pane, instead of an empty terminal saying
  "session N is not running" (#8486).
