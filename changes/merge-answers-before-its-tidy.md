### Changed

- **Merge on a task answers as soon as the branch is merged.** purlis takes the task's folder
  away afterwards, if nothing is left in it, so the press no longer waits on git or the forge.
  The notice now reads "“<branch>” is merged. purlis removes its folder if nothing is left in
  it.", and once that is done the task's row on the Dispatches tab says what became of the
  folder: removed, or kept and why, such as "it holds uncommitted changes" (#8021).
