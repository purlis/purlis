# Skip and Continue keep what was settled, 2027-01-02

Amends
[ADR 0051](../0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md) and its
note of [2026-12-28](2026-12-28-a-line-that-holds-a-merge-is-merged-and-what-was-settled-is-kept.md),
for #10581. Where a save made here changed the lines the person had settled, the resolve folder
made again has what they settled on one side and that save on the other. Neither side is the
remote's.

- **Skip is refused on such a folder.** Skip drops this machine's side, which here is the save made
  since the person settled. Continue keeps both, and Abort drops what was settled and leaves the
  project as it is.
- **Continue commits such a folder even where what is settled brings nothing new**, so the merge of
  the two is recorded and the same files are not asked for again.
- **The window calls that side what the person settled**, not the remote's.
