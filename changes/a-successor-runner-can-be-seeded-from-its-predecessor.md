### Added

- **A repository can be seeded from one runner's home to its successor's.** The seed reads
  only a repository that is wholly its own, takes only its branches, checked as they cross,
  and follows no link at either end. It makes the repository in a folder beside its place and
  publishes it with one rename, so a repository already there, or one another seed is making,
  is left alone, and a seed that fails leaves nothing behind. Nothing calls it yet (#9358).
