### Added

- **Chats on a Linux machine without Docker can push while your computer is off.** In Settings ›
  Pools, give the machine a GitHub fine-grained token or a GitLab project token for the open
  project. purlis checks it, sends it to the machine and keeps no copy. Every push is checked and
  scanned for secrets on the machine before it leaves. Merges and changes to CI files still ask you
  on your computer. Revoke stops pushes at once (#10267).
- **Your Claude and Codex sign-ins and vault values reach such a machine**, as they do your own
  Docker pool, until a chat runs there without the sandbox (#10267).
