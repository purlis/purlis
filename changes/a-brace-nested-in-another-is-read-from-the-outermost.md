### Security

- **The merge guard reads a brace expansion from its outermost brace** (#9562). A `gh api` or
  `glab api` argument whose brace nests another brace, or holds one with no comma, is now held
  wherever it could open a word or a flag, as a plain brace is.
