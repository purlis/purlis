### Security

- Near a vault path or a hook skip, a command line now has to be one the guard can read with
  confidence: plain words, simple quotes, `;` `&&` `||`, plain redirections whose target names no
  vault, and the quoted commit-message heredoc (`"$(cat <<'EOF'` … `EOF` … `)"`) as the value of
  `git commit -m`. Anything else
  there (a `$`, a backquote, a pipe, a glob, a brace, another heredoc, a reserved word, a shell or
  `eval` word, an assignment to `PATH`, `IFS` and the like) is refused, and the refusal names the
  construct, where it stands, and why the line was held. Before, each form the guard could not
  read needed a reader of its own, and every round of review found one more that let a vault
  read or a hook skip through.
- A line is held to it when it names a vault path written out, hidden behind what the shell
  decides (`.charter/v*`, `.charter/$d`) or split by a blank, in any case and through Unicode
  look-alikes; when it skips git's commit hooks with `-n` or `--no-verify` behind any prefix that
  hides git (`env`, `xargs`, `\git`, `/usr/bin/git`, `git.exe`, `git -C "a b"`, git's own
  `git-commit` binary); when a `git commit` line names a
  hooks directory (`: > .git/hooks/pre-commit && git commit -m x`); when it sets git's config, an
  alias or its hooks path (`git -c alias.x=…`, `git config alias.…`, `GIT_CONFIG_COUNT=…`).
  A git command line that names `commit` and then a hook skip (`-n`, or `--no-verify` in any
  abbreviation), or sets an alias that does, or a config key that moves the hooks or includes
  another file, is refused outright, wherever the words stand on its line and whatever runs git:
  no reading of the line decides it.
  `git cherry-pick`, `revert`, `merge`, `rebase` and `am` still make commits without the
  pre-commit hook, in any form: a gap ADR 0125 records.
