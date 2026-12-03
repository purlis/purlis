### Fixed

- **A chat whose left-behind runner you removed says its conversation is gone.** After
  `purlis pool left-behind --remove`, a chat put back with that runner left behind no longer
  names the runner's home at the next launch. It reads as ended with its runner.
