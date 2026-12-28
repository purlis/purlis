### Fixed

- **A chat start that got no answer no longer blocks a pool's sign-ins for good.** When a pool's
  runner was too busy to answer in time, purlis counted the chat as run without its sandbox, and the
  pool could not sign in again until it was made anew. purlis now asks the runner what the start did,
  and the pool works again once the runner shows that the chat started in its sandbox, or not at all.
  Until then the pool stays blocked, and Settings and `purlis pool doctor` say what is being checked.
  Where a chat did run without the sandbox, they now name the chat and when (#10845).
