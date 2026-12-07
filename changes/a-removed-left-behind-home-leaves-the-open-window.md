### Fixed

- **An open window stops naming a left-behind runner's home once you remove it.** After
  `purlis pool left-behind --remove`, the chat's pane says it ended with its runner as soon as
  you come back to the window, rather than at the next launch (#8581).
- **A chat left behind keeps its runner's home where the record of runners left behind is
  missing**, rather than reading as ended for good, and is never taken for a new runner whose
  home has the same name (#8581).
