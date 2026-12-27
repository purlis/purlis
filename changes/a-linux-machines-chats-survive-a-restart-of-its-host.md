### Changed

- **Chats on a Linux machine without Docker survive a restart of purlis's session host there.** If
  the host is restarted or crashes, your chats keep running, and purlis shows them again with what
  they wrote meanwhile. Stopping the host, removing the machine or shutting it down still ends them
  (#10269).
