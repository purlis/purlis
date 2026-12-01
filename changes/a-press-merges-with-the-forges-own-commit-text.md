### Fixed

- **A merge you press in Asks has the forge's own commit text again.** purlis wrote its own
  subject and message ("Merge request N of repo", "Merged in purlis on the person's press.")
  over the forge's, so GitLab's `Merge branch '<source>' into '<target>'` and `See merge request`
  lines, a project's merge and squash commit templates, and GitHub's repository default were
  lost, and CI that reads them failed. Now a press sends no commit text, for a merge commit or a
  squash, merged at once or through a merge queue or train, so the forge writes what its own
  Merge button would (#8559).
