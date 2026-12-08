### Fixed

- A long command that packs many substitutions into one `env -S` string or one option is checked
  quickly. Before, it could take seconds (#9204).
