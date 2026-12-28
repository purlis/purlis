### Fixed

- **A chat takes phone messages again after a hook that came late.** When the computer was busy, a
  chat could refuse them until you sent it another line there. purlis is more careful about when a
  chat's prompt counts as empty: after you interrupt a turn, wait a minute and send the chat a line
  on your computer before you write to it from your phone (#10601).
