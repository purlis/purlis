### Changed

- A chat that writes what looks like a secret into any file your project saves is now told at once,
  with the file, the line and what kind of value it is. This covered only memory and refs before.
  Adding a memory or a todo refuses a value that is certainly a secret, and warns on one that only
  looks like it. Both follow your project's `guards.credential` policy.
