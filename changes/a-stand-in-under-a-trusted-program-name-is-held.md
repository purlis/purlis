### Security

- **A stand-in under the name of a program the merge guard trusts no longer hides a merge.** The
  guard trusts a few programs never to run their words (`cat`, `grep`, `git log`,
  `purlis worktree commit`), so a `gh` among those words is a file or a search word. It now trusts
  such a name only when it is written bare, or as the absolute path the bare name resolves to, on
  a line that changes no `PATH` and plants no program. A function or an alias the line defines
  under one of those names, or under a wrapper such as `env` or `nohup`, is held.
