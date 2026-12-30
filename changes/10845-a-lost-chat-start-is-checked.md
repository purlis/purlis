### Fixed

- **A chat start that got no answer no longer blocks a pool's sign-ins for good.** When a pool's
  runner was too busy to answer in time, purlis counted the chat as run without its sandbox, and the
  pool could not sign in again until it was made again. purlis now asks the runner what the start did,
  and the pool works again if the runner shows within 10 minutes that the chat started in its
  sandbox, or not at all. Until then the pool stays blocked, and Settings and `purlis pool doctor`
  say what is being checked. Where a chat did run without the sandbox, they now name the chat and
  when, and the command exits 1 while a pool is blocked. Runners from before this version can't be asked, so update a pool to get this (#10845).
