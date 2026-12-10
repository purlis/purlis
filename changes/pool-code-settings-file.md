### Security

- **A chat can neither read nor change a pool's code settings.** They are kept for each pool in a
  file of their own beside the pools, `pool-code.json`, that only you can read, and a pool's
  entry goes when the pool is removed. A setting that cannot be read falls back to its safe value
  and says so (#9342).
