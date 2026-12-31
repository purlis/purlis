### Added

- **purlis tells you whether your cluster enforces network policies.** Once a cluster pool's runner
  is up, purlis checks it from there and shows the answer on Check the cluster, on the Pool step
  and on the pool's own row, with Check again. It only informs: the pool works the same either way.
  It needs this version of purlis's cluster operator and runner; with an older one, purlis says
  network policies weren't checked.
