### Security

- A command line that names a vault path, or `--no-verify` or `-n` with `git commit`, is now
  refused unless every command in it names its program in plain text, with plain words in front
  of it. An expansion, a quote, a backslash, a brace, a glob, a process substitution or an array
  subscript there (`"$@" cat <vault>`, `env$a cat`, `{,} cat`, `a[$i]=1 cat`,
  `< <(true) cat`), or a vault path built from braces or globs (`.charter/{vaults,x}`,
  `.charter/vault*`), is refused as unreadable. Before, each such form needed a rule of its
  own, and each round of review found one more that let a vault read or a hook skip through.
  zsh's `repeat N` and `env -` are now read as the wrappers they are.
- A path counts as naming a vault wherever the shell, not the text, decides what follows the
  state folder: an expansion, a substitution, a brace, a glob that could match a vault, the
  fingerprint key or the vault links, read past any `.`, `..` or empty segment
  (`.charter/$d`, `.charter/./v*`, `.c*/v*`, `.purlis/f*.key`). Inside double quotes and a
  heredoc's body, `$'` and `$"` are now read as the letters they are there, and a heredoc's
  body that starts among an array's values is read as its body. Before, either could make the reader skip a command
  the shell runs. A line that ends inside a quote or a substitution is no longer let through
  as one the shell cannot run, because bash runs the lines before such an error.
- Inside a backquote, a `#` comment now ends at the closing backquote, as it does in the shell.
  A heredoc opened inside a backquote, or inside a `$(…)` that closes before its body, and a
  comment holding a `)` inside a `$(…)`, are refused as unreadable near a vault or a hook skip.
  Before, the reader took the next line for the heredoc's body or the comment, while bash and
  zsh ran it as a command (`` echo `cat <<E` `` followed by a vault read).
- Inside a backquote, a `'`, `$'` or `"` string that a backquote would end in bash is refused
  as unreadable near a vault or a hook skip. bash ends such a quote at the backquote, while the
  reader let it run on and took the vault read after it for quoted text
  (`` echo `echo '`; cat <vault>; echo `'` ``, and the same inside `$(( … ))`).
- Inside a backquote, a backslash before `\`, `$`, `` ` `` or `"` is refused as unreadable near
  a vault or a hook skip. The shell first turns `\\` into `\` there, so `\\'` is an escaped
  quote, while the reader took it for a backslash and an opening quote that hid the vault read
  after it (`` echo `: \\'; cat <vault>; : \\'` ``). A `\\` inside single quotes is read as
  before.

### Fixed

- `sudo chown $USER:staff f` and `time scp $HOST:tmp/x .` are no longer refused. A `:` after a
  plain `$NAME` counts as a zsh modifier only when its letter is one of zsh's and no word
  character follows it.
