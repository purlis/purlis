### Security

- **A comment hides a command from the guards only where it surely is a comment.** Whether a `#`
  begins a comment can turn on what bash or zsh has read before it. Where that is not certain, the
  guards now judge the line both ways, with the `#` as a comment and as text, and refuse it if
  either is refused. A comment inside backticks now ends at the closing backtick, as it does in the
  shell (#9844, #10224).
