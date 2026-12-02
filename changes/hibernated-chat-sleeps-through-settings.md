### Fixed

- **A hibernated chat stays hibernated when its project's Claude Code settings change.** Only
  Resume, a message you type and a parent's tell wake a chat; it starts on the new settings
  when it wakes. A chat holding off hibernation for a line purlis typed that its harness never
  took is hibernated once the line's minute is up, even when nothing else happens in the app. A
  chat closed while purlis was still hibernating it, before its program ended, is logged as
  closed. Hibernate on a chat that is already hibernated shows its Hibernated band, not a
  refusal beside it (#8235).
