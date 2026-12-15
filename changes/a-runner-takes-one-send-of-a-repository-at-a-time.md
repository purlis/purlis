### Changed

- **A pool's runner takes one send of a repository at a time** (#9352). When two chats start at
  once and send the same clone to a runner, the runner takes the second send after the first
  instead of writing the same repository at the same time.
