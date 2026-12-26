# Amended 2026-12-25: the hook spool's keys are locked by a file of their own

*Amends the record's "`keys.json` in the spool directory".*

- **`keys.json` is read and rewritten under a lock on `app/spool/keys.json.lock`**, an empty file
  beside it, and no longer under one on the spool directory. A drain holds it from start to end, so
  one drain of a spool runs at a time, and a chat's folder in it is not locked on its own.
- **A build before this one locks the directory, and may run beside this one for a while**: a session
  host outlives its window, and an update can leave an older window with a newer host. So the
  directory's lock is tried too, for at most 250 ms, and held where it is free.
  Where an older build's drain still holds the directory's lock after the 250 ms, both drains run at
  once, and a line both read can be handed on twice.
- **Each write is a merge with what the file holds then.** A key another build added is kept, the
  higher message number stands, and a number either build handed on is handed on. A key this write
  drops stays dropped. What is left is the short time between the read and the replace, which an
  older build's write can still fall in. A key an older build drops between this build's read
  and its write is written back, and is dropped at a later open or at its chat's end.
