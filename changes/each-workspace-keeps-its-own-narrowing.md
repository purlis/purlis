### Changed

- **Each workspace keeps its own narrowing, and a relaunch brings it back.** Narrowing Files to a
  branch folder or a repo's own folder now belongs to the workspace it was made in: going to
  another workspace and back finds it where you left it, and so does the next launch. Narrowing
  opens the sidebar on Files, from hidden or from another view, and a new narrowing replaces the
  last one. Picking the workspace itself widens again, without reading its files again. Picking a
  branch in the Explorer and the folder a new branch is cut into both narrow the same way. A
  copy of the project, a backup restore among them, keeps only the front workspace's narrowing.
