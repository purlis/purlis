### Security

- The leak guard reads one more form of command near a project's vaults (ADR 0125, amended
  2026-12-16). It refuses some lines that ran before, a few ordinary ones among them, and says
  what to do instead. Reading a file after `eval "$(ssh-agent -s)"`, `fnm env` or `brew
  shellenv` is no longer refused, and a read refused because purlis lost track of where the
  shell stands now says so.
