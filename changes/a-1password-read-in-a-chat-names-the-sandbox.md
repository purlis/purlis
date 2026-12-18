### Fixed

- **A 1Password read in a sandboxed chat says the sandbox hides the sign-in.** It used to say
  "`op` has no account configured" and send everyone to `op signin`, which changes nothing there:
  every chat's sandbox hides `op`'s configuration, so only the app or a terminal outside the chat
  sees the sign-in. A read that fails for want of a sign-in, a rate limit or the network is no
  longer reported as a missing secret either (#8788).
