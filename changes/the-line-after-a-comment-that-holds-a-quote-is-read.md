### Security

- **The line after a comment that holds a quote is read as a command of its own.** In a text whose
  quotes do not balance, the guards read such a line as part of the comment's, so what it ran was
  checked by none of them. A `#` that purlis cannot place as text or as a comment in such a text is
  refused as unreadable (#9810). Where a heredoc or a line ending in backslashes stands before
  such a line, an unattended merge, release or skill publishing in the text, by any spelling the
  floor holds written plainly, is refused as unreadable too, as is a call of the forge's API, a
  print of the forge token, a held command with a word the shell fills in (also where its
  program is glued to the operator before it, or a root flag's value stands before its noun),
  and any text with an ANSI-C quotation, also where that text is a string handed to a shell or
  `eval`.
