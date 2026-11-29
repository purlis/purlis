### Fixed

- **Three guard refusals of harmless lines no longer stop a chat.** git's `read-tree` (without
  `-u`), `write-tree` and `commit-tree` are read as the commands they are wherever they stand on
  a line, so building a commit on a throwaway index no longer counts against the four
  working-tree moves a line may hold (#8076). A `gh api` field whose value starts with a literal
  `key=` and then puts the shell-filled part in double quotes (`-F body=@"$TMPDIR"/x.md`) is read
  as one word that is no flag (#8085). And `cd <path> && purlis worktree commit …`, with one
  literal path, is no longer refused as a commit beside another command (#8082).
