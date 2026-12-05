### Fixed

- **The git guards read every heredoc body line a shell may run in place.** Where such lines
  keep a line from splitting into commands, the plane-root guard and the sandboxed chat's two
  git guards read the rest without them, then each of them on its own, through one reading: a
  line ending in a backslash is joined to the next before any line is chosen, so a command split
  over two lines is read whole, each line is read as written and from inside a quote an earlier
  line may leave open, and a quote it leaves open is closed where it ends. A line that still
  does not split, or whose program is a variable, is refused where it may name git. The
  sandboxed chat's two git guards read a body line a shell may run whose program is a variable
  as git, as the release floor does, where the whole line splits too. A body that only a program in another language runs (`node <<'JS'`), or that a substitution
  captures where nothing says a shell reads it (`x=$(cat <<'EOF' … )`), is no longer read as a
  shell script, so everyday commit messages kept in a variable pass again.
