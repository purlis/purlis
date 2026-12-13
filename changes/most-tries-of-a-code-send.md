### Added

- **Most tries of a code send, per pool.** The Code group on the Pool page has a setting for how
  many times purlis sends a chat's code to the pool's runner when the link drops during a send,
  from 1 to 10, 3 by default. All the tries together, waits included, fit within Longest
  code send. Set it there or with
  `purlis pool code <pool> codeTries <n>`, and return it to its default with its Reset or
  `purlis pool code <pool> codeTries --reset`. `purlis pool code <pool> --reset` still returns
  all of a pool's code settings to their defaults. A chat can read the defaults but never changes
  the setting.
