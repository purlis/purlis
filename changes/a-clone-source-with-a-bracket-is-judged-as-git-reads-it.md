### Security

- **`git clone` of a source with square brackets is checked against what git really clones**
  (#9179). A `file://` URL with a bracketed host is read from where git starts the path, and a
  plain path holding `@[…]`, which git reads as a host name, no longer starts. A repository that
  keeps its refs in another git directory is now checked too.

### Fixed

- **Fewer folders are refused as unreadable before a `git clone`** (#9179). A link to a
  `gitdir:` file, a `gitdir:` file ending in blank lines, and a `.git` folder that git itself
  passes over are read as git reads them, and a bundle file is looked for only where git looks.
