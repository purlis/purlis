### Fixed

- **Signing in again no longer moves a chat off an older runner without its conversation.** Where a
  pool had got a new runner and a chat on the older one had stopped at a refused sign-in, signing its
  profile in started the chat on the new runner without its conversation, and ended its run. The
  chat is now left open where it is, and its tab says how to go on: end it and press *Resume*
  right away, which brings its conversation to the new runner or says why it can't (#10687).
- **"Sign in again" no longer comes back just after you signed in.** A chat still on the sign-in from
  before is refused at its next turn, and purlis restarts it on the new one. The pool's notice now
  waits for that check, and shows only where the pool says the profile is not signed in, or can't be
  asked (#10688).
