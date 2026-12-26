# Amendment, 2026-12-26: where a program stands in a text that cannot be placed

Amends [ADR 0124](../0124-who-judges-a-chat-and-how-much.md), and adds to
[a text whose lines cannot be placed](2026-12-25-a-text-whose-lines-cannot-be-placed.md) (#10548).

The project-root guard refuses such a text where the shell may build a program. It found the
program by splitting the text at every blank and every line end, whatever was quoted. That missed a
program behind a quoted value with a blank in it, or on the line after a continuation.

## Decision

- **The text is read two ways, and a program built in either counts.** It is split at every blank,
  as before. It is also read as a shell quotes it: from the start of every line, and on over a line's
  end where a quote, a substitution or a continuation goes on. Nothing says which line starts a
  command, so each is read as one, and the way a shell reads the line is among those readings.
- **A command starts at each word that opens or closes a compound command** (`{`, `}`, `]]`), not
  only at the first, and `time` is read as a prefix with options of its own.
- **zsh's bare glob parentheses build a word**, as `@(…)` does. For the project-root guard they
  count only where the word names a path, or where its letters before the paren start the name of
  git, a shell or a program that runs another. Any other word can only match a program that is let
  through where it is named plainly, and a call in another language (`print(x)`) looks the same.
- **The release floor asks for a built word with the text's line continuations taken out too**, and
  refuses, unattended, such a text that hands a shell a script from a pipe, a file or another
  program, as it does in a text it can read. With a person at the window that is let through, as it
  is there.

Each of these only adds refusals.
