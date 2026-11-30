### Fixed

- **A report or dispatch that mentions a vault path in its text is no longer refused.**
  `purlis report bug --stdin <<'EOF' … EOF` and `purlis dispatch … <<'EOF' … EOF` read their text
  from stdin and run none of it, but the vault-read guard read that text as commands and refused
  the call when it named a path under the vaults folder. A quoted heredoc to these two commands
  is now text, as one to `cat` already was. A heredoc that expands, or whose text a shell or
  interpreter runs, is still checked (#8382).
- **python3 and other Xcode tools no longer print "couldn't create cache file" in a Claude Code
  chat.** xcrun ignores `TMPDIR` and keeps its cache in macOS's per-user temporary folder, which
  no chat may write, so every lookup missing from that cache failed to save and printed an error
  line. A Claude Code chat now keeps xcrun's cache in its own temporary folder (#8383).
