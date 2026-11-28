### Fixed

- **A chat's fetch or push no longer fails with HTTP 401 while purlis's sign-in renews.** When
  the forge refuses the sign-in token a chat's route sends, purlis now reads the token again,
  renews it once if it has to, and sends the request one more time with the new token. If the
  sign-in still can't be used, the chat is told that purlis is renewing it and how many seconds
  to wait before trying again, not given a bare 401 (#8025).
