### Fixed

- **purlis waits for a slow cluster's runner.** The longest wait for a cluster runner is now 20
  minutes instead of 5, for new chats, woken runners and dispatches as well as for adding a pool,
  and time the cluster spends adding a machine or downloading the runner
  image isn't counted, up to an hour in all. One failed read of the cluster no longer ends the
  wait: purlis asks again, and says the last error if the wait runs out. Removing a pool that is
  still being added says so at once.
