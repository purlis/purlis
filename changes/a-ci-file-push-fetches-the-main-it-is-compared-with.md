### Fixed

- **A push that changes CI files is no longer refused because main moved on.** purlis now fetches
  main's newest commit before it compares the push, so the push is judged on what it really
  changes. If that fetch fails, purlis says it could not check the push and that pushing again
  works, and an Ask whose press could not check it stays in Asks for you to press again.
