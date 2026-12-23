### Fixed

- **A busy machine no longer costs a chat what purlis tells it.** The hook that runs with each
  prompt could wait on the app for longer than Claude Code allows, so chats showed "timed out after
  5s. Its output was discarded" and lost the reports and messages waiting for them. purlis's hooks
  now stop waiting in time and pass on what they have. The warning also named a variable by
  purlis's old name; it is `PURLIS_HOOK_BINARY` now (#10297).
