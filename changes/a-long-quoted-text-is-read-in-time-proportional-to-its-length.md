### Fixed

- **A long command with a quote left open no longer stalls the chat's tool call** (#9963).
  When a quote stayed open across many lines, such as one in a comment before a long heredoc,
  purlis's guards read the text in time that grew with the square of its length. A few hundred
  kilobytes took several seconds. Each line is now read once, so the same text takes a fraction
  of a second, and every guard answers as before.
