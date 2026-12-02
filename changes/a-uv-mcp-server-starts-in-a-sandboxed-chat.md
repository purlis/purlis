### Fixed

- **A persona's MCP server started with uv runs in a sandboxed chat again.** uv writes an empty
  `.git` file at the top of each folder of its cache, and the server's sandbox refused it in the
  server's own temp folder, so the server failed with "Operation not permitted" at every start
  (#8670). That one file is now the server's to write there, and the folders above it stay where
  they are. Every other `.git`, a clone's among them, is held as before.
