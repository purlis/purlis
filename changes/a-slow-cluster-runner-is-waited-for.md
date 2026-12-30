### Fixed

- **Adding a cluster pool waits for a slow cluster.** The longest wait for a cluster runner is now
  20 minutes instead of 5, and time the cluster spends adding a machine or downloading the runner
  image isn't counted, up to an hour in all. One failed read of the cluster no longer ends the
  wait: purlis asks again, and says the last error if the wait runs out.
