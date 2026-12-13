### Removed

- **GitLab access no longer sets a token up for a chat, anywhere.** Chats reach GitLab through
  your sign-in (Settings › Accounts), so the setup is gone from the core, the window and the
  command line. `purlis gitlab access` lists your project's GitLab hosts, and
  `purlis gitlab access <host> --remove`, like Settings › GitLab access, takes away a token an
  older purlis kept in a persona's vault. Its `--persona`, `--stdin` and `--from-file` options are
  gone. A chat's `glab` with no route says to sign in, and never names the old setup (G8 of #7133).
