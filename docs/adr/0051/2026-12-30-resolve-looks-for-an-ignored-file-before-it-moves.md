# Resolve looks for an ignored file before it moves, 2026-12-30

Amends
[ADR 0051](../0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md) and its
note of [2026-11-09](2026-11-09-resolve-runs-in-a-folder-off-to-the-side.md), for #10573. That note
leaves it to `reset --keep` to refuse where the move would write over a file. git refuses for a
file that is changed or untracked, and not for one it ignores.

- **Resolve, Continue and Skip look for such a file first**, with the look a save that brings
  commits in makes ([ADR 0141](../0141/2026-12-27-commits-come-in-up-to-the-first-that-changes-a-held-file.md)).
  Where there is one, purlis names it and moves nothing. An open resolve keeps its folder and what
  was settled, and Continue goes on once the file is moved or renamed.
