### Fixed

- **A start on a pool's runner whose answer was lost now counts as one that may have run.** When
  the link to the runner ended before it answered a start, your machine said the start never
  began, the same words it uses for a start it could not begin itself. It now says it had no
  answer, and purlis treats the runner as one the chat may have run on: a chat that runs without
  the sandbox leaves that runner untrusted.
