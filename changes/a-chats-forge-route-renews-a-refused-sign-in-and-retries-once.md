### Fixed

- **A chat's fetch or push no longer fails with HTTP 401 while purlis's sign-in renews.** When
  the forge refuses the sign-in token a chat's route sends, purlis now reads the token again,
  renews it once if it has to, and sends the request one more time with the new token. If the
  sign-in is still renewing, the chat is told so and how many seconds to wait, not given a bare
  401. If nothing can renew it (a token you gave purlis, or a sign-in the forge ended), the chat
  is told to sign in again (#8025).
