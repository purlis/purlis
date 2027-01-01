# Amendment, 2026-12-31: a slow lock does not keep the press away (#11078)

The 2026-12-29 amendment has one read of the base's rules give the lock and the required checks.
Where that read took longer than its 10 seconds nothing of it was kept, so on a forge slow each time
the watch never learned the required checks, and never offered the press. This changes two things.

**GitHub's rulesets are read four at a time.** Their details are the calls that grow with the repo.
A ruleset that is refused leaves the lock unread, as before, and those after the four it was read
with are not asked for.

**Where the last read left the required checks unread, the watch asks for them on their own**,
beside the lock, as a read within a hook's wait does. This costs two more calls that round, and for
that round the lock and the checks are two readings of the rules. Once the checks are read, the
watch goes back to one read for both while the lock is still to be read.

What did not come in time is still unread, never taken as none required, and offers no press. A
press reads as before: one read for both, and once more for twice as long.
