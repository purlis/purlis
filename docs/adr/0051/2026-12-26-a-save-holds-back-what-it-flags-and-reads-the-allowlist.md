# Amended 2026-12-26: a save holds back what it flags, and reads the allowlist

By the operator, in
[ADR 0141](../0141-a-save-holds-back-what-looks-like-a-secret-and-saves-the-rest.md). It replaces
these parts of
[ADR 0051](../0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md):

- **"The secret scan still refuses."** A project save now holds back the flagged files and saves
  the rest. A workspace repo's save is unchanged.
- **"There is still no switch and no allowlist for the project's save."** There is still no
  switch. The save reads the commit scan's allowlist, as `HEAD` has it, and the open ruling on
  letting one finding through from the window is settled: *Not a secret*, by the person's press.
- **A file over 10 MiB is committed unscanned.** A new one is held back.
- **`purlis save --pull` with unsaved work leaves what came in where it is.** The person's now
  commits, brings the remote in, then pushes, and so does their Save button. A chat's save is
  unchanged.
- **An alert at once for a secret-scan refusal.** Only for a definite key format.

Until ADR 0141's tickets land, purlis does what ADR 0051 says.
