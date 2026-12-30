### Fixed

- **The window's two slowest reads answer sooner on a busy machine.** Checking which chats run on an
  older sandbox no longer searches the whole project for repositories unless a chat is behind, and
  the Inbox's alerts no longer run git for each repository every time they are read (#11020).
