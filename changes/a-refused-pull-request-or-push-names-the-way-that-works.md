### Fixed

- **A chat refused a pull request from a branch a repo workflow pushed is told the way that
  works.** It cuts a fresh branch folder off the default branch, brings the change in, pushes it
  and opens the pull request from there. The old advice was to push the branch again, which
  raises no ask.
- **A push that changes CI files from a branch behind its base says plainly that nobody was
  asked, and why.** purlis would make the push as one commit on the base, which would undo what
  the base gained since. The chat is told to merge the base in, or to start from a fresh branch.
- **A held merge that now conflicts with its base no longer says nobody was asked while its ask
  still waits in Asks.** The chat is told that the waiting ask would be refused too. The base's
  name is quoted in the sentence, and the chat's refusal says once that you were asked.
