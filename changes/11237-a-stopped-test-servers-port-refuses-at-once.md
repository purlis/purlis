### Fixed

- **A test server a chat stops on Linux is gone at once.** A chat that dialled the port of a test
  server it had just stopped could get a reset connection instead of a refused one, because its
  sandbox still held the server's socket for a moment (#11237).
