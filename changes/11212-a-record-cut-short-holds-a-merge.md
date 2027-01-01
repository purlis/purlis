### Changed

- **You are told when a request your own press queued is said not ready.** It can still merge, so the
  Inbox says so under **Check a merge**, as it does for a request a chat queued (#11212).

### Fixed

- **A dispatch record that was cut short no longer goes unnoticed.** Where it doesn't say which chat it
  was for, purlis can't tell who is above a chat, so a merge of a task's request waits for you, and
  a push to its branch or a vouch is refused (#11212).
- **A chat can't change a request's base while purlis can't read its list of queued requests.** The
  chat is told which file you need to repair (#11212).
- **A push that was already on its way no longer overlaps an enqueue of the same request.** A chat's
  enqueue waits for your press until the forge has answered the push (#11212).
