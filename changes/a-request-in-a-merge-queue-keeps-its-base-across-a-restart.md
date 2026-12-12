### Fixed

- **A request waiting in a merge queue stays protected for as long as it waits.** purlis refuses a
  chat that would change its base, and now still does after you close the project or restart
  purlis, and for a request you queued on the forge yourself. The chat is told to wait for it to
  land or leave the queue. If purlis can't read from the forge whether it is still queued, a
  notice names the request, and **Stop waiting** lets it go.
- **A merge ask reads the repo's lock again after a passing forge error**, instead of saying it
  could not tell until you pressed Merge.
- **Two chats asking to merge the same request no longer swap what their asks say about the
  repo's lock.**
- **Every window showing a project's Inbox gets a merge to check at once**, not only the window
  you pressed Merge in.
