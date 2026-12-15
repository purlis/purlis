### Changed

- A pool's runner takes one send of a repository at a time. When two chats start at once and send the same clone to a runner, the second send now waits for the first one instead of writing the same repository at the same time.
