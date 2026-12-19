### Security

- **A persona can declare several tools for one program, each allowed on its own.** A tool's
  key is its name, and `program = "curl"` names the program it runs, so a read token and a write
  token go on two tools with their own Allows. Before, both sat on one tool, and every read was
  handed the write token too. Each name gets its own line in the Allow, shown as
  `sentry-read (runs curl)` in Settings › Sandbox, the Notice and the Allowed list, and its own
  caution. A chat runs it by its name, with that tool's values only. Two names for one program
  can't share a key of the same vault, and a pool's standing Allow for one name never covers
  another. A tool without `program` works as before.
