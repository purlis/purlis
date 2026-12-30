# Amendment, 2026-12-29: what a held merge reads, and when it offers no press (#10798, #10800, #10801)

The 2026-12-27 amendment says a held merge offers no press while a required check runs or has not
reported. This adds two states, and says how a press reads the forge.

**A required check that failed, or whose state is not known, offers no press.** The forge would
refuse a merge over the first, and the second is never taken for passed: the forge gave a state
purlis does not know, or the checks were not read. A press that comes all the same does nothing. The
row names the checks. The watch reads the checks each round, so a re-run that passes at the same
head brings the press back; where nobody had said yes, two presses still act.

This is of the checks the base is known to require. Where the forge names none, which is GitLab's
case, a failed pipeline still offers the press (#10799).

**One read of the base's rules gives the lock and the required checks.** On GitHub the lock reads
each ruleset's detail and the classic protection, which name the required checks too. A ruleset
counts for the base where its patterns match it, as for the lock. Where a ruleset could not be read,
or its pattern is one purlis does not read, GitHub is asked which rules apply to the base, as
before; where only the classic protection could not be read, the branch alone is asked. So a sign-in
that may not read the lock still learns the required checks. Within a hook's wait the two are read
side by side: the lock takes more calls than that wait may hold.

**A press waits 30 seconds at most for its reads.** The first read has 10 seconds. Where any of it
came late, the head included, the press asks once more, for twice as long. purlis does not measure
the machine's load: a read that came late is the sign of it. What was not read by then is not read,
and the press does nothing. The watch asks once a round, as before.
