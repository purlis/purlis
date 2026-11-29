### Changed

- **Merge on a task answers as soon as the branch is merged.** purlis takes the task's folder
  away afterwards, if nothing is left in it, so the press no longer waits on git or the forge.
  The notice now reads "“<branch>” is merged. purlis removes its folder if nothing is left in
  it.", and the task's row says what became of the folder once that is done (#8021).
