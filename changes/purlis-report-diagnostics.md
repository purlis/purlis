### Added

- **`purlis report diagnostics` writes a file you can attach to a report.** It holds the last 7
  days of remote start steps from purlis's log, each pool's standing with what its last check
  found, the link's tries, and the versions of purlis, its session protocol and its link
  protocol. It holds no host, user, path or key: a pool is named by its own name, and a check's
  finding by its cause word. purlis sends it nowhere. A chat may run it. `--out` names the file
  or the folder to write it in, and it never writes over a file already there.
- **`purlis pool status` says what the window's last check of a pool's machine found**, as a
  cause word or `passed`.
