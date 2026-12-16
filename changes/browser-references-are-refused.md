### Security

- **A `browser://` vault reference is refused when you write it.** purlis fills a value into a
  page and never reads one out of a browser session, so a reference vault no longer stores one.
  One already in a file stays refused when read, and the vault's health line counts it (#996).
