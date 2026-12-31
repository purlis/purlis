# Amendment, 2026-12-25: a text whose lines cannot be placed

Amends [ADR 0124](../0124-who-judges-a-chat-and-how-much.md) §7 (the merge hold), and adds to
[the merge guard is a shell-text layer](2026-11-23-the-merge-guard-is-a-shell-text-layer.md).

A text that does not lex, and that holds a heredoc beside a comment or a line ending in
backslashes, is one whose lines the release floor could not place (#9810). It refused the text,
unattended, when the text might name a command it holds.

## Decision

- **Such a text is first read in order, as a shell reads it** (#10226): its comments end at their
  lines, and a heredoc's body is left out where it is certainly data. Where nothing in the text is
  in doubt, every line is placed, and the floor reads the text so placed. Most such texts are a
  script written through a heredoc with an apostrophe in it, and are let through.
- **Where anything is in doubt, a text whose words the shell builds is refused whatever it
  names.** A brace expansion, a glob, a positional parameter, an array's words and `xargs` each
  spell a held word that is nowhere in the text. The floor lists no such spellings: any one of
  these in such a text is enough.
- **A text that may name a held command is refused as before**, placed or not.
- **The project-root guard treats such a text the same way where a program is built**, with a
  person at the window or not: a parameter, a substitution, a pattern or a brace expansion where a
  program may stand, or `xargs`, may build git. It reads such a text as placed, and refuses one
  that can't be. That holds too for a text that lexes only because a quote in a comment hid a
  heredoc. Git is a program, so a word built where no program stands (`ls *.rs`, `cp {a,b}.rs d`)
  builds none; what is quoted is in doubt there, so every separator and every line end counts,
  quoted or not. A `$` anywhere in a text that does not lex stays refused, as before.
- **`su -c` and `runuser -c` hand a shell a string**, and the floor reads it as `bash -c`'s, in any
  text (#10036). This takes `su -c '…'` off the earlier amendment's list of known limits.

## Accepted limit

A command whose every word is a variable (`$cmd $args`) is let through in such a text where
nothing else in it names a held command. Refusing it would refuse every script that holds such a
line, whatever the line runs. The forge route holds the merge there, as the earlier amendment says
of every gap in the text layer.
