### Fixed

- **A persona's MCP server started with uv runs in a sandboxed chat again.** uv opens an empty
  `.git` file in its cache at every start, and the server's sandbox refused it in the server's
  own temp folder, so the server failed with "Operation not permitted" (#8670). purlis now lays
  that file before the server starts, as a link to `/dev/null` that the server cannot change.
  The server still may not write any `.git` of its own.
