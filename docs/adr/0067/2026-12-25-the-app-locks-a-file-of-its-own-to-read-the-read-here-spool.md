# Amended 2026-12-25: the app locks a file of its own to read the read-here spool

*Amends the amendment of 2026-12-22, "a read-here line is kept in a spool the chat's sandbox allows".*

- **One read of a project's read-here folders at a time is held by a lock on
  `app/spool/read-here.lock`**, an empty file in the project's hook spool, and no longer by one on the
  project's folder of the read-here spool. The hook spool is where the app keeps the starts' keys, and
  every sandboxed chat is denied it.
- Two versions of the app never read one project's spool at once, since one app runs at a time, so
  nothing has to hold both locks.
