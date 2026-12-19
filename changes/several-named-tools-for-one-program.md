### Security

- **A persona can declare several tools for one program, each with its own credential.** A
  tool's key is its name, and `program = "curl"` names the program it runs, so a read token and
  a write token go on two tools. Before, both sat on one tool, and every read was handed the
  write token too. Each name is its own line in the persona's Allow, and its own standing Allow
  on a pool. It shows as `sentry-read (runs curl)` in Settings › Sandbox, the Notice and the
  Allowed list, and has its own caution. The persona's Allow on the desktop still covers all of
  its hosts and tools at once. A chat runs a named tool by its name, with that tool's values
  only. Two names for one program can't share a key of the same vault, even where the program
  is spelled in another case or reached through a link, and a pool's standing Allow for one name
  never covers another. A tool without `program` works as before.
- **Pools on mixed versions:** a runner on a build from before this change refuses `program`,
  so a persona that declares a named tool runs none of its tools there until the runner is
  updated. Nothing runs that should not.
