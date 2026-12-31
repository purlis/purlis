### Fixed

- **A file with Windows line ends is compared line by line, as it is shown.** The lines a diff marks
  are the lines that changed, whether the file's lines end in CRLF, in LF or in a mix of them. Where
  the ends themselves differ, `␍` marks each line that ends in CRLF.
