### Changed

- **A removal checks the folder once more before it goes, and keeps it at any doubt.** After a
  folder is marked, purlis locks git's record of it, writes down every file in it, and judges it
  again in place: a change, a new commit, a bisect, a git lock, another disk mounted inside it,
  or anything it cannot read keeps the folder where it is, with its reason in the Repos view
  ("Git is busy in this folder", "Another disk is mounted inside it"). A git lock left for more
  than ten minutes names the file to delete (Repos view A3b.1, #8157).
