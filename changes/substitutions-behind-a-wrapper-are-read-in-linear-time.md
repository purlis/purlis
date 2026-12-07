### Fixed

- A command with many substitutions in one word behind a wrapper such as `env`, behind
  `coproc`'s name or a descriptor, is checked in time proportional to its length.
