### Fixed

- **A report or dispatch that mentions a vault path in its text is no longer refused.**
  `purlis report bug --stdin <<'EOF' … EOF` and `purlis dispatch … <<'EOF' … EOF` read their text
  from stdin and run none of it, but the vault-read guard read that text as commands and refused
  the call when it named a path under the vaults folder. A quoted heredoc to these two commands
  is now text, as one to `cat` already was. A heredoc that expands, or whose text a shell or
  interpreter runs, is still checked (#8382).
